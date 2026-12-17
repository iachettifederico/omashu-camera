//! Smoke tests against real devices. They need hardware, so they are ignored by default:
//! `cargo test -- --ignored` with the webcam on /dev/video0 (and v4l2loopback on /dev/video10).

use omashu_camera::device::{Camera, VirtualCamera};
use std::time::{Duration, Instant};

use omashu_camera::pipeline::{crop_scale_rgb, rgb_to_yuyv};
use omashu_camera::viewport::Viewport;

#[test]
#[ignore = "needs a webcam on /dev/video0"]
fn camera_streams_decoded_mjpeg_frames() {
    let camera = Camera::open("/dev/video0", 1280, 720, 30).expect("camera opens");
    let mut frames = 0;
    let mut work = Duration::ZERO;
    let mut viewport = Viewport::default();
    viewport.set_zoom(2.0);
    camera
        .stream(|frame| {
            let started = Instant::now();
            let frame = frame.expect("frame decodes");
            // Same per-frame work as the engine: crop + scale, overview, YUYV.
            let rect = viewport.crop_rect(frame.width, frame.height);
            let out = crop_scale_rgb(&frame.data, frame.width, frame.height, rect, 1280, 720);
            let full = Viewport::default().crop_rect(frame.width, frame.height);
            let _ = crop_scale_rgb(&frame.data, frame.width, frame.height, full, 320, 180);
            let _ = rgb_to_yuyv(&out, 1280, 720);
            work += started.elapsed();
            assert_eq!((frame.width, frame.height), (camera.width, camera.height));
            assert_eq!(frame.data.len(), (frame.width * frame.height * 3) as usize);
            frames += 1;
            frames < 30
        })
        .expect("stream runs");
    assert_eq!(frames, 30);
    eprintln!("average decode + processing per frame: {:?}", work / frames);
}

#[test]
#[ignore = "needs v4l2loopback on /dev/video10"]
fn virtual_camera_accepts_yuyv_frames() {
    let mut output = VirtualCamera::open("/dev/video10", 1280, 720, 30).expect("virtual camera opens");
    let gray = vec![128u8; 1280 * 720 * 3];
    for _ in 0..10 {
        output.write_frame(&rgb_to_yuyv(&gray, 1280, 720)).expect("frame is written");
    }
}
