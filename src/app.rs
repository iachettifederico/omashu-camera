//! The GUI: one output region, editor/output previews, and palette theming.

use std::time::{Duration, Instant};
use egui::{Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2};
use crate::crop_edit::{contains, grab_pan, handles, hit_handle, output_content_uv, screen_to_source, source_to_screen, Handle};
use crate::engine::{reset_effects, EffectsState, Engine, PreviewMode, OVERVIEW_HEIGHT, OVERVIEW_WIDTH};
use crate::theme::{Palette, ThemeWatcher};
use crate::viewport::{Region, MAX_ZOOM};
use crate::widgets::{Toggle, card, stepped_slider};

const THEME_POLL: Duration = Duration::from_secs(1);
const TOOLBAR_FADE: Duration = Duration::from_millis(900);
const SCROLL_ZOOM_SPEED: f32 = 0.002;
const HANDLE_SIZE: f32 = 10.0;
/// How far from an edge or corner of the region, in screen pixels, a drag still grabs it.
const GRAB_DISTANCE: f32 = 12.0;

fn grab_tolerance(rect: Rect) -> [f32; 2] {
    [GRAB_DISTANCE / rect.width(), GRAB_DISTANCE / rect.height()]
}

#[derive(Clone, Copy)]
enum RegionDrag { Move { start: [f32; 2], region: Region }, Resize { handle: Handle, region: Region } }

pub struct App {
    engine: Engine, preview: Option<TextureHandle>, effected_preview: Option<TextureHandle>, overview: Option<TextureHandle>,
    theme: Option<ThemeWatcher>, palette: Palette, last_theme_poll: Instant,
    mode: PreviewMode, mirrored: bool, region_drag: Option<RegionDrag>, toolbar_until: Instant,
    source_size: [u32; 2], output_size: [u32; 2], has_effected_preview: bool,
}

impl App {
    pub fn new(ctx: &egui::Context, engine: Engine, theme: Option<ThemeWatcher>) -> Self {
        let mut app = Self { engine, preview: None, effected_preview: None, overview: None, theme, palette: Palette::default(), last_theme_poll: Instant::now(), mode: PreviewMode::Editor, mirrored: false, region_drag: None, toolbar_until: Instant::now(), source_size: [1, 1], output_size: [1, 1], has_effected_preview: false };
        app.apply_theme(ctx, true); app
    }
    fn apply_theme(&mut self, ctx: &egui::Context, force: bool) {
        let changed = self.theme.as_mut().and_then(ThemeWatcher::poll);
        if let Some(palette) = changed { self.palette = palette; } else if !force { return; }
        ctx.set_global_style(self.palette.style());
    }
    fn upload_frame(&mut self, ctx: &egui::Context) {
        let Some(frame) = self.engine.shared.frame.lock().unwrap().take() else { return };
        self.source_size = [frame.source_width, frame.source_height];
        self.output_size = [frame.output_width, frame.output_height];
        self.has_effected_preview = frame.effected_output.is_some();
        set_texture(ctx, &mut self.preview, "preview", ColorImage::from_rgb([frame.width as usize, frame.height as usize], &frame.preview));
        if let Some(output) = frame.effected_output {
            set_texture(ctx, &mut self.effected_preview, "effected_preview", ColorImage::from_rgb([frame.output_width as usize, frame.output_height as usize], &output));
        }
        set_texture(ctx, &mut self.overview, "overview", ColorImage::from_rgb([OVERVIEW_WIDTH as usize, OVERVIEW_HEIGHT as usize], &frame.overview));
    }
    fn region(&self) -> Region { *self.engine.shared.region.lock().unwrap() }
    fn update_region(&self, change: impl FnOnce(&mut Region)) { change(&mut self.engine.shared.region.lock().unwrap()); }
    fn reset(&self) { self.update_region(Region::reset); }
    fn set_mode(&mut self, mode: PreviewMode) { self.mode = mode; *self.engine.shared.preview_mode.lock().unwrap() = mode; }
    fn effects(&self) -> EffectsState { self.engine.shared.effects.lock().unwrap().clone() }
    fn update_effects(&self, effects: EffectsState) { *self.engine.shared.effects.lock().unwrap() = effects; }

