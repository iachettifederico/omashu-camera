//! The capture thread: camera → crop/zoom → preview + virtual camera.
//!
//! The GUI owns the viewport and reads the latest frames; the thread only needs shared
//! state, so the UI never blocks on the camera.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::device::{Camera, VirtualCamera};
use crate::effects::{EffectSettings, GpuEffects};
use crate::pipeline::{crop_fit_rgb, crop_scale_rgb, rgb_to_yuyv};
use crate::viewport::Region;

/// Size of the overview thumbnail of the uncropped camera frame.
pub const OVERVIEW_WIDTH: u32 = 320;
pub const OVERVIEW_HEIGHT: u32 = 180;

/// How long to wait before reopening a device that failed.
const RETRY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct Config {
    pub input: String,
    pub output: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

/// Which camera image the GUI currently needs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PreviewMode {
    #[default]
    Editor,
    Output,
}

/// UI-owned effects state copied by the capture thread for each output frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectsState {
    pub enabled: bool,
    pub settings: EffectSettings,
}

fn should_process_effects(effects: &EffectsState) -> bool {
    effects.enabled && !effects.settings.is_noop()
}

/// Restores per-effect settings without changing the master effects switch.
pub fn reset_effects(effects: &EffectsState) -> EffectsState {
    EffectsState { enabled: effects.enabled, settings: EffectSettings::default() }
}

fn disable_effects(effects: &mut EffectsState, status: &mut Result<String, String>, reason: String) {
    effects.enabled = false;
    *status = Err(reason);
}

/// One frame for the GUI. `preview` is full resolution in editor mode and the
/// letterboxed virtual-camera output in output mode. Editor frames include `effected_output`
/// only while a non-noop effect was applied, so the selected region can show the same pixels
/// sent to the virtual camera without a second effects pass.
pub struct Frame {
    pub preview: Vec<u8>,
    pub effected_output: Option<Vec<u8>>,
    /// The whole camera frame, `OVERVIEW_WIDTH` x `OVERVIEW_HEIGHT`, RGB24.
    pub overview: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub source_width: u32,
    pub source_height: u32,
}

#[derive(Debug, Clone)]
pub struct Status {
    /// Camera name and resolution once streaming, or the last camera error.
    pub camera: Result<String, String>,
    /// `Ok` while frames reach the virtual camera, or the reason they don't.
    pub virtual_camera: Result<String, String>,
    /// GPU adapter name when effects can be enabled, or the reason they cannot.
    pub effects: Result<String, String>,
    pub fps: f32,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            camera: Err("starting…".into()),
            virtual_camera: Err("starting…".into()),
            effects: Err("Effects are initializing…".into()),
            fps: 0.0,
        }
    }
}

/// State shared between the GUI and the capture thread.
#[derive(Default)]
pub struct Shared {
    pub region: Mutex<Region>,
    pub preview_mode: Mutex<PreviewMode>,
    pub effects: Mutex<EffectsState>,
    pub frame: Mutex<Option<Frame>>,
    pub status: Mutex<Status>,
    stop: AtomicBool,
}

