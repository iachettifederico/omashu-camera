//! The GUI: on-video crop editing, viewport controls, and palette theming that follows
//! omashu_os preset switches.

use std::time::{Duration, Instant};

use egui::{Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2};

use crate::crop_edit::{Handle, draw_crop, handles, hit_handle, move_crop, resize_crop};
use crate::engine::{Engine, OVERVIEW_HEIGHT, OVERVIEW_WIDTH};
use crate::theme::{Palette, ThemeWatcher};
use crate::viewport::{Crop, MAX_ZOOM, Viewport};

/// How often to check whether the omashu_os theme changed.
const THEME_POLL: Duration = Duration::from_secs(1);
/// How long the on-video toolbar remains visible after the pointer leaves the video.
const TOOLBAR_FADE: Duration = Duration::from_millis(900);
/// Zoom change per scroll point: 120 points (one wheel notch) ≈ ×1.27.
const SCROLL_ZOOM_SPEED: f32 = 0.002;
/// Width and height of a resize handle in screen points.
const HANDLE_SIZE: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    MoveZoom,
    Crop,
}

#[derive(Clone, Copy)]
enum CropDrag {
    Move { start: [f32; 2], crop: Crop },
    Resize { handle: Handle, crop: Crop },
    Draw { start: [f32; 2] },
}

