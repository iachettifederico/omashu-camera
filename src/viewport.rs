//! Crop, zoom and pan state, mapped to a source-frame pixel rectangle.
//!
//! Crop coordinates are normalized (0.0..=1.0) so they remain valid when the capture
//! resolution changes. The viewport is always constrained to the selected crop.

/// Largest allowed zoom factor.
pub const MAX_ZOOM: f32 = 8.0;
/// Smallest width or height of a normalized crop.
pub const MIN_CROP_SIZE: f32 = 0.05;

/// A rectangle in normalized source coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Crop {
    /// Creates a crop constrained to the source frame and the minimum size.
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        let width = finite_or(width, MIN_CROP_SIZE).clamp(MIN_CROP_SIZE, 1.0);
        let height = finite_or(height, MIN_CROP_SIZE).clamp(MIN_CROP_SIZE, 1.0);
        Self {
            x: finite_or(x, 0.0).clamp(0.0, 1.0 - width),
            y: finite_or(y, 0.0).clamp(0.0, 1.0 - height),
            width,
            height,
        }
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }
}

impl Default for Crop {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }
    }
}

/// What part of the crop is visible: a zoom factor and visible center in normalized
/// source coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// 1.0 shows the selected crop; 2.0 shows half of its width and height.
    pub zoom: f32,
    /// Visible center in normalized source coordinates.
    pub center_x: f32,
    pub center_y: f32,
    /// User-selected source crop. The default is the entire frame.
    pub crop: Crop,
}

/// A crop rectangle in source pixels, used by the pixel pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self { zoom: 1.0, center_x: 0.5, center_y: 0.5, crop: Crop::default() }
    }
}

impl Viewport {
    /// Returns the viewport and crop to the full, centered frame.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Sets a normalized source crop and keeps the current view within it.
    pub fn set_crop(&mut self, crop: Crop) {
        self.crop = Crop::new(crop.x, crop.y, crop.width, crop.height);
        self.clamp();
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
        let point_x = self.center_x - self.crop.width / (2.0 * old) + anchor_x * self.crop.width / old;
        let point_y = self.center_y - self.crop.height / (2.0 * old) + anchor_y * self.crop.height / old;
        self.zoom = new;
        self.center_x = point_x - anchor_x * self.crop.width / new + self.crop.width / (2.0 * new);
        self.center_y = point_y - anchor_y * self.crop.height / new + self.crop.height / (2.0 * new);
        self.clamp();
    }

    /// Moves the visible area by a fraction of the visible crop.
    pub fn pan_by_view(&mut self, dx: f32, dy: f32) {
        self.center_x += dx * self.crop.width / self.zoom;
        self.center_y += dy * self.crop.height / self.zoom;
        self.clamp();
    }

    /// Keeps zoom in range and the visible area inside the selected crop.
    pub fn clamp(&mut self) {
        self.zoom = clamp_zoom(self.zoom);
        self.crop = Crop::new(self.crop.x, self.crop.y, self.crop.width, self.crop.height);
        let half_width = self.crop.width / (2.0 * self.zoom);
        let half_height = self.crop.height / (2.0 * self.zoom);
        self.center_x = clamp_center(self.center_x, self.crop.x, self.crop.right(), half_width);
        self.center_y = clamp_center(self.center_y, self.crop.y, self.crop.bottom(), half_height);
    }

    /// The visible normalized source rectangle, preserving the crop aspect ratio.
    pub fn visible_crop(&self) -> Crop {
        Crop {
            x: self.center_x - self.crop.width / (2.0 * self.zoom),
            y: self.center_y - self.crop.height / (2.0 * self.zoom),
            width: self.crop.width / self.zoom,
            height: self.crop.height / self.zoom,
        }
    }

    /// The visible crop rectangle for a `src_width` x `src_height` frame.
    pub fn crop_rect(&self, src_width: u32, src_height: u32) -> CropRect {
        let visible = self.visible_crop();
        let (x, width) = normalized_axis(src_width, visible.x, visible.width);
        let (y, height) = normalized_axis(src_height, visible.y, visible.height);
        CropRect { x, y, width, height }
    }
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

fn clamp_zoom(zoom: f32) -> f32 {
    if zoom.is_nan() { 1.0 } else { zoom.clamp(1.0, MAX_ZOOM) }
}

fn clamp_center(center: f32, min: f32, max: f32, half: f32) -> f32 {
    finite_or(center, 0.5).clamp(min + half, max - half)
}

/// Start and length of a normalized span in source pixels.
fn normalized_axis(src_len: u32, start: f32, len: f32) -> (u32, u32) {
    let end = ((start + len) * src_len as f32).round().clamp(1.0, src_len as f32) as u32;
    let start = (start * src_len as f32).round().clamp(0.0, end.saturating_sub(1) as f32) as u32;
    (start, end - start)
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
        assert!(approx(v.center_x, 0.625));
        assert!(approx(v.center_y, 0.5));
    }

    #[test]
    fn zoom_at_keeps_the_anchor_point_fixed() {
        let mut v = Viewport::default();
        v.zoom_at(2.0, 0.25, 0.25);
        assert!(approx(v.zoom, 2.0));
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

    #[test]
    fn crop_is_normalized_clamped_and_has_a_minimum_size() {
        let crop = Crop::new(-0.1, 0.95, 0.01, 0.01);
        assert!(approx(crop.x, 0.0));
        assert!(approx(crop.y + crop.height, 1.0));
        assert!(crop.width >= MIN_CROP_SIZE);
        assert!(crop.height >= MIN_CROP_SIZE);
    }

    #[test]
    fn zoom_and_pan_stay_inside_the_crop() {
        let mut viewport = Viewport::default();
        viewport.set_crop(Crop::new(0.2, 0.3, 0.4, 0.2));
        viewport.set_zoom(2.0);
        viewport.pan_by_view(10.0, -10.0);

        let visible = viewport.visible_crop();
        assert_eq!(visible, Crop::new(0.4, 0.3, 0.2, 0.1));
        assert!(visible.x >= viewport.crop.x);
        assert!(visible.y >= viewport.crop.y);
        assert!(visible.right() <= viewport.crop.right());
        assert!(visible.bottom() <= viewport.crop.bottom());
    }
}