pub struct Engine {
    pub shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// Starts the capture thread. `on_frame` runs after each new frame (to wake the GUI).
    pub fn start(config: Config, on_frame: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Shared::default());
        let thread_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("capture".into())
            .spawn(move || run(&config, &thread_shared, &on_frame))
            .expect("cannot spawn the capture thread");
        Self { shared, thread: Some(thread) }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(config: &Config, shared: &Shared, on_frame: &dyn Fn()) {
    let mut gpu_effects = match GpuEffects::new() {
        Ok(effects) => {
            shared.status.lock().unwrap().effects = Ok(effects.adapter_name().to_owned());
            Some(effects)
        }
        Err(error) => {
            shared.status.lock().unwrap().effects = Err(error.reason);
            None
        }
    };
    while !shared.stop.load(Ordering::Relaxed) {
        let result = Camera::open(&config.input, config.width, config.height, config.fps)
            .and_then(|camera| {
                shared.status.lock().unwrap().camera =
                    Ok(format!("{} · {}x{}", camera.name, camera.width, camera.height));
                stream(config, shared, on_frame, &camera, &mut gpu_effects)
            });
        if let Err(error) = result {
            shared.status.lock().unwrap().camera = Err(format!("{error:#}"));
            on_frame();
            sleep_unless_stopped(shared, RETRY);
        }
    }
}

fn stream(
    config: &Config,
    shared: &Shared,
    on_frame: &dyn Fn(),
    camera: &Camera,
    gpu_effects: &mut Option<GpuEffects>,
) -> anyhow::Result<()> {
    let mut output: Option<VirtualCamera> = None;
    let mut next_output_attempt = Instant::now();
    let mut frames = 0u32;
    let mut fps_since = Instant::now();

    camera.stream(|decoded| {
        if shared.stop.load(Ordering::Relaxed) {
            return false;
        }
        let rgb = match decoded {
            Ok(rgb) => rgb,
            // A corrupt frame is skipped; the next one usually decodes.
            Err(_) => return true,
        };

        let region = *shared.region.lock().unwrap();
        let rect = region.source_rect(rgb.width, rgb.height);
        // The virtual camera always needs this output; only the selected preview is retained.
        let mut processed = crop_fit_rgb(&rgb.data, rgb.width, rgb.height, rect, config.width, config.height);
        let effects_state = shared.effects.lock().unwrap().clone();
        let mut effects_applied = false;
        if should_process_effects(&effects_state) && let Some(effects) = gpu_effects.as_mut() {
            match effects.process(&processed, config.width, config.height, &effects_state.settings) {
                Ok(output) => {
                    processed = output;
                    effects_applied = true;
                }
                Err(error) => {
                    let reason = error.reason;
                    let mut state = shared.effects.lock().unwrap();
                    let mut status = shared.status.lock().unwrap();
                    disable_effects(&mut state, &mut status.effects, reason);
                    *gpu_effects = None;
                }
            }
        }
        let overview = crop_scale_rgb(
            &rgb.data, rgb.width, rgb.height,
            Region::full().source_rect(rgb.width, rgb.height), OVERVIEW_WIDTH, OVERVIEW_HEIGHT,
        );

        if output.is_none() && Instant::now() >= next_output_attempt {
            match VirtualCamera::open(&config.output, config.width, config.height, config.fps) {
                Ok(device) => {
                    shared.status.lock().unwrap().virtual_camera =
                        Ok(format!("{} · {}x{}", config.output, config.width, config.height));
                    output = Some(device);
                }
                Err(error) => {
                    shared.status.lock().unwrap().virtual_camera = Err(format!("{error:#}"));
                    next_output_attempt = Instant::now() + RETRY;
                }
            }
        }
        if let Some(device) = output.as_mut()
            && let Err(error) = device.write_frame(&rgb_to_yuyv(&processed, config.width, config.height))
        {
            shared.status.lock().unwrap().virtual_camera = Err(format!("{error:#}"));
            output = None;
            next_output_attempt = Instant::now() + RETRY;
        }

        frames += 1;
        let elapsed = fps_since.elapsed();
        if elapsed >= Duration::from_secs(1) {
            shared.status.lock().unwrap().fps = frames as f32 / elapsed.as_secs_f32();
            frames = 0;
            fps_since = Instant::now();
        }

        let mode = *shared.preview_mode.lock().unwrap();
        let effected_output = (mode == PreviewMode::Editor && effects_applied).then(|| processed.clone());
        let (preview, width, height) = match mode {
            PreviewMode::Editor => (rgb.data, rgb.width, rgb.height),
            PreviewMode::Output => (processed, config.width, config.height),
        };
        *shared.frame.lock().unwrap() = Some(Frame {
            preview, effected_output, overview, width, height,
            output_width: config.width, output_height: config.height,
            source_width: rgb.width, source_height: rgb.height,
        });
        on_frame();
        true
    })
}


fn sleep_unless_stopped(shared: &Shared, duration: Duration) {
    let until = Instant::now() + duration;
    while Instant::now() < until && !shared.stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_are_skipped_when_off_or_no_pass_is_active() {
        let mut effects = EffectsState::default();
        assert!(!should_process_effects(&effects));
        effects.enabled = true;
        assert!(!should_process_effects(&effects));
        effects.settings = effects.settings.with_blur(true, 1);
        assert!(should_process_effects(&effects));
    }

    #[test]
    fn gpu_failure_turns_effects_off_and_records_the_reason() {
        let mut effects = EffectsState { enabled: true, ..Default::default() };
        let mut status = Ok("NVIDIA RTX".into());
        disable_effects(&mut effects, &mut status, "Effects GPU failed: device lost".into());
        assert!(!effects.enabled);
        assert_eq!(status, Err("Effects GPU failed: device lost".into()));
    }

    #[test]
    fn resetting_effects_keeps_the_master_switch_and_restores_defaults() {
        let effects = EffectsState {
            enabled: true,
            settings: EffectSettings::default()
                .with_pixelate(true, 8)
                .with_blur(true, 4)
                .with_black_and_white(true)
                .with_tint(true, [12, 34, 56], 0.5),
        };
        assert_eq!(reset_effects(&effects), EffectsState { enabled: true, settings: EffectSettings::default() });
    }
}