    fn effects_controls(&self, ui: &mut egui::Ui) {
        let mut effects = self.effects();
        let before = effects.clone();
        let status = self.engine.shared.status.lock().unwrap().clone();
        let available = status.effects.is_ok();
        card(ui, &self.palette, "Effects", |ui| {
            ui.horizontal(|ui| {
                ui.label("Effects");
                let switch = ui.add_enabled(available, Toggle::new(&mut effects.enabled, &self.palette));
                if let Err(reason) = &status.effects { switch.on_hover_text(reason); }
            });
            match &status.effects {
                Ok(adapter) => ui.small(format!("GPU: {adapter}")),
                Err(reason) => ui.colored_label(self.palette.urgent, format!("Effects unavailable: {reason}")),
            };
            ui.add_enabled_ui(available && effects.enabled, |ui| {
                effect_block(ui, &self.palette, |ui| {
                    effect_toggle(ui, "Pixelate", &mut effects.settings.pixelate.enabled, &self.palette);
                    ui.add_enabled_ui(effects.settings.pixelate.enabled, |ui| {
                        let value = effects.settings.pixelate.block_size.to_string();
                        slider_row(ui, "Block size", value, |ui| stepped_slider(ui, "pixelate_block", &mut effects.settings.pixelate.block_size, 1..=64, 1, &self.palette, |ui, value, _id| ui.add(egui::Slider::new(value, 1..=64).show_value(false))));
                    });
                });
                effect_block(ui, &self.palette, |ui| {
                    effect_toggle(ui, "Blur", &mut effects.settings.blur.enabled, &self.palette);
                    ui.add_enabled_ui(effects.settings.blur.enabled, |ui| {
                        let value = effects.settings.blur.radius.to_string();
                        slider_row(ui, "Radius (px)", value, |ui| stepped_slider(ui, "blur_radius", &mut effects.settings.blur.radius, 0..=32, 1, &self.palette, |ui, value, _id| ui.add(egui::Slider::new(value, 0..=32).show_value(false))));
                    });
                });
                effect_block(ui, &self.palette, |ui| {
                    effect_toggle(ui, "Black and white", &mut effects.settings.black_and_white.enabled, &self.palette);
                });
                effect_block(ui, &self.palette, |ui| {
                    effect_toggle(ui, "Tint", &mut effects.settings.tint.enabled, &self.palette);
                    ui.add_enabled_ui(effects.settings.tint.enabled, |ui| {
                        ui.horizontal(|ui| { ui.label("Color"); ui.color_edit_button_srgb(&mut effects.settings.tint.color); });
                        let value = format!("{:.2}", effects.settings.tint.strength);
                        slider_row(ui, "Strength", value, |ui| stepped_slider(ui, "tint_strength", &mut effects.settings.tint.strength, 0.0..=1.0, 0.01, &self.palette, |ui, value, _id| ui.add(egui::Slider::new(value, 0.0..=1.0).show_value(false))));
                    });
                });
            });
            if ui.button("Reset effects").clicked() { effects = reset_effects(&effects); }
        });
        if effects != before { self.update_effects(effects); }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.heading("Omashu Camera");
        let mut region = self.region(); let before = region;
        card(ui, &self.palette, "View", |ui| {
            let mut zoom = region.zoom();
            let value = format!("{zoom:.2}×");
            slider_row(ui, "Zoom", value, |ui| stepped_slider(ui, "zoom", &mut zoom, 1.0..=MAX_ZOOM, 0.01, &self.palette, |ui, value, _id| ui.add(egui::Slider::new(value, 1.0..=MAX_ZOOM).logarithmic(true).fixed_decimals(2).show_value(false))));
            if zoom != region.zoom() { region.set_zoom(zoom); }
            ui.add_enabled_ui(region.width < 1.0 || region.height < 1.0, |ui| {
                let center = region.center(); let mut center_x = center[0]; let mut center_y = center[1];
                let x_value = format!("{center_x:.2}"); let y_value = format!("{center_y:.2}");
                slider_row(ui, "Pan horizontal", x_value, |ui| stepped_slider(ui, "pan_horizontal", &mut center_x, 0.0..=1.0, 0.005, &self.palette, |ui, value, _id| ui.add(egui::Slider::new(value, 0.0..=1.0).show_value(false))));
                slider_row(ui, "Pan vertical", y_value, |ui| stepped_slider(ui, "pan_vertical", &mut center_y, 0.0..=1.0, 0.005, &self.palette, |ui, value, _id| ui.add(egui::Slider::new(value, 0.0..=1.0).show_value(false))));
                region = region.moved([center_x - center[0], center_y - center[1]]);
            });
            if ui.button("Reset").clicked() { region.reset(); }
        });
        if region != before { self.update_region(|current| *current = region); }
        self.effects_controls(ui);
        card(ui, &self.palette, "Source", |ui| {
            if let Some(texture) = &self.overview {
                let width = ui.available_width(); let size = Vec2::new(width, width * OVERVIEW_HEIGHT as f32 / OVERVIEW_WIDTH as f32);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover()); ui.painter().image(texture.id(), rect, full_uv(), Color32::WHITE);
                ui.painter().rect_stroke(normalized_rect(rect, self.region(), false), 0.0, Stroke::new(2.0, self.palette.accent), egui::StrokeKind::Inside);
            }
            let region = self.region(); ui.small(format!("Output region: {:.0}% × {:.0}%", region.width * 100.0, region.height * 100.0));
        });
        let status = self.engine.shared.status.lock().unwrap().clone();
        card(ui, &self.palette, "Status", |ui| {
            status_line(ui, "Camera", &status.camera, &self.palette); status_line(ui, "Virtual camera", &status.virtual_camera, &self.palette);
            ui.label(format!("{:.0} fps", status.fps)); ui.label(format!("Theme: {}", self.palette.name));
            if ui.button("Reload theme").clicked() && let Some(theme) = &mut self.theme { theme.reload(); }
            ui.small("Scroll or drag the video to edit the output region. Double-click resets it.");
        });
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        let Some(preview) = &self.preview else { ui.centered_and_justified(|ui| ui.label("Waiting for the camera…")); return };
        // Fit inside the central panel only, and clip to it so the video never covers the side panel.
        let area = ui.max_rect(); ui.set_clip_rect(area.intersect(ui.clip_rect()));
        let aspect = preview.aspect_ratio(); let available = area.size();
        let size = if available.x / available.y > aspect { Vec2::new(available.y * aspect, available.y) } else { Vec2::new(available.x, available.x / aspect) };
        let rect = Rect::from_center_size(area.center(), size); let response = ui.allocate_rect(rect, Sense::click_and_drag());
        if response.hovered() { self.toolbar_until = Instant::now() + TOOLBAR_FADE; }
        ui.painter().image(preview.id(), rect, preview_uv(self.mirrored), Color32::WHITE);
        match self.mode { PreviewMode::Editor => self.edit_region(ui, &response, rect), PreviewMode::Output => self.navigate_output(&response, rect) }
        self.toolbar(ui, rect);
    }
    fn edit_region(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
        let pointer = response.interact_pointer_pos().map(|point| screen_point_to_source(rect, point, Region::full(), self.mirrored));
        if response.drag_started() && let Some(point) = pointer {
            let region = self.region(); self.region_drag = Some(if let Some(handle) = hit_handle(region, point, grab_tolerance(rect)) { RegionDrag::Resize { handle, region } } else { RegionDrag::Move { start: point, region } });
        }
        if response.dragged() && let (Some(drag), Some(point)) = (self.region_drag, pointer) {
            let region = match drag { RegionDrag::Move { start, region } => region.moved([point[0] - start[0], point[1] - start[1]]), RegionDrag::Resize { handle, region } => region.resized(handle, point) };
            self.update_region(|current| *current = region);
        }
        if response.drag_stopped() { self.region_drag = None; }
        if response.double_clicked() { self.reset(); }
        if response.hovered() { self.zoom_response(response, self.region(), |_, point| screen_point_to_source(rect, point, Region::full(), self.mirrored)); self.editor_cursor(response, rect); }
        self.paint_region_overlay(ui, rect, self.region());
    }
    fn navigate_output(&mut self, response: &egui::Response, rect: Rect) {
        let region = self.region(); let content = output_content_rect(rect, region, self.source_size);
        let pointer = response.interact_pointer_pos().map(|point| normalized_point(content, point));
        if response.drag_started() && let Some(start) = pointer { self.region_drag = Some(RegionDrag::Move { start, region }); }
        if response.dragged() && let (Some(RegionDrag::Move { start, region }), Some(point)) = (self.region_drag, pointer) { self.update_region(|current| *current = grab_pan(region, start, point, self.mirrored)); }
        if response.drag_stopped() { self.region_drag = None; }
        if response.double_clicked() { self.reset(); }
        if response.hovered() { self.zoom_response(response, region, |region, point| output_anchor(rect, region, self.source_size, point, self.mirrored)); if response.dragged() { response.ctx.set_cursor_icon(egui::CursorIcon::Grabbing); } else { response.ctx.set_cursor_icon(egui::CursorIcon::Grab); } }
    }
    fn zoom_response(&self, response: &egui::Response, region: Region, anchor: impl Fn(Region, Pos2) -> [f32; 2]) {
        let scroll = response.ctx.input(|input| input.smooth_scroll_delta.y);
        if scroll != 0.0 && let Some(pointer) = response.hover_pos() { let point = anchor(region, pointer); self.update_region(|current| current.scale_at((scroll * SCROLL_ZOOM_SPEED).exp(), point)); }
    }
    fn editor_cursor(&self, response: &egui::Response, rect: Rect) {
        let Some(pointer) = response.hover_pos() else { return }; let region = self.region();
        let point = screen_point_to_source(rect, pointer, Region::full(), self.mirrored);
        let icon = match hit_handle(region, point, grab_tolerance(rect)) {
            Some(Handle::North | Handle::South) => egui::CursorIcon::ResizeVertical,
            Some(Handle::East | Handle::West) => egui::CursorIcon::ResizeHorizontal,
            Some(Handle::NorthWest | Handle::SouthEast) => if self.mirrored { egui::CursorIcon::ResizeNeSw } else { egui::CursorIcon::ResizeNwSe },
            Some(Handle::NorthEast | Handle::SouthWest) => if self.mirrored { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw },
            None if contains(region, point) => if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab },
            None => egui::CursorIcon::Default,
        }; response.ctx.set_cursor_icon(icon);
    }
    fn paint_region_overlay(&self, ui: &egui::Ui, rect: Rect, region: Region) {
        let selected = normalized_rect(rect, region, self.mirrored); let shade = Color32::from_black_alpha(150); let painter = ui.painter();
        if self.has_effected_preview && let Some(effect) = &self.effected_preview {
            let [[min_x, min_y], [max_x, max_y]] = output_content_uv(region, self.source_size, self.output_size);
            let uv = if self.mirrored { Rect::from_min_max(Pos2::new(max_x, min_y), Pos2::new(min_x, max_y)) } else { Rect::from_min_max(Pos2::new(min_x, min_y), Pos2::new(max_x, max_y)) };
            painter.image(effect.id(), selected, uv, Color32::WHITE);
        }
        painter.rect_filled(Rect::from_min_max(rect.min, Pos2::new(rect.max.x, selected.min.y)), 0.0, shade); painter.rect_filled(Rect::from_min_max(Pos2::new(rect.min.x, selected.max.y), rect.max), 0.0, shade);
        painter.rect_filled(Rect::from_min_max(Pos2::new(rect.min.x, selected.min.y), Pos2::new(selected.min.x, selected.max.y)), 0.0, shade); painter.rect_filled(Rect::from_min_max(Pos2::new(selected.max.x, selected.min.y), Pos2::new(rect.max.x, selected.max.y)), 0.0, shade);
        painter.rect_stroke(selected, 0.0, Stroke::new(2.0, self.palette.accent), egui::StrokeKind::Inside);
        for (_, point) in handles(region) { let handle = Rect::from_center_size(source_point_to_screen(rect, point, Region::full(), self.mirrored), Vec2::splat(HANDLE_SIZE)); painter.rect_filled(handle, 2.0, self.palette.surface); painter.rect_stroke(handle, 2.0, Stroke::new(1.0, self.palette.accent), egui::StrokeKind::Inside); }
    }
    fn toolbar(&mut self, ui: &mut egui::Ui, preview_rect: Rect) {
        let now = Instant::now(); if now >= self.toolbar_until { return; } let remaining = self.toolbar_until - now; let fade = (remaining.as_secs_f32() / TOOLBAR_FADE.as_secs_f32()).clamp(0.0, 1.0); ui.ctx().request_repaint_after(remaining);
        let palette = self.palette.clone(); let mode = self.mode; let mut selected = None; let mut mirrored = None;
        egui::Area::new(egui::Id::unique("video_toolbar")).fixed_pos(preview_rect.min + Vec2::splat(12.0)).show(ui.ctx(), |ui| egui::Frame::new().fill(palette.bg.gamma_multiply(0.92).linear_multiply(fade)).stroke(Stroke::new(1.0, palette.border.linear_multiply(fade))).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(palette.fg.linear_multiply(fade));
            ui.horizontal(|ui| {
                for (label, candidate) in [("Editor", PreviewMode::Editor), ("Output", PreviewMode::Output)] {
                    let fill = if mode == candidate { palette.accent.linear_multiply(fade) } else { palette.surface.linear_multiply(fade) };
                    if ui.add_sized(Vec2::new(76.0, 32.0), egui::Button::new(label).fill(fill)).clicked() { selected = Some(candidate); }
                }
                let mirror_fill = if self.mirrored { palette.accent.linear_multiply(fade) } else { palette.surface.linear_multiply(fade) };
                if ui.add_sized(Vec2::new(76.0, 32.0), egui::Button::new("Mirror").fill(mirror_fill)).clicked() { mirrored = Some(!self.mirrored); }
                if ui.add_sized(Vec2::new(68.0, 32.0), egui::Button::new("Reset").fill(palette.surface.linear_multiply(fade))).clicked() { self.reset(); }
            });
        }));
        if let Some(mode) = selected { self.set_mode(mode); }
        if let Some(mirrored) = mirrored { self.mirrored = mirrored; }
    }
}

