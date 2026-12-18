//! Small, palette-aware widgets shared by the camera controls.

use egui::{Color32, CornerRadius, Response, Sense, Stroke, Vec2, Widget};

use crate::theme::Palette;

/// Palette colors for a toggle in its current state.
pub fn toggle_colors(palette: &Palette, on: bool, enabled: bool) -> (Color32, Color32) {
    let track = if on { palette.accent } else { palette.border };
    let knob = if on { palette.bg } else { palette.fg };
    if enabled {
        (track, knob)
    } else {
        (track.gamma_multiply(0.45), knob.gamma_multiply(0.45))
    }
}

/// A compact pill-shaped on/off control that follows the active palette.
pub struct Toggle<'a> {
    on: &'a mut bool,
    palette: &'a Palette,
}

impl<'a> Toggle<'a> {
    pub fn new(on: &'a mut bool, palette: &'a Palette) -> Self {
        Self { on, palette }
    }
}

impl Widget for Toggle<'_> {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let desired_size = Vec2::new(46.0, 30.0);
        let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
        if response.clicked() && ui.is_enabled() {
            *self.on = !*self.on;
            response.mark_changed();
        }

        let (track, knob) = toggle_colors(self.palette, *self.on, ui.is_enabled());
        let radius = rect.height() / 2.0;
        ui.painter().rect_filled(rect, radius, track);
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, self.palette.border), egui::StrokeKind::Inside);
        let knob_center = egui::pos2(
            if *self.on { rect.right() - radius } else { rect.left() + radius },
            rect.center().y,
        );
        ui.painter().circle_filled(knob_center, radius - 4.0, knob);
        response
    }
}

/// A padded palette-surface section with a heading.
pub fn card(ui: &mut egui::Ui, palette: &Palette, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.heading(title);
            ui.add_space(8.0);
            add_contents(ui);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_colors_follow_palette() {
        let palette = Palette::default();
        assert_eq!(toggle_colors(&palette, true, true), (palette.accent, palette.bg));
        assert_eq!(toggle_colors(&palette, false, true), (palette.border, palette.fg));
    }

    #[test]
    fn disabled_toggle_colors_are_dimmed() {
        let palette = Palette::default();
        let (track, knob) = toggle_colors(&palette, true, false);
        assert_eq!(track, palette.accent.gamma_multiply(0.45));
        assert_eq!(knob, palette.bg.gamma_multiply(0.45));
    }
}
