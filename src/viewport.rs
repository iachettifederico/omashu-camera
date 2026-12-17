//! The single output region in normalized source-frame coordinates.

/// Smallest width or height of a normalized region.
pub const MIN_REGION_SIZE: f32 = 0.05;
/// Largest zoom the side-panel slider can select.
pub const MAX_ZOOM: f32 = 1.0 / MIN_REGION_SIZE;

/// A rectangle in normalized source coordinates and the sole output-selection state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// One of the eight resize handles around a region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeHandle {
    NorthWest,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
}

impl ResizeHandle {
    pub const ALL: [Self; 8] = [
        Self::NorthWest, Self::North, Self::NorthEast, Self::East,
        Self::SouthEast, Self::South, Self::SouthWest, Self::West,
    ];
}

impl Region {
    pub const MIN_SIZE: f32 = MIN_REGION_SIZE;

    /// Creates a region constrained to the source frame and minimum size.
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        let width = finite_or(width, MIN_REGION_SIZE).clamp(MIN_REGION_SIZE, 1.0);
        let height = finite_or(height, MIN_REGION_SIZE).clamp(MIN_REGION_SIZE, 1.0);
        Self {
            x: finite_or(x, 0.0).clamp(0.0, 1.0 - width),
            y: finite_or(y, 0.0).clamp(0.0, 1.0 - height),
            width,
            height,
        }
    }

    pub fn full() -> Self { Self { x: 0.0, y: 0.0, width: 1.0, height: 1.0 } }
    pub fn right(self) -> f32 { self.x + self.width }
    pub fn bottom(self) -> f32 { self.y + self.height }
    pub fn center(self) -> [f32; 2] { [self.x + self.width / 2.0, self.y + self.height / 2.0] }

    pub fn reset(&mut self) { *self = Self::full(); }

    /// Moves the region by a normalized-source delta, clamped to the frame.
    pub fn moved(self, delta: [f32; 2]) -> Self {
        Self::new(self.x + delta[0], self.y + delta[1], self.width, self.height)
    }

    /// Scales around a source point. Factors above one zoom in; the region remains
    /// aspect-preserving and stops growing at the source-frame boundary.
    pub fn scale_at(&mut self, factor: f32, anchor: [f32; 2]) {
        if !factor.is_finite() || factor <= 0.0 { return; }
        let scale = (1.0 / factor).clamp(
            (MIN_REGION_SIZE / self.width).max(MIN_REGION_SIZE / self.height),
            (1.0 / self.width).min(1.0 / self.height),
        );
        let local_x = ((anchor[0] - self.x) / self.width).clamp(0.0, 1.0);
        let local_y = ((anchor[1] - self.y) / self.height).clamp(0.0, 1.0);
        let width = self.width * scale;
        let height = self.height * scale;
        *self = Self::new(anchor[0] - local_x * width, anchor[1] - local_y * height, width, height);
    }

    /// The UI zoom mapping: scaling about the center without changing aspect.
    pub fn zoom(self) -> f32 { 1.0 / self.width.max(self.height) }
    pub fn set_zoom(&mut self, zoom: f32) {
        let target = zoom.clamp(1.0, MAX_ZOOM);
        self.scale_at(target / self.zoom(), self.center());
    }

    /// Moves by fractions of the current region size, for drag and pan sliders.
    pub fn pan_by(&mut self, delta: [f32; 2]) {
        *self = self.moved([delta[0] * self.width, delta[1] * self.height]);
    }

    /// Resizes the selected edges while preserving the opposite edge, never inverting.
    pub fn resized(self, handle: ResizeHandle, point: [f32; 2]) -> Self {
        let (mut left, mut top, mut right, mut bottom) = (self.x, self.y, self.right(), self.bottom());
        match handle {
            ResizeHandle::NorthWest | ResizeHandle::West | ResizeHandle::SouthWest => left = point[0].clamp(0.0, right - MIN_REGION_SIZE),
            ResizeHandle::NorthEast | ResizeHandle::East | ResizeHandle::SouthEast => right = point[0].clamp(left + MIN_REGION_SIZE, 1.0),
            _ => {}
        }
        match handle {
            ResizeHandle::NorthWest | ResizeHandle::North | ResizeHandle::NorthEast => top = point[1].clamp(0.0, bottom - MIN_REGION_SIZE),
            ResizeHandle::SouthWest | ResizeHandle::South | ResizeHandle::SouthEast => bottom = point[1].clamp(top + MIN_REGION_SIZE, 1.0),
            _ => {}
        }
        Self::new(left, top, right - left, bottom - top)
    }

    /// The pixel rectangle selected from a source frame.
    pub fn source_rect(self, src_width: u32, src_height: u32) -> CropRect {
        let (x, width) = normalized_axis(src_width, self.x, self.width);
        let (y, height) = normalized_axis(src_height, self.y, self.height);
        CropRect { x, y, width, height }
    }
}