impl eframe::App for App { fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) { let ctx = ui.ctx().clone(); if self.last_theme_poll.elapsed() >= THEME_POLL { self.last_theme_poll = Instant::now(); self.apply_theme(&ctx, false); } ctx.request_repaint_after(THEME_POLL); self.upload_frame(&ctx); egui::Panel::right("controls").resizable(false).exact_size(320.0).show(ui, |ui| {
            // Scroll instead of overflowing when the window is shorter than the controls.
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.controls(ui));
        }); egui::CentralPanel::default().show(ui, |ui| self.preview(ui)); } }

fn effect_block(ui: &mut egui::Ui, palette: &Palette, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(palette.bg.gamma_multiply(0.65))
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::same(8))
        .show(ui, add_contents);
}

fn effect_toggle(ui: &mut egui::Ui, label: &str, enabled: &mut bool, palette: &Palette) {
    ui.horizontal(|ui| { ui.label(label); ui.add(Toggle::new(enabled, palette)); });
}

fn slider_row(ui: &mut egui::Ui, label: &str, value: String, add_slider: impl FnOnce(&mut egui::Ui) -> egui::Response) -> egui::Response {
    ui.label(label);
    ui.horizontal(|ui| {
        let response = add_slider(ui);
        ui.add_sized(Vec2::new(58.0, 30.0), egui::Label::new(value).selectable(false));
        response
    }).inner
}

