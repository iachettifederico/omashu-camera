//! GPU-only whole-frame effects for packed RGB24 frames.
//!
//! Effects use Rec. 709 luma (`0.2126 R + 0.7152 G + 0.0722 B`) and tint by
//! linearly mixing the input colour with the configured tint colour.

use std::fmt;
use std::sync::{Arc, Mutex, mpsc};

use bytemuck::{Pod, Zeroable};
use eframe::wgpu;

/// Settings for the fixed-order whole-frame effects pipeline.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectSettings {
    pub pixelate: PixelateSettings,
    pub blur: BlurSettings,
    pub black_and_white: BlackAndWhiteSettings,
    pub tint: TintSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelateSettings {
    pub enabled: bool,
    pub block_size: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlurSettings {
    pub enabled: bool,
    pub radius: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlackAndWhiteSettings {
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TintSettings {
    pub enabled: bool,
    pub color: [u8; 3],
    pub strength: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectPass {
    Pixelate,
    Blur,
    BlackAndWhite,
    Tint,
}

impl Default for EffectSettings {
    fn default() -> Self {
        Self {
            pixelate: PixelateSettings { enabled: false, block_size: 1 },
            blur: BlurSettings { enabled: false, radius: 0 },
            black_and_white: BlackAndWhiteSettings { enabled: false },
            tint: TintSettings { enabled: false, color: [255, 255, 255], strength: 0.0 },
        }
    }
}

impl EffectSettings {
    pub fn with_pixelate(mut self, enabled: bool, block_size: u32) -> Self {
        self.pixelate = PixelateSettings { enabled, block_size: block_size.clamp(1, 64) };
        self
    }

    pub fn with_blur(mut self, enabled: bool, radius: u32) -> Self {
        self.blur = BlurSettings { enabled, radius: radius.clamp(0, 32) };
        self
    }

    pub fn with_black_and_white(mut self, enabled: bool) -> Self {
        self.black_and_white = BlackAndWhiteSettings { enabled };
        self
    }

    pub fn with_tint(mut self, enabled: bool, color: [u8; 3], strength: f32) -> Self {
        self.tint = TintSettings { enabled, color, strength: strength.clamp(0.0, 1.0) };
        self
    }

    /// Returns only work-producing passes in the order the GPU executes them.
    pub fn active_passes(&self) -> Vec<EffectPass> {
        let mut passes = Vec::with_capacity(4);
        if self.pixelate.enabled && self.pixelate.block_size > 1 {
            passes.push(EffectPass::Pixelate);
        }
        if self.blur.enabled && self.blur.radius > 0 {
            passes.push(EffectPass::Blur);
        }
        if self.black_and_white.enabled {
            passes.push(EffectPass::BlackAndWhite);
        }
        if self.tint.enabled && self.tint.strength > 0.0 {
            passes.push(EffectPass::Tint);
        }
        passes
    }

    pub fn is_noop(&self) -> bool {
        self.active_passes().is_empty()
    }
}

/// Why a GPU effects processor could not be created.
#[derive(Debug, Clone)]
pub struct EffectsUnavailable {
    pub reason: String,
}

impl fmt::Display for EffectsUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for EffectsUnavailable {}

/// A recoverable error while processing an effects frame.
#[derive(Debug, Clone)]
pub struct EffectsError {
    pub reason: String,
}

impl fmt::Display for EffectsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for EffectsError {}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Parameters {
    width: u32,
    height: u32,
    kind: u32,
    value: u32,
    amount: f32,
    tint_r: f32,
    tint_g: f32,
    tint_b: f32,
    direction_x: i32,
    direction_y: i32,
    _padding: [u32; 2],
}

struct FrameResources {
    width: u32,
    height: u32,
    textures: [wgpu::Texture; 2],
    views: [wgpu::TextureView; 2],
    readback: wgpu::Buffer,
    parameters: [wgpu::Buffer; 5],
    row_bytes: u32,
}

/// Headless GPU effects processor. It owns no surface and can be created before the GUI.
pub struct GpuEffects {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    adapter_name: String,
    frame: Option<FrameResources>,
    uncaptured_error: Arc<Mutex<Option<String>>>,
}

impl GpuEffects {
    /// Requests a high-performance adapter and device without creating a surface.
    pub fn new() -> Result<Self, EffectsUnavailable> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|_| EffectsUnavailable { reason: "Effects need a GPU: no compatible adapter found".into() })?;
        let adapter_name = adapter.get_info().name;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("effects device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
        }))
        .map_err(|error| EffectsUnavailable {
            reason: format!("Effects need a GPU: could not create a device for {adapter_name}: {error}"),
        })?;
        let uncaptured_error = Arc::new(Mutex::new(None));
        let error_slot = Arc::clone(&uncaptured_error);
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            if let Ok(mut slot) = error_slot.lock() {
                *slot = Some(error.to_string());
            }
        }));

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("effects bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("effects shader"),
            source: wgpu::ShaderSource::Wgsl(EFFECTS_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("effects pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("effects pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Ok(Self { device, queue, pipeline, bind_group_layout, adapter_name, frame: None, uncaptured_error })
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// Applies active settings to packed RGB24 pixels, retaining RGBA resources between frames.
    pub fn process(
        &mut self,
        rgb: &[u8],
        width: u32,
        height: u32,
        settings: &EffectSettings,
    ) -> Result<Vec<u8>, EffectsError> {
        if rgb.len() != (width as usize).saturating_mul(height as usize).saturating_mul(3) {
            return Err(EffectsError { reason: "Effects received RGB data with the wrong length".into() });
        }
        if width == 0 || height == 0 {
            return Err(EffectsError { reason: "Effects need a non-zero frame size".into() });
        }
        if settings.is_noop() {
            return Ok(rgb.to_vec());
        }
        self.take_uncaptured_error()?;
        self.ensure_frame(width, height);
        let frame = self.frame.as_ref().ok_or_else(|| EffectsError {
            reason: "Effects GPU could not allocate frame resources".into(),
        })?;
        let mut upload = vec![0; frame.row_bytes as usize * height as usize];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let source = (y * width as usize + x) * 3;
                let target = y * frame.row_bytes as usize + x * 4;
                upload[target..target + 3].copy_from_slice(&rgb[source..source + 3]);
                upload[target + 3] = 255;
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &frame.textures[0], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &upload,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(frame.row_bytes), rows_per_image: Some(height) },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("effects encoder") });
        let mut source = 0;
        let mut parameter_slot = 0;
        for pass in settings.active_passes() {
            match pass {
                EffectPass::Blur => {
                    source = self.encode_pass(&mut encoder, frame, source, parameter_slot, Parameters::blur(width, height, settings.blur.radius, 1, 0));
                    parameter_slot += 1;
                    source = self.encode_pass(&mut encoder, frame, source, parameter_slot, Parameters::blur(width, height, settings.blur.radius, 0, 1));
                    parameter_slot += 1;
                }
                EffectPass::Pixelate => {
                    source = self.encode_pass(&mut encoder, frame, source, parameter_slot, Parameters::pixelate(width, height, settings.pixelate.block_size));
                    parameter_slot += 1;
                }
                EffectPass::BlackAndWhite => {
                    source = self.encode_pass(&mut encoder, frame, source, parameter_slot, Parameters::black_and_white(width, height));
                    parameter_slot += 1;
                }
                EffectPass::Tint => {
                    source = self.encode_pass(&mut encoder, frame, source, parameter_slot, Parameters::tint(width, height, settings.tint.color, settings.tint.strength));
                    parameter_slot += 1;
                }
            }
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &frame.textures[source], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &frame.readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(frame.row_bytes), rows_per_image: Some(height) } },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = frame.readback.slice(..);
        let (sender, receiver) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| { let _ = sender.send(result); });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|error| EffectsError { reason: format!("Effects GPU failed while waiting: {error}") })?;
        receiver.recv().map_err(|_| EffectsError { reason: "Effects GPU stopped before frame readback".into() })?
            .map_err(|error| EffectsError { reason: format!("Effects GPU could not read a frame: {error}") })?;
        let data = slice.get_mapped_range().map_err(|error| EffectsError {
            reason: format!("Effects GPU could not access frame readback: {error}"),
        })?;
        let mut output = Vec::with_capacity(rgb.len());
        for y in 0..height as usize {
            for pixel in data[y * frame.row_bytes as usize..][..width as usize * 4].as_chunks::<4>().0 {
                output.extend_from_slice(&pixel[..3]);
            }
        }
        drop(data);
        frame.readback.unmap();
        self.take_uncaptured_error()?;
        Ok(output)
    }

    fn take_uncaptured_error(&self) -> Result<(), EffectsError> {
        let mut errors = self.uncaptured_error.lock().map_err(|_| EffectsError {
            reason: "Effects GPU error state became unavailable".into(),
        })?;
        if let Some(reason) = errors.take() {
            Err(EffectsError { reason: format!("Effects GPU failed: {reason}") })
        } else {
            Ok(())
        }
    }

    fn ensure_frame(&mut self, width: u32, height: u32) {
        if self.frame.as_ref().is_some_and(|frame| frame.width == width && frame.height == height) {
            return;
        }
        let row_bytes = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let textures = std::array::from_fn(|index| self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(if index == 0 { "effects ping" } else { "effects pong" }),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        }));
        let views = textures.each_ref().map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()));
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effects readback"),
            size: row_bytes as u64 * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let parameters = std::array::from_fn(|_| self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effects parameters"),
            size: std::mem::size_of::<Parameters>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        self.frame = Some(FrameResources { width, height, textures, views, readback, parameters, row_bytes });
    }

    fn encode_pass(&self, encoder: &mut wgpu::CommandEncoder, frame: &FrameResources, source: usize, parameter_slot: usize, parameters: Parameters) -> usize {
        let target = 1 - source;
        let uniform = &frame.parameters[parameter_slot];
        self.queue.write_buffer(uniform, 0, bytemuck::bytes_of(&parameters));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effects bind group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&frame.views[source]) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&frame.views[target]) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform.as_entire_binding() },
            ],
        });
        let mut compute = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("effects pass"), timestamp_writes: None });
        compute.set_pipeline(&self.pipeline);
        compute.set_bind_group(0, &bind_group, &[]);
        compute.dispatch_workgroups(parameters.width.div_ceil(8), parameters.height.div_ceil(8), 1);
        target
    }
}

