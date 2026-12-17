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

/// Maps a normalized display point to normalized source coordinates in `visible`.
/// When mirrored, display x increases in the opposite direction from source x.
pub fn screen_to_source(screen: [f32; 2], visible: Region, mirrored: bool) -> [f32; 2] {
    let x = if mirrored { 1.0 - screen[0] } else { screen[0] };
    [visible.x + x * visible.width, visible.y + screen[1] * visible.height]
}

/// Maps normalized source coordinates in `visible` to normalized display coordinates.
pub fn source_to_screen(source: [f32; 2], visible: Region, mirrored: bool) -> [f32; 2] {
    let x = (source[0] - visible.x) / visible.width;
    [if mirrored { 1.0 - x } else { x }, (source[1] - visible.y) / visible.height]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(left: f32, right: f32) -> bool { (left - right).abs() < 1e-5 }

    #[test]
    fn hit_testing_selects_each_of_the_eight_resize_handles() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        for (handle, point) in handles(region) { assert_eq!(hit_handle(region, point, 0.01), Some(handle)); }
        assert_eq!(hit_handle(region, [0.5, 0.5], 0.01), None);
    }

    #[test]
    fn mirrored_coordinate_mapping_round_trips_and_flips_only_x() {
        let visible = Region::new(0.2, 0.3, 0.4, 0.5);
        let screen = [0.25, 0.75];
        let source = screen_to_source(screen, visible, true);
        assert!(approx(source[0], 0.5));
        assert!(approx(source[1], 0.675));
        let round_trip = source_to_screen(source, visible, true);
        assert!(approx(round_trip[0], screen[0]) && approx(round_trip[1], screen[1]));
        assert_eq!(screen_to_source(screen, visible, false)[1], source[1]);
    }

    #[test]
    fn mirrored_handle_hit_test_selects_the_visually_correct_source_handle() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        let visually_right_west_handle = source_to_screen([region.x, region.y + region.height / 2.0], Region::full(), true);
        let source = screen_to_source(visually_right_west_handle, Region::full(), true);
        assert_eq!(hit_handle(region, source, 0.01), Some(Handle::West));
    }

    #[test]
    fn mirrored_drag_delta_moves_the_region_in_the_opposite_source_direction() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        let start = [0.4, 0.5];
        let end = [0.6, 0.5];
        let normal_delta = screen_to_source(end, Region::full(), false)[0] - screen_to_source(start, Region::full(), false)[0];
        let mirrored_delta = screen_to_source(end, Region::full(), true)[0] - screen_to_source(start, Region::full(), true)[0];
        assert!(approx(normal_delta, 0.2) && approx(mirrored_delta, -0.2));
        assert!(approx(region.moved([mirrored_delta, 0.0]).x, 0.0));
    }
}