fn set_texture(ctx: &egui::Context, slot: &mut Option<TextureHandle>, name: &str, image: ColorImage) { match slot { Some(texture) => texture.set(image, TextureOptions::LINEAR), None => *slot = Some(ctx.load_texture(name, image, TextureOptions::LINEAR)) } }
fn full_uv() -> Rect { Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)) }
fn preview_uv(mirrored: bool) -> Rect { if mirrored { Rect::from_min_max(Pos2::new(1.0, 0.0), Pos2::new(0.0, 1.0)) } else { full_uv() } }
fn normalized_point(rect: Rect, point: Pos2) -> [f32; 2] { let local = (point - rect.min) / rect.size(); [local.x.clamp(0.0, 1.0), local.y.clamp(0.0, 1.0)] }
fn point_in(rect: Rect, point: [f32; 2]) -> Pos2 { rect.min + rect.size() * Vec2::new(point[0], point[1]) }
fn screen_point_to_source(rect: Rect, point: Pos2, visible: Region, mirrored: bool) -> [f32; 2] { screen_to_source(normalized_point(rect, point), visible, mirrored) }
fn source_point_to_screen(rect: Rect, point: [f32; 2], visible: Region, mirrored: bool) -> Pos2 { point_in(rect, source_to_screen(point, visible, mirrored)) }
fn normalized_rect(rect: Rect, region: Region, mirrored: bool) -> Rect { Rect::from_two_pos(source_point_to_screen(rect, [region.x, region.y], Region::full(), mirrored), source_point_to_screen(rect, [region.right(), region.bottom()], Region::full(), mirrored)) }
fn output_content_rect(rect: Rect, region: Region, source_size: [u32; 2]) -> Rect {
    let source_aspect = source_size[0] as f32 / source_size[1].max(1) as f32; let aspect = source_aspect * region.width / region.height;
    if rect.aspect_ratio() > aspect { Rect::from_center_size(rect.center(), Vec2::new(rect.height() * aspect, rect.height())) } else { Rect::from_center_size(rect.center(), Vec2::new(rect.width(), rect.width() / aspect)) }
}
fn output_anchor(rect: Rect, region: Region, source_size: [u32; 2], pointer: Pos2, mirrored: bool) -> [f32; 2] { screen_point_to_source(output_content_rect(rect, region, source_size), pointer, region, mirrored) }
fn status_line(ui: &mut egui::Ui, label: &str, status: &Result<String, String>, palette: &Palette) { match status { Ok(text) => { ui.label(format!("{label}: {text}")); }, Err(error) => { ui.colored_label(palette.urgent, format!("{label}: {error}")); } }; }