pub struct App {
    engine: Engine,
    preview: Option<TextureHandle>,
    overview: Option<TextureHandle>,
    theme: Option<ThemeWatcher>,
    palette: Palette,
    last_theme_poll: Instant,
    tool: Tool,
    crop_drag: Option<CropDrag>,
    toolbar_until: Instant,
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
            tool: Tool::MoveZoom,
            crop_drag: None,
            toolbar_until: Instant::now(),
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
            let crop = normalized_rect(rect, viewport.crop);
            ui.painter().rect_stroke(crop, 0.0, Stroke::new(2.0, self.palette.accent), egui::StrokeKind::Inside);
            let visible = normalized_rect(rect, viewport.visible_crop());
            ui.painter().rect_stroke(visible, 0.0, Stroke::new(1.0, self.palette.fg), egui::StrokeKind::Inside);
        }
        ui.small(format!(
            "Crop: {:.0}% × {:.0}%",
            viewport.crop.width * 100.0,
            viewport.crop.height * 100.0
        ));

        ui.add_space(12.0);
        ui.separator();
        let status = self.engine.shared.status.lock().unwrap().clone();
        status_line(ui, "Camera", &status.camera, &self.palette);
        status_line(ui, "Virtual camera", &status.virtual_camera, &self.palette);
        ui.label(format!("{:.0} fps", status.fps));
        ui.label(format!("Theme: {}", self.palette.name));
        ui.add_space(8.0);
        ui.small("Use the video toolbar for Move/Zoom, Crop, and Reset.");
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        let Some(preview) = &self.preview else {
            ui.centered_and_justified(|ui| ui.label("Waiting for the camera…"));
            return;
        };
        let preview_id = preview.id();
        let aspect = preview.aspect_ratio();
        let available = ui.available_size();
        let size = if available.x / available.y > aspect {
            Vec2::new(available.y * aspect, available.y)
        } else {
            Vec2::new(available.x, available.x / aspect)
        };
        let rect = Rect::from_center_size(ui.max_rect().center(), size);
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        if response.hovered() {
            self.toolbar_until = Instant::now() + TOOLBAR_FADE;
        }

        if self.tool == Tool::Crop {
            self.edit_crop(&response, rect);
        } else {
            self.move_zoom(&response, rect);
        }

        let texture_id = if self.tool == Tool::Crop {
            self.overview.as_ref().map(TextureHandle::id).unwrap_or(preview_id)
        } else {
            preview_id
        };
        ui.painter().image(texture_id, rect, full_uv(), Color32::WHITE);
        if self.tool == Tool::Crop {
            self.paint_crop_overlay(ui, rect, self.viewport().crop);
        }
        self.toolbar(ui, rect);
    }

    fn move_zoom(&mut self, response: &egui::Response, rect: Rect) {
        if response.dragged() {
            let delta = response.drag_delta();
            self.update_viewport(|v| v.pan_by_view(-delta.x / rect.width(), -delta.y / rect.height()));
        }
        if response.double_clicked() {
            self.update_viewport(Viewport::reset);
        }
        if response.hovered() {
            let scroll = response.ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0
                && let Some(pointer) = response.hover_pos()
            {
                let anchor = anchor_in(rect, pointer);
                let factor = (scroll * SCROLL_ZOOM_SPEED).exp();
                self.update_viewport(|v| v.zoom_at(factor, anchor.x, anchor.y));
            }
        }
        if response.dragged() {
            response.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            response.ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
    }

    fn edit_crop(&mut self, response: &egui::Response, rect: Rect) {
        let pointer = response.interact_pointer_pos().map(|point| normalized_point(rect, point));
        if response.drag_started()
            && let Some(point) = pointer
        {
            let crop = self.viewport().crop;
            self.crop_drag = Some(if let Some(handle) = hit_handle(crop, point, HANDLE_SIZE / rect.width().min(rect.height())) {
                CropDrag::Resize { handle, crop }
            } else if contains(crop, point) {
                CropDrag::Move { start: point, crop }
            } else {
                CropDrag::Draw { start: point }
            });
        }
        if response.dragged()
            && let (Some(drag), Some(point)) = (self.crop_drag, pointer)
        {
            let crop = match drag {
                CropDrag::Move { start, crop } => move_crop(crop, [point[0] - start[0], point[1] - start[1]]),
                CropDrag::Resize { handle, crop } => resize_crop(crop, handle, point),
                CropDrag::Draw { start } => draw_crop(start, point),
            };
            self.update_viewport(|v| v.set_crop(crop));
        }
        if response.drag_stopped() {
            self.crop_drag = None;
        }
        if response.hovered() {
            response.ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }

    fn paint_crop_overlay(&self, ui: &egui::Ui, rect: Rect, crop: Crop) {
        let crop_rect = normalized_rect(rect, crop);
        let shade = Color32::from_black_alpha(150);
        let painter = ui.painter();
        painter.rect_filled(Rect::from_min_max(rect.min, Pos2::new(rect.max.x, crop_rect.min.y)), 0.0, shade);
        painter.rect_filled(Rect::from_min_max(Pos2::new(rect.min.x, crop_rect.max.y), rect.max), 0.0, shade);
        painter.rect_filled(Rect::from_min_max(Pos2::new(rect.min.x, crop_rect.min.y), Pos2::new(crop_rect.min.x, crop_rect.max.y)), 0.0, shade);
        painter.rect_filled(Rect::from_min_max(Pos2::new(crop_rect.max.x, crop_rect.min.y), Pos2::new(rect.max.x, crop_rect.max.y)), 0.0, shade);
        painter.rect_stroke(crop_rect, 0.0, Stroke::new(2.0, self.palette.accent), egui::StrokeKind::Inside);
        for (_, point) in handles(crop) {
            let center = point_in(rect, point);
            let handle = Rect::from_center_size(center, Vec2::splat(HANDLE_SIZE));
            painter.rect_filled(handle, 2.0, self.palette.surface);
            painter.rect_stroke(handle, 2.0, Stroke::new(1.0, self.palette.accent), egui::StrokeKind::Inside);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, preview_rect: Rect) {
        let now = Instant::now();
        if now >= self.toolbar_until {
            return;
        }
        let remaining = self.toolbar_until - now;
        let fade = (remaining.as_secs_f32() / TOOLBAR_FADE.as_secs_f32()).clamp(0.0, 1.0);
        ui.ctx().request_repaint_after(remaining);
        let palette = self.palette.clone();
        let tool = &mut self.tool;
        let reset = &self.engine.shared.viewport;
        egui::Area::new(egui::Id::unique("video_toolbar"))
            .fixed_pos(preview_rect.min + Vec2::splat(12.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(palette.bg.gamma_multiply(0.92).linear_multiply(fade))
                    .stroke(Stroke::new(1.0, palette.surface.linear_multiply(fade)))
                    .corner_radius(6.0)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.visuals_mut().override_text_color = Some(palette.fg.linear_multiply(fade));
                        ui.horizontal(|ui| {
                            let move_button = egui::Button::new("Move/Zoom").fill(if *tool == Tool::MoveZoom { palette.accent } else { palette.surface }.linear_multiply(fade));
                            if ui.add(move_button).clicked() {
                                *tool = Tool::MoveZoom;
                            }
                            let crop_button = egui::Button::new("Crop").fill(if *tool == Tool::Crop { palette.accent } else { palette.surface }.linear_multiply(fade));
                            if ui.add(crop_button).clicked() {
                                *tool = Tool::Crop;
                            }
                            if ui.add(egui::Button::new("Reset").fill(palette.surface.linear_multiply(fade))).clicked() {
                                reset.lock().unwrap().reset();
                            }
                        });
                    });
            });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        if self.last_theme_poll.elapsed() >= THEME_POLL {
            self.last_theme_poll = Instant::now();
            self.apply_theme(ctx, false);
        }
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
    let point = normalized_point(rect, pointer);
    Pos2::new(point[0], point[1])
}

fn normalized_point(rect: Rect, point: Pos2) -> [f32; 2] {
    let local = (point - rect.min) / rect.size();
    [local.x.clamp(0.0, 1.0), local.y.clamp(0.0, 1.0)]
}

fn point_in(rect: Rect, point: [f32; 2]) -> Pos2 {
    rect.min + rect.size() * Vec2::new(point[0], point[1])
}

fn normalized_rect(rect: Rect, crop: Crop) -> Rect {
    Rect::from_min_size(point_in(rect, [crop.x, crop.y]), rect.size() * Vec2::new(crop.width, crop.height))
}

fn contains(crop: Crop, point: [f32; 2]) -> bool {
    point[0] >= crop.x && point[0] <= crop.right() && point[1] >= crop.y && point[1] <= crop.bottom()
}

fn status_line(ui: &mut egui::Ui, label: &str, status: &Result<String, String>, palette: &Palette) {
    match status {
        Ok(text) => ui.label(format!("{label}: {text}")),
        Err(error) => ui.colored_label(palette.urgent, format!("{label}: {error}")),
    };
}
