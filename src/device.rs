//! V4L2 device I/O: the physical camera (MJPEG capture) and the v4l2loopback virtual camera
//! (YUYV output).

use std::fs::File;
use std::io::Write;
use std::os::fd::BorrowedFd;

use anyhow::{Context, Result, bail};
use v4l::buffer::Type;
use v4l::io::traits::CaptureStream;
use v4l::prelude::*;
use v4l::video::capture::Parameters as CaptureParameters;
use v4l::video::output::Parameters as OutputParameters;
use v4l::video::{Capture, Output};
use v4l::{Format, FourCC};
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

/// A decoded RGB24 frame.
pub struct RgbFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// The physical camera, streaming MJPEG through memory-mapped buffers.
pub struct Camera {
    device: Device,
    /// The format the driver agreed to.
    pub width: u32,
    pub height: u32,
    pub name: String,
}

impl Camera {
    /// Opens `path` and asks for MJPEG at `width` x `height` and `fps`.
    pub fn open(path: &str, width: u32, height: u32, fps: u32) -> Result<Self> {
        let device = Device::with_path(path).with_context(|| format!("cannot open {path}"))?;
        let name = device.query_caps().map(|caps| caps.card).unwrap_or_else(|_| path.to_string());
        let wanted = Format::new(width, height, FourCC::new(b"MJPG"));
        let got = Capture::set_format(&device, &wanted).with_context(|| format!("cannot set the format on {path}"))?;
        if got.fourcc != wanted.fourcc {
            bail!("{path} does not offer MJPEG (driver chose {})", got.fourcc);
        }
        // Not every driver accepts a frame rate; the default rate still works.
        let _ = Capture::set_params(&device, &CaptureParameters::with_fps(fps));
        Ok(Self { device, width: got.width, height: got.height, name })
    }

    /// Streams frames until `on_frame` returns `false` or capture fails.
    pub fn stream(&self, mut on_frame: impl FnMut(Result<RgbFrame>) -> bool) -> Result<()> {
        let mut stream = MmapStream::with_buffers(&self.device, Type::VideoCapture, 4)
            .context("cannot start streaming from the camera")?;
        stream.set_timeout(std::time::Duration::from_secs(2));
        loop {
            let (buf, meta) = CaptureStream::next(&mut stream).context("camera stopped sending frames")?;
            let used = (meta.bytesused as usize).min(buf.len());
            if !on_frame(decode_mjpeg(&buf[..used])) {
                return Ok(());
            }
        }
    }
}

/// Decodes one MJPEG frame to RGB24.
pub fn decode_mjpeg(jpeg: &[u8]) -> Result<RgbFrame> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(jpeg), options);
    let data = decoder.decode().map_err(|e| anyhow::anyhow!("bad MJPEG frame: {e:?}"))?;
    let (width, height) = decoder.dimensions().context("MJPEG frame has no dimensions")?;
    Ok(RgbFrame { width: width as u32, height: height as u32, data })
}

/// The v4l2loopback device other apps see as a webcam. Frames are written as YUYV.
pub struct VirtualCamera {
    // Keeps the format negotiated on this open file description alive.
    _device: Device,
    writer: File,
    pub width: u32,
    pub height: u32,
}

impl VirtualCamera {
    pub fn open(path: &str, width: u32, height: u32, fps: u32) -> Result<Self> {
        let device = Device::with_path(path).with_context(|| format!("cannot open {path} (is v4l2loopback loaded?)"))?;
        let wanted = Format::new(width, height, FourCC::new(b"YUYV"));
        let got = Output::set_format(&device, &wanted)
            .with_context(|| format!("{path} does not accept video output (is it a v4l2loopback device?)"))?;
        if got.fourcc != wanted.fourcc || got.width != width || got.height != height {
            bail!("{path} refused {width}x{height} YUYV (got {}x{} {})", got.width, got.height, got.fourcc);
        }
        let _ = Output::set_params(&device, &OutputParameters::with_fps(fps));
        // SAFETY: the fd belongs to `device`, which lives as long as the duplicate we make here.
        let fd = unsafe { BorrowedFd::borrow_raw(device.handle().fd()) };
        let writer = File::from(fd.try_clone_to_owned().context("cannot duplicate the output fd")?);
        Ok(Self { _device: device, writer, width, height })
    }

    /// Writes one packed YUYV frame of exactly `width * height * 2` bytes.
    pub fn write_frame(&mut self, yuyv: &[u8]) -> Result<()> {
        debug_assert_eq!(yuyv.len(), (self.width * self.height * 2) as usize);
        self.writer.write_all(yuyv).context("cannot write to the virtual camera")
    }
}
