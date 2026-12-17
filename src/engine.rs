//! The capture thread: camera → crop/zoom → preview + virtual camera.
//!
//! The GUI owns the viewport and reads the latest frames; the thread only needs shared
//! state, so the UI never blocks on the camera.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::device::{Camera, VirtualCamera};
use crate::pipeline::{crop_fit_rgb, crop_scale_rgb, rgb_to_yuyv};
use crate::viewport::Viewport;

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

/// One processed frame for the GUI.
pub struct Frame {
    /// The cropped and scaled output, `width` x `height`, RGB24.
    pub output: Vec<u8>,
    /// The whole camera frame, `OVERVIEW_WIDTH` x `OVERVIEW_HEIGHT`, RGB24.
    pub overview: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct Status {
    /// Camera name and resolution once streaming, or the last camera error.
    pub camera: Result<String, String>,
    /// `Ok` while frames reach the virtual camera, or the reason they don't.
    pub virtual_camera: Result<String, String>,
    pub fps: f32,
}

impl Default for Status {
    fn default() -> Self {
        Self { camera: Err("starting…".into()), virtual_camera: Err("starting…".into()), fps: 0.0 }
    }
}

/// State shared between the GUI and the capture thread.
#[derive(Default)]
pub struct Shared {
    pub viewport: Mutex<Viewport>,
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
    while !shared.stop.load(Ordering::Relaxed) {
        let result = Camera::open(&config.input, config.width, config.height, config.fps)
            .and_then(|camera| {
                shared.status.lock().unwrap().camera =
                    Ok(format!("{} · {}x{}", camera.name, camera.width, camera.height));
                stream(config, shared, on_frame, &camera)
            });
        if let Err(error) = result {
            shared.status.lock().unwrap().camera = Err(format!("{error:#}"));
            on_frame();
            sleep_unless_stopped(shared, RETRY);
        }
    }
}

fn stream(config: &Config, shared: &Shared, on_frame: &dyn Fn(), camera: &Camera) -> anyhow::Result<()> {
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

        let viewport = *shared.viewport.lock().unwrap();
        let rect = viewport.crop_rect(rgb.width, rgb.height);
        let processed = crop_fit_rgb(&rgb.data, rgb.width, rgb.height, rect, config.width, config.height);
        let full = viewport_full(rgb.width, rgb.height);
        let overview = crop_scale_rgb(&rgb.data, rgb.width, rgb.height, full, OVERVIEW_WIDTH, OVERVIEW_HEIGHT);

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

        *shared.frame.lock().unwrap() =
            Some(Frame { output: processed, overview, width: config.width, height: config.height });
        on_frame();
        true
    })
}

fn viewport_full(width: u32, height: u32) -> crate::viewport::CropRect {
    Viewport::default().crop_rect(width, height)
}

fn sleep_unless_stopped(shared: &Shared, duration: Duration) {
    let until = Instant::now() + duration;
    while Instant::now() < until && !shared.stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
    }
}
