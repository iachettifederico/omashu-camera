//! The GUI: live preview with drag-to-pan and scroll-to-zoom, a control panel, and
//! palette theming that follows omashu_os preset switches.

use std::time::{Duration, Instant};

use egui::{Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2};

use crate::engine::{Engine, OVERVIEW_HEIGHT, OVERVIEW_WIDTH};
use crate::theme::{Palette, ThemeWatcher};
use crate::viewport::{MAX_ZOOM, Viewport};

/// How often to check whether the omashu_os theme changed.
const THEME_POLL: Duration = Duration::from_secs(1);
/// Zoom change per scroll point: 120 points (one wheel notch) ≈ ×1.27.
const SCROLL_ZOOM_SPEED: f32 = 0.002;

pub struct App {
    engine: Engine,
    preview: Option<TextureHandle>,
    overview: Option<TextureHandle>,
    theme: Option<ThemeWatcher>,
    palette: Palette,
    last_theme_poll: Instant,
}

impl App {
    pub fn new(ctx: &egui::Context, engine: Engine, theme: Option<ThemeWatcher>) -> Self {
        let mut app = Self {
            engine,
            preview: None,
            overview: None,
            theme,
            palette: Palette::default(),
            last_theme_poll: Instant::now(),
        };
        app.apply_theme(ctx, true);
        app
    }

    fn apply_theme(&mut self, ctx: &egui::Context, force: bool) {
        let changed = self.theme.as_mut().and_then(ThemeWatcher::poll);
        if let Some(palette) = changed {
            self.palette = palette;
        } else if !force {
            return;
        }
        ctx.set_visuals(self.palette.visuals());
    }

    fn upload_frame(&mut self, ctx: &egui::Context) {
        let Some(frame) = self.engine.shared.frame.lock().unwrap().take() else { return };
        let output = ColorImage::from_rgb([frame.width as usize, frame.height as usize], &frame.output);
        let overview = ColorImage::from_rgb([OVERVIEW_WIDTH as usize, OVERVIEW_HEIGHT as usize], &frame.overview);
        set_texture(ctx, &mut self.preview, "preview", output);
        set_texture(ctx, &mut self.overview, "overview", overview);
    }

    fn viewport(&self) -> Viewport {
        *self.engine.shared.viewport.lock().unwrap()
    }

    fn update_viewport(&self, change: impl FnOnce(&mut Viewport)) {
        change(&mut self.engine.shared.viewport.lock().unwrap());
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.heading("Omashu Camera");
        ui.add_space(8.0);
        // Leave room for the zoom value box next to the slider.
        ui.spacing_mut().slider_width = ui.available_width() - 64.0;

        let mut viewport = self.viewport();
        let before = viewport;
        ui.label("Zoom");
        ui.add(egui::Slider::new(&mut viewport.zoom, 1.0..=MAX_ZOOM).logarithmic(true).fixed_decimals(2).suffix("×"));
        ui.add_enabled_ui(viewport.zoom > 1.0, |ui| {
            ui.label("Pan horizontal");
            ui.add(egui::Slider::new(&mut viewport.center_x, 0.0..=1.0).show_value(false));
            ui.label("Pan vertical");
            ui.add(egui::Slider::new(&mut viewport.center_y, 0.0..=1.0).show_value(false));
        });
        ui.add_space(4.0);
        if ui.button("Reset").clicked() {
            viewport.reset();
        }
        if viewport != before {
            viewport.clamp();
            self.update_viewport(|v| *v = viewport);
        }

        ui.add_space(12.0);
        ui.label("Source");
        if let Some(texture) = &self.overview {
            let width = ui.available_width();
            let size = Vec2::new(width, width * OVERVIEW_HEIGHT as f32 / OVERVIEW_WIDTH as f32);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().image(texture.id(), rect, full_uv(), Color32::WHITE);
            let visible = Rect::from_center_size(
                rect.min + Vec2::new(viewport.center_x * rect.width(), viewport.center_y * rect.height()),
                rect.size() / viewport.zoom,
            );
            ui.painter().rect_stroke(visible, 0.0, Stroke::new(2.0, self.palette.accent), egui::StrokeKind::Inside);
        }

        ui.add_space(12.0);
        ui.separator();
        let status = self.engine.shared.status.lock().unwrap().clone();
        status_line(ui, "Camera", &status.camera, &self.palette);
        status_line(ui, "Virtual camera", &status.virtual_camera, &self.palette);
        ui.label(format!("{:.0} fps", status.fps));
        ui.label(format!("Theme: {}", self.palette.name));
        ui.add_space(8.0);
        ui.small("Drag to pan · scroll to zoom · double-click to reset");
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        let Some(texture) = &self.preview else {
            ui.centered_and_justified(|ui| ui.label("Waiting for the camera…"));
            return;
        };
        let available = ui.available_size();
        let aspect = texture.aspect_ratio();
        let size = if available.x / available.y > aspect {
            Vec2::new(available.y * aspect, available.y)
        } else {
            Vec2::new(available.x, available.x / aspect)
        };
        let rect = Rect::from_center_size(ui.max_rect().center(), size);
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        ui.painter().image(texture.id(), rect, full_uv(), Color32::WHITE);

        if response.dragged() {
            let delta = response.drag_delta();
            self.update_viewport(|v| v.pan_by_view(-delta.x / rect.width(), -delta.y / rect.height()));
        }
        if response.double_clicked() {
            self.update_viewport(Viewport::reset);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0
                && let Some(pointer) = response.hover_pos()
            {
                let anchor = anchor_in(rect, pointer);
                let factor = (scroll * SCROLL_ZOOM_SPEED).exp();
                self.update_viewport(|v| v.zoom_at(factor, anchor.x, anchor.y));
            }
        }
        if response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        if self.last_theme_poll.elapsed() >= THEME_POLL {
            self.last_theme_poll = Instant::now();
            self.apply_theme(ctx, false);
        }
        // Keep polling the theme even when no frames arrive.
        ctx.request_repaint_after(THEME_POLL);
        self.upload_frame(ctx);

        egui::Panel::right("controls").resizable(false).exact_size(260.0).show(ui, |ui| {
            self.controls(ui);
        });
        egui::CentralPanel::default().show(ui, |ui| self.preview(ui));
    }
}

fn set_texture(ctx: &egui::Context, slot: &mut Option<TextureHandle>, name: &str, image: ColorImage) {
    match slot {
        Some(texture) => texture.set(image, TextureOptions::LINEAR),
        None => *slot = Some(ctx.load_texture(name, image, TextureOptions::LINEAR)),
    }
}

fn full_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// Pointer position inside `rect`, normalized to 0..=1.
fn anchor_in(rect: Rect, pointer: Pos2) -> Pos2 {
    let local = (pointer - rect.min) / rect.size();
    Pos2::new(local.x.clamp(0.0, 1.0), local.y.clamp(0.0, 1.0))
}

fn status_line(ui: &mut egui::Ui, label: &str, status: &Result<String, String>, palette: &Palette) {
    match status {
        Ok(text) => ui.label(format!("{label}: {text}")),
        Err(error) => ui.colored_label(palette.urgent, format!("{label}: {error}")),
    };
}