impl Default for Region { fn default() -> Self { Self::full() } }

/// A crop rectangle in source pixels, used by the pixel pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect { pub x: u32, pub y: u32, pub width: u32, pub height: u32 }

fn finite_or(value: f32, fallback: f32) -> f32 { if value.is_finite() { value } else { fallback } }
fn normalized_axis(src_len: u32, start: f32, len: f32) -> (u32, u32) {
    let end = ((start + len) * src_len as f32).round().clamp(1.0, src_len as f32) as u32;
    let start = (start * src_len as f32).round().clamp(0.0, end.saturating_sub(1) as f32) as u32;
    (start, end - start)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn approx(left: f32, right: f32) -> bool { (left - right).abs() < 1e-5 }

    #[test]
    fn normalized_region_enforces_minimum_size_and_frame_bounds() {
        let region = Region::new(-1.0, 0.99, 0.001, 0.001);
        assert!(region.width >= Region::MIN_SIZE && region.height >= Region::MIN_SIZE);
        assert!(region.x >= 0.0 && region.y >= 0.0 && region.right() <= 1.0 && region.bottom() <= 1.0);
    }
    #[test]
    fn scaling_keeps_aspect_anchor_and_stops_at_frame() {
        let mut region = Region::full();
        region.scale_at(2.0, [0.25, 0.75]);
        assert!(approx(region.width / region.height, 1.0));
        assert!(approx(region.x + region.width * 0.25, 0.25));
        assert!(approx(region.y + region.height * 0.75, 0.75));
        region.scale_at(0.0001, [0.5, 0.5]);
        assert_eq!(region, Region::full());
    }
    #[test]
    fn moving_is_clamped_to_the_frame() {
        assert_eq!(Region::new(0.2, 0.3, 0.4, 0.2).moved([10.0, -10.0]), Region::new(0.6, 0.0, 0.4, 0.2));
    }
    #[test]
    fn resizing_all_edges_and_corners_is_free_aspect_and_never_inverts() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        for handle in ResizeHandle::ALL {
            let resized = region.resized(handle, [0.95, 0.05]);
            assert!(resized.width >= Region::MIN_SIZE && resized.height >= Region::MIN_SIZE);
            assert!(resized.x >= 0.0 && resized.y >= 0.0 && resized.right() <= 1.0 && resized.bottom() <= 1.0);
        }
        let crossed = region.resized(ResizeHandle::West, [0.9, 0.4]);
        assert!(approx(crossed.right(), region.right())); assert!(approx(crossed.width, Region::MIN_SIZE));
    }
    #[test]
    fn reset_restores_the_full_frame() { let mut r = Region::new(0.2, 0.3, 0.4, 0.2); r.reset(); assert_eq!(r, Region::full()); }
    #[test]
    fn zoom_and_pan_mapping_scale_about_center_and_move_center() {
        let mut r = Region::full(); r.set_zoom(2.0); assert_eq!(r, Region::new(0.25, 0.25, 0.5, 0.5));
        r.pan_by([1.0, -1.0]); assert_eq!(r, Region::new(0.5, 0.0, 0.5, 0.5));
    }
    #[test]
    fn source_rect_is_never_empty() {
        let rect = Region::new(0.95, 0.95, 0.05, 0.05).source_rect(4, 4);
        assert!(rect.width >= 1 && rect.height >= 1 && rect.x + rect.width <= 4 && rect.y + rect.height <= 4);
    }
}
