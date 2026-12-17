//! Zoom and pan state, and how it maps to a crop rectangle on the source frame.
//!
//! The viewport is stored in normalized source coordinates (0.0..=1.0 on both axes)
//! so it stays valid if the capture resolution changes.

/// Largest allowed zoom factor.
pub const MAX_ZOOM: f32 = 8.0;

/// What part of the source frame is visible: a zoom factor and the visible center.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// 1.0 shows the whole frame; 2.0 shows half the width and half the height.
    pub zoom: f32,
    /// Visible center in normalized source coordinates.
    pub center_x: f32,
    pub center_y: f32,
}

/// A crop rectangle in source pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self { zoom: 1.0, center_x: 0.5, center_y: 0.5 }
    }
}

impl Viewport {
    /// Returns the viewport to the full, centered frame.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Sets the zoom (clamped to 1.0..=MAX_ZOOM), keeping the current center where possible.
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom;
        self.clamp();
    }

    /// Multiplies the zoom by `factor` while keeping the source point under `anchor_x`,
    /// `anchor_y` (normalized position inside the visible view) fixed on screen.
    pub fn zoom_at(&mut self, factor: f32, anchor_x: f32, anchor_y: f32) {
        let old = self.zoom;
        let new = clamp_zoom(old * factor);
        // Source point under the anchor, before and after the zoom change.
        let point_x = self.center_x - 0.5 / old + anchor_x / old;
        let point_y = self.center_y - 0.5 / old + anchor_y / old;
        self.zoom = new;
        self.center_x = point_x - anchor_x / new + 0.5 / new;
        self.center_y = point_y - anchor_y / new + 0.5 / new;
        self.clamp();
    }

    /// Moves the visible area by a fraction of the visible view: dragging the image right
    /// by the full view width is `pan_by_view(-1.0, 0.0)`.
    pub fn pan_by_view(&mut self, dx: f32, dy: f32) {
        self.center_x += dx / self.zoom;
        self.center_y += dy / self.zoom;
        self.clamp();
    }

    /// Keeps zoom in range and the visible area inside the frame.
    pub fn clamp(&mut self) {
        self.zoom = clamp_zoom(self.zoom);
        let half = 0.5 / self.zoom;
        self.center_x = clamp_center(self.center_x, half);
        self.center_y = clamp_center(self.center_y, half);
    }

    /// The crop rectangle for a `src_width` x `src_height` frame.
    pub fn crop_rect(&self, src_width: u32, src_height: u32) -> CropRect {
        let (x, width) = crop_axis(src_width, self.zoom, self.center_x);
        let (y, height) = crop_axis(src_height, self.zoom, self.center_y);
        CropRect { x, y, width, height }
    }
}

fn clamp_zoom(zoom: f32) -> f32 {
    if zoom.is_nan() { 1.0 } else { zoom.clamp(1.0, MAX_ZOOM) }
}

fn clamp_center(center: f32, half: f32) -> f32 {
    if center.is_nan() { 0.5 } else { center.clamp(half, 1.0 - half) }
}

/// Start and length of the visible span on one axis, in source pixels.
fn crop_axis(src_len: u32, zoom: f32, center: f32) -> (u32, u32) {
    let len = ((src_len as f32 / zoom).round() as u32).clamp(1, src_len.max(1));
    let start = (center * src_len as f32 - len as f32 / 2.0).round().max(0.0) as u32;
    (start.min(src_len.saturating_sub(len)), len)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 1280;
    const H: u32 = 720;

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn default_viewport_crops_the_whole_frame() {
        let rect = Viewport::default().crop_rect(W, H);
        assert_eq!(rect, CropRect { x: 0, y: 0, width: W, height: H });
    }

    #[test]
    fn centered_zoom_2_crops_the_middle_quarter() {
        let mut v = Viewport::default();
        v.set_zoom(2.0);
        assert_eq!(v.crop_rect(W, H), CropRect { x: 320, y: 180, width: 640, height: 360 });
    }

    #[test]
    fn zoom_is_clamped_between_1_and_max() {
        let mut v = Viewport::default();
        v.set_zoom(0.25);
        assert_eq!(v.zoom, 1.0);
        v.set_zoom(100.0);
        assert_eq!(v.zoom, MAX_ZOOM);
    }

    #[test]
    fn panning_past_the_edge_stops_at_the_frame_border() {
        let mut v = Viewport::default();
        v.set_zoom(2.0);
        v.pan_by_view(10.0, -10.0);
        let rect = v.crop_rect(W, H);
        assert_eq!(rect, CropRect { x: W - 640, y: 0, width: 640, height: 360 });
    }

    #[test]
    fn panning_at_zoom_1_does_nothing() {
        let mut v = Viewport::default();
        v.pan_by_view(0.3, 0.3);
        assert_eq!(v, Viewport::default());
    }

    #[test]
    fn pan_by_view_moves_by_a_fraction_of_the_visible_area() {
        let mut v = Viewport::default();
        v.set_zoom(4.0);
        v.pan_by_view(0.5, 0.0);
        // Visible width is 0.25, so half a view moves the center by 0.125.
        assert!(approx(v.center_x, 0.625));
        assert!(approx(v.center_y, 0.5));
    }

    #[test]
    fn zoom_at_keeps_the_anchor_point_fixed() {
        let mut v = Viewport::default();
        // Anchor at the top-left quarter point of the view: source point (0.25, 0.25).
        v.zoom_at(2.0, 0.25, 0.25);
        assert!(approx(v.zoom, 2.0));
        // With zoom 2 the view is 0.5 wide; (0.25, 0.25) must still sit at 25% of it.
        let left = v.center_x - 0.25;
        let top = v.center_y - 0.25;
        assert!(approx(left + 0.25 * 0.5, 0.25));
        assert!(approx(top + 0.25 * 0.5, 0.25));
    }

    #[test]
    fn zoom_at_near_the_edge_stays_inside_the_frame() {
        let mut v = Viewport::default();
        v.zoom_at(2.0, 0.0, 0.0);
        assert_eq!(v.crop_rect(W, H), CropRect { x: 0, y: 0, width: 640, height: 360 });
    }

    #[test]
    fn reset_restores_the_full_frame() {
        let mut v = Viewport::default();
        v.zoom_at(3.0, 0.9, 0.1);
        v.reset();
        assert_eq!(v, Viewport::default());
    }

    #[test]
    fn crop_rect_is_never_empty() {
        let mut v = Viewport::default();
        v.set_zoom(MAX_ZOOM);
        let rect = v.crop_rect(4, 4);
        assert!(rect.width >= 1 && rect.height >= 1);
        assert!(rect.x + rect.width <= 4 && rect.y + rect.height <= 4);
    }
}
