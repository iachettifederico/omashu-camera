//! Small, palette-aware widgets shared by the camera controls.

use std::ops::RangeInclusive;

use egui::{Color32, CornerRadius, Id, Key, Modifiers, Response, Sense, Stroke, Ui, Vec2, Widget};

use crate::theme::Palette;

/// Palette colors for a toggle in its current state.
pub(crate) trait SliderStep: Copy {
    fn step(self, amount: Self, left_presses: usize, right_presses: usize, range: RangeInclusive<Self>) -> Self;
}

impl SliderStep for u32 {
    fn step(self, amount: Self, left_presses: usize, right_presses: usize, range: RangeInclusive<Self>) -> Self {
        self.saturating_sub(amount.saturating_mul(left_presses as u32))
            .saturating_add(amount.saturating_mul(right_presses as u32))
            .clamp(*range.start(), *range.end())
    }
}

impl SliderStep for f32 {
    fn step(self, amount: Self, left_presses: usize, right_presses: usize, range: RangeInclusive<Self>) -> Self {
        (self + amount * (right_presses as f32 - left_presses as f32)).clamp(*range.start(), *range.end())
    }
}

/// Applies counted left/right key presses to a slider value without changing its numeric type.
pub(crate) fn slider_step<T: SliderStep>(value: T, step: T, left_presses: usize, right_presses: usize, range: RangeInclusive<T>) -> T {
    value.step(step, left_presses, right_presses, range)
}

/// Adds a slider that retains keyboard focus and steps with horizontal arrow keys.
pub(crate) fn stepped_slider<T: SliderStep>(
    ui: &mut Ui,
    id_source: impl std::hash::Hash + std::fmt::Debug,
    value: &mut T,
    range: RangeInclusive<T>,
    step: T,
    palette: &Palette,
    add_slider: impl FnOnce(&mut Ui, &mut T, Id) -> Response,
) -> Response {
    ui.push_id(id_source, |ui| {
        let id = ui.next_auto_id();
        if ui.memory(|memory| memory.has_focus(id)) {
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            let (left_presses, right_presses) = ui.input_mut(|input| {
                (
                    input.count_and_consume_key(Modifiers::NONE, Key::ArrowLeft),
                    input.count_and_consume_key(Modifiers::NONE, Key::ArrowRight),
                )
            });
            *value = slider_step(*value, step, left_presses, right_presses, range);
        }

        let response = add_slider(ui, value, id);
        let focused = response.has_focus() || response.clicked() || response.drag_started();
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        if focused {
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            ui.painter().rect_stroke(response.rect.expand(2.0), 4.0, Stroke::new(2.0, palette.accent), egui::StrokeKind::Outside);
        }
        response
    }).inner
}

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

    #[test]
    fn slider_steps_are_clamped_and_keep_integer_values_integral() {
        assert_eq!(slider_step(4_u32, 1, 2, 5, 1..=8), 7);
        assert_eq!(slider_step(1_u32, 1, 4, 0, 1..=64), 1);
        assert_eq!(slider_step(63_u32, 1, 0, 4, 1..=64), 64);
    }

    #[test]
    fn slider_steps_support_fractional_values() {
        assert!((slider_step(0.5_f32, 0.01, 3, 1, 0.0..=1.0) - 0.48).abs() < f32::EPSILON);
        assert_eq!(slider_step(0.0_f32, 0.005, 1, 0, 0.0..=1.0), 0.0);
    }
}
