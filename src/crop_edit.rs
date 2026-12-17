//! Pure normalized-coordinate geometry for editing crop rectangles on the preview.

use crate::viewport::{Crop, MIN_CROP_SIZE};

/// One of the eight resize handles around a crop rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    NorthWest,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
}

/// The normalized positions of all eight resize handles.
pub fn handles(crop: Crop) -> [(Handle, [f32; 2]); 8] {
    let middle_x = crop.x + crop.width / 2.0;
    let middle_y = crop.y + crop.height / 2.0;
    [
        (Handle::NorthWest, [crop.x, crop.y]),
        (Handle::North, [middle_x, crop.y]),
        (Handle::NorthEast, [crop.right(), crop.y]),
        (Handle::East, [crop.right(), middle_y]),
        (Handle::SouthEast, [crop.right(), crop.bottom()]),
        (Handle::South, [middle_x, crop.bottom()]),
        (Handle::SouthWest, [crop.x, crop.bottom()]),
        (Handle::West, [crop.x, middle_y]),
    ]
}

/// Returns the handle within `radius` of `point`, if any.
pub fn hit_handle(crop: Crop, point: [f32; 2], radius: f32) -> Option<Handle> {
    handles(crop)
        .into_iter()
        .find(|(_, handle)| (point[0] - handle[0]).abs().max((point[1] - handle[1]).abs()) <= radius)
        .map(|(handle, _)| handle)
}

/// Moves a crop by a normalized delta without allowing it to leave the source frame.
pub fn move_crop(crop: Crop, delta: [f32; 2]) -> Crop {
    Crop::new(crop.x + delta[0], crop.y + delta[1], crop.width, crop.height)
}

/// Resizes one or two crop edges. The opposite edge stays fixed and the crop remains valid.
pub fn resize_crop(crop: Crop, handle: Handle, point: [f32; 2]) -> Crop {
    let (mut left, mut top, mut right, mut bottom) = (crop.x, crop.y, crop.right(), crop.bottom());
    match handle {
        Handle::NorthWest | Handle::West | Handle::SouthWest => left = point[0].clamp(0.0, right - MIN_CROP_SIZE),
        Handle::NorthEast | Handle::East | Handle::SouthEast => right = point[0].clamp(left + MIN_CROP_SIZE, 1.0),
        _ => {}
    }
    match handle {
        Handle::NorthWest | Handle::North | Handle::NorthEast => top = point[1].clamp(0.0, bottom - MIN_CROP_SIZE),
        Handle::SouthWest | Handle::South | Handle::SouthEast => bottom = point[1].clamp(top + MIN_CROP_SIZE, 1.0),
        _ => {}
    }
    Crop::new(left, top, right - left, bottom - top)
}

/// Creates a crop from a drag between two normalized source points.
pub fn draw_crop(start: [f32; 2], end: [f32; 2]) -> Crop {
    let left = start[0].min(end[0]);
    let top = start[1].min(end[1]);
    Crop::new(left, top, (start[0] - end[0]).abs(), (start[1] - end[1]).abs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewport::{Crop, MIN_CROP_SIZE};

    #[test]
    fn hit_testing_selects_each_of_the_eight_resize_handles() {
        let crop = Crop::new(0.2, 0.3, 0.4, 0.2);
        for (handle, point) in handles(crop) {
            assert_eq!(hit_handle(crop, point, 0.01), Some(handle));
        }
        assert_eq!(hit_handle(crop, [0.5, 0.5], 0.01), None);
    }

    #[test]
    fn moving_a_crop_preserves_its_size_and_stays_in_the_frame() {
        let crop = Crop::new(0.2, 0.3, 0.4, 0.2);
        let moved = move_crop(crop, [0.1, -0.2]);
        assert!((moved.x - 0.3).abs() < 1e-6 && (moved.y - 0.1).abs() < 1e-6);
        assert_eq!((moved.width, moved.height), (crop.width, crop.height));
        assert_eq!(move_crop(crop, [1.0, 1.0]), Crop::new(0.6, 0.8, 0.4, 0.2));
    }

    #[test]
    fn resizing_keeps_the_opposite_edge_fixed_and_enforces_minimum_size() {
        let crop = Crop::new(0.2, 0.3, 0.4, 0.2);
        assert_eq!(resize_crop(crop, Handle::NorthWest, [0.1, 0.2]), Crop::new(0.1, 0.2, 0.5, 0.3));
        let minimum = resize_crop(crop, Handle::East, [0.21, 0.4]);
        assert_eq!(minimum.width, MIN_CROP_SIZE);
        assert_eq!(minimum.x, crop.x);
    }

    #[test]
    fn drawing_a_crop_normalizes_drag_direction_and_has_a_minimum_size() {
        assert_eq!(draw_crop([0.7, 0.8], [0.2, 0.3]), Crop::new(0.2, 0.3, 0.5, 0.5));
        let minimum = draw_crop([0.5, 0.5], [0.5, 0.5]);
        assert_eq!(minimum.width, MIN_CROP_SIZE);
        assert_eq!(minimum.height, MIN_CROP_SIZE);
    }
}