impl Parameters {
    fn pixelate(width: u32, height: u32, block: u32) -> Self { Self { width, height, kind: 0, value: block, amount: 0.0, tint_r: 0.0, tint_g: 0.0, tint_b: 0.0, direction_x: 0, direction_y: 0, _padding: [0; 2] } }
    fn blur(width: u32, height: u32, radius: u32, direction_x: i32, direction_y: i32) -> Self { Self { width, height, kind: 1, value: radius, amount: 0.0, tint_r: 0.0, tint_g: 0.0, tint_b: 0.0, direction_x, direction_y, _padding: [0; 2] } }
    fn black_and_white(width: u32, height: u32) -> Self { Self { width, height, kind: 2, value: 0, amount: 1.0, tint_r: 0.0, tint_g: 0.0, tint_b: 0.0, direction_x: 0, direction_y: 0, _padding: [0; 2] } }
    fn tint(width: u32, height: u32, color: [u8; 3], amount: f32) -> Self { Self { width, height, kind: 3, value: 0, amount, tint_r: color[0] as f32 / 255.0, tint_g: color[1] as f32 / 255.0, tint_b: color[2] as f32 / 255.0, direction_x: 0, direction_y: 0, _padding: [0; 2] } }
}

const EFFECTS_WGSL: &str = r#"
struct Parameters { width: u32, height: u32, kind: u32, value: u32, amount: f32, tint_r: f32, tint_g: f32, tint_b: f32, direction_x: i32, direction_y: i32, _padding: vec2<u32> };
@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var output_texture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<uniform> parameters: Parameters;
fn read_pixel(position: vec2<i32>) -> vec4<f32> {
  let maximum = vec2<i32>(i32(parameters.width) - 1, i32(parameters.height) - 1);
  return textureLoad(input_texture, clamp(position, vec2<i32>(0), maximum), 0);
}
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  if (id.x >= parameters.width || id.y >= parameters.height) { return; }
  let position = vec2<i32>(id.xy);
  var colour = read_pixel(position);
  if (parameters.kind == 0u) {
    let block = i32(parameters.value);
    colour = read_pixel((position / block) * block);
  } else if (parameters.kind == 1u) {
    let radius = i32(parameters.value);
    var sum = vec3<f32>(0.0);
    for (var offset = -radius; offset <= radius; offset = offset + 1) {
      sum = sum + read_pixel(position + vec2<i32>(parameters.direction_x, parameters.direction_y) * offset).rgb;
    }
    colour = vec4<f32>(sum / f32(radius * 2 + 1), 1.0);
  } else if (parameters.kind == 2u) {
    let luma = dot(colour.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    colour = vec4<f32>(mix(colour.rgb, vec3<f32>(luma), parameters.amount), colour.a);
  } else {
    colour = vec4<f32>(mix(colour.rgb, vec3<f32>(parameters.tint_r, parameters.tint_g, parameters.tint_b), parameters.amount), colour.a);
  }
  textureStore(output_texture, position, colour);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard, OnceLock};
    use std::time::Instant;

    #[test]
    fn settings_clamp_every_parameter() {
        let settings = EffectSettings::default().with_blur(true, 99).with_pixelate(true, 0).with_tint(true, [12, 34, 56], 2.0);
        assert_eq!(settings.blur.radius, 32);
        assert_eq!(settings.pixelate.block_size, 1);
        assert_eq!(settings.tint.color, [12, 34, 56]);
        assert_eq!(settings.tint.strength, 1.0);
        let settings = settings.with_pixelate(true, 99);
        assert_eq!(settings.pixelate.block_size, 64);
    }

    #[test]
    fn black_and_white_is_a_full_strength_toggle() {
        let settings = EffectSettings::default().with_black_and_white(true);
        assert!(settings.black_and_white.enabled);
        assert_eq!(settings.active_passes(), vec![EffectPass::BlackAndWhite]);
        assert_eq!(EffectSettings::default().with_black_and_white(false).active_passes(), Vec::<EffectPass>::new());
    }

    #[test]
    fn active_passes_are_in_the_documented_order() {
        let settings = EffectSettings::default().with_tint(true, [1, 2, 3], 0.5).with_black_and_white(true).with_blur(true, 2).with_pixelate(true, 2);
        assert_eq!(settings.active_passes(), vec![EffectPass::Pixelate, EffectPass::Blur, EffectPass::BlackAndWhite, EffectPass::Tint]);
        assert!(!settings.is_noop());
    }

    #[test]
    fn disabled_and_no_op_effects_are_skipped() {
        let settings = EffectSettings::default().with_pixelate(true, 1).with_blur(true, 0).with_black_and_white(false).with_tint(true, [255, 0, 0], 0.0);
        assert!(settings.active_passes().is_empty());
        assert!(settings.is_noop());
        let settings = settings.with_blur(false, 8).with_pixelate(false, 4);
        assert!(settings.active_passes().is_empty());
        assert!(settings.is_noop());
    }

    static GPU_TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    fn gpu() -> (MutexGuard<'static, ()>, GpuEffects) {
        let guard = GPU_TEST_LOCK.get_or_init(|| Mutex::new(())).lock().expect("GPU test lock is available");
        (guard, GpuEffects::new().expect("GPU effects processor is available"))
    }
    fn pixel(rgb: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] { rgb[(y * width + x) * 3..][..3].try_into().unwrap() }

    #[test]
    #[ignore = "needs a GPU"]
    fn gpu_no_op_returns_input() {
        let input = vec![12, 34, 56, 78, 90, 123];
        let (_lock, mut effects) = gpu();
        assert_eq!(effects.process(&input, 2, 1, &EffectSettings::default()).unwrap(), input);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn gpu_black_and_white_uses_rec_709_luma() {
        let input = vec![100, 150, 200];
        let (_lock, mut effects) = gpu();
        let output = effects.process(&input, 1, 1, &EffectSettings::default().with_black_and_white(true)).unwrap();
        // Rec. 709: round(0.2126*100 + 0.7152*150 + 0.0722*200) = 143.
        assert!(output.iter().all(|&component| (component as i16 - 143).abs() <= 1), "{output:?}");
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn gpu_pixelate_makes_each_block_uniform() {
        let input: Vec<u8> = (0..16).flat_map(|value| [value * 10, 0, 0]).collect();
        let (_lock, mut effects) = gpu();
        let output = effects.process(&input, 4, 4, &EffectSettings::default().with_pixelate(true, 2)).unwrap();
        for &(x, y) in &[(0, 0), (1, 0), (0, 1), (1, 1)] { assert_eq!(pixel(&output, 4, x, y), [0, 0, 0]); }
        for &(x, y) in &[(2, 0), (3, 0), (2, 1), (3, 1)] { assert_eq!(pixel(&output, 4, x, y), [20, 0, 0]); }
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn gpu_blur_preserves_uniform_and_spreads_bright_pixel() {
        let (_lock, mut effects) = gpu();
        let uniform = vec![50; 3 * 4 * 4];
        assert_eq!(effects.process(&uniform, 4, 4, &EffectSettings::default().with_blur(true, 2)).unwrap(), uniform);
        let mut input = vec![0; 3 * 5 * 5];
        input[(2 * 5 + 2) * 3..][..3].copy_from_slice(&[255; 3]);
        let output = effects.process(&input, 5, 5, &EffectSettings::default().with_blur(true, 1)).unwrap();
        assert!(pixel(&output, 5, 2, 2)[0] > 0);
        assert!(pixel(&output, 5, 1, 2)[0] > 0);
        assert_eq!(output.len(), input.len());
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn gpu_tint_strength_one_maps_white_to_tint() {
        let (_lock, mut effects) = gpu();
        let output = effects.process(&[255, 255, 255], 1, 1, &EffectSettings::default().with_tint(true, [12, 34, 56], 1.0)).unwrap();
        assert_eq!(output, [12, 34, 56]);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn gpu_full_chain_preserves_dimensions() {
        let input = vec![200; 3 * 4 * 3];
        let settings = EffectSettings::default().with_pixelate(true, 2).with_blur(true, 1).with_black_and_white(true).with_tint(true, [12, 34, 56], 0.5);
        let (_lock, mut effects) = gpu();
        assert_eq!(effects.process(&input, 4, 3, &settings).unwrap().len(), input.len());
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn gpu_all_effects_timing_1280_by_720() {
        let input = vec![200; 1280 * 720 * 3];
        let settings = EffectSettings::default().with_pixelate(true, 4).with_blur(true, 4).with_black_and_white(true).with_tint(true, [20, 100, 220], 0.5);
        let (_lock, mut effects) = gpu();
        let frames = 10;
        let started = Instant::now();
        for _ in 0..frames { effects.process(&input, 1280, 720, &settings).unwrap(); }
        eprintln!("GPU effects all-pass average: {:.2} ms/frame", started.elapsed().as_secs_f64() * 1000.0 / frames as f64);
    }
}
