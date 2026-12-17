//! Pure normalized-coordinate hit testing for editing the output region.

use crate::viewport::Region;

pub use crate::viewport::ResizeHandle as Handle;

/// The normalized positions of all eight resize handles.
pub fn handles(region: Region) -> [(Handle, [f32; 2]); 8] {
    let middle_x = region.x + region.width / 2.0;
    let middle_y = region.y + region.height / 2.0;
    [
        (Handle::NorthWest, [region.x, region.y]), (Handle::North, [middle_x, region.y]),
        (Handle::NorthEast, [region.right(), region.y]), (Handle::East, [region.right(), middle_y]),
        (Handle::SouthEast, [region.right(), region.bottom()]), (Handle::South, [middle_x, region.bottom()]),
        (Handle::SouthWest, [region.x, region.bottom()]), (Handle::West, [region.x, middle_y]),
    ]
}

/// Returns the handle within `radius` of `point`, if any.
pub fn hit_handle(region: Region, point: [f32; 2], radius: f32) -> Option<Handle> {
    handles(region).into_iter().find(|(_, handle)| (point[0] - handle[0]).abs().max((point[1] - handle[1]).abs()) <= radius).map(|(handle, _)| handle)
}

/// Whether the source point falls inside the region.
pub fn contains(region: Region, point: [f32; 2]) -> bool {
    point[0] >= region.x && point[0] <= region.right() && point[1] >= region.y && point[1] <= region.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_testing_selects_each_of_the_eight_resize_handles() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        for (handle, point) in handles(region) { assert_eq!(hit_handle(region, point, 0.01), Some(handle)); }
        assert_eq!(hit_handle(region, [0.5, 0.5], 0.01), None);
    }
}
