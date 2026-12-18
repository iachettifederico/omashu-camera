use anyhow::{Result, bail};
use clap::Parser;

use omashu_camera::app::App;
use omashu_camera::engine::{Config, Engine};
use omashu_camera::theme::{ThemeWatcher, default_palette_path};

/// Crop, pan and zoom your webcam, and publish the result as a virtual webcam.
#[derive(Parser, Debug)]
#[command(version)]
struct Args {
    /// Physical camera to read from.
    #[arg(long, default_value = "/dev/video0")]
    input: String,
    /// v4l2loopback device other apps use as the webcam.
    #[arg(long, default_value = "/dev/video10")]
    output: String,
    /// Capture and output width in pixels (must be even).
    #[arg(long, default_value_t = 1280)]
    width: u32,
    /// Capture and output height in pixels.
    #[arg(long, default_value_t = 720)]
    height: u32,
    /// Frames per second requested from the camera and announced to the virtual camera.
    #[arg(long, default_value_t = 30)]
    fps: u32,
    /// omashu_os palette.conf to theme the window from
    /// [default: $XDG_STATE_HOME/omashu_os/theme/current/palette.conf].
    #[arg(long)]
    palette: Option<std::path::PathBuf>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    if args.width == 0 || args.height == 0 || args.width % 2 != 0 {
        bail!("--width must be even and --width/--height greater than 0");
    }
    let config = Config {
        input: args.input,
        output: args.output,
        width: args.width,
        height: args.height,
        fps: args.fps,
    };
    let theme = args.palette.or_else(default_palette_path).map(ThemeWatcher::new);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Omashu Camera")
            .with_app_id("omashu-camera")
            .with_inner_size([1280.0, 640.0])
            .with_min_inner_size([900.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Omashu Camera",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let engine = Engine::start(config, move || ctx.request_repaint());
            Ok(Box::new(App::new(&cc.egui_ctx, engine, theme)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("GUI failed: {e}"))
}
