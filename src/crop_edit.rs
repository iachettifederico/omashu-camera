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

/// Returns the resize handle grabbed at `point`, if any. `tolerance` is the grab distance per
/// axis in normalized units (pixels / preview width, pixels / preview height).
pub fn hit_handle(region: Region, point: [f32; 2], tolerance: [f32; 2]) -> Option<Handle> {
    let [x, y] = point;
    let [tx, ty] = tolerance;
    // Edges only extend as far as the region itself (plus the grab margin).
    if x < region.x - tx || x > region.right() + tx || y < region.y - ty || y > region.bottom() + ty {
        return None;
    }
    let horizontal = closer_edge(x, region.x, region.right(), tx);
    let vertical = closer_edge(y, region.y, region.bottom(), ty);
    match (horizontal, vertical) {
        (Some(Edge::Start), Some(Edge::Start)) => Some(Handle::NorthWest),
        (Some(Edge::End), Some(Edge::Start)) => Some(Handle::NorthEast),
        (Some(Edge::Start), Some(Edge::End)) => Some(Handle::SouthWest),
        (Some(Edge::End), Some(Edge::End)) => Some(Handle::SouthEast),
        (Some(Edge::Start), None) => Some(Handle::West),
        (Some(Edge::End), None) => Some(Handle::East),
        (None, Some(Edge::Start)) => Some(Handle::North),
        (None, Some(Edge::End)) => Some(Handle::South),
        (None, None) => None,
    }
}

enum Edge {
    Start,
    End,
}

/// Which edge of the `start..end` span `value` is within `tolerance` of, preferring the closer one.
fn closer_edge(value: f32, start: f32, end: f32, tolerance: f32) -> Option<Edge> {
    let to_start = (value - start).abs();
    let to_end = (value - end).abs();
    match (to_start <= tolerance, to_end <= tolerance) {
        (true, true) if to_end < to_start => Some(Edge::End),
        (true, _) => Some(Edge::Start),
        (false, true) => Some(Edge::End),
        (false, false) => None,
    }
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

/// Pans an Output-mode region so the source point grabbed at `start` remains at `current`.
/// Both points are normalized within the letterbox-free output content rectangle.
pub fn grab_pan(region: Region, start: [f32; 2], current: [f32; 2], mirrored: bool) -> Region {
    let grabbed = screen_to_source(start, region, mirrored);
    let current_source = screen_to_source(current, Region::full(), mirrored);
    Region::new(
        grabbed[0] - current_source[0] * region.width,
        grabbed[1] - current_source[1] * region.height,
        region.width,
        region.height,
    )
}

/// Returns the min/max UVs occupied by crop_fit's image content, excluding its black bars.
/// `source_size` and `output_size` are pixel dimensions, so this uses crop_fit's exact
/// integer crop geometry rather than an idealized normalized aspect ratio.
pub fn output_content_uv(region: Region, source_size: [u32; 2], output_size: [u32; 2]) -> [[f32; 2]; 2] {
    let crop = region.source_rect(source_size[0], source_size[1]);
    let [output_width, output_height] = output_size;
    if output_width == 0 || output_height == 0 || crop.width * output_height > crop.height * output_width {
        let content_height = crop.height * output_width / crop.width;
        let inset = (output_height - content_height) as f32 / output_height.max(1) as f32 / 2.0;
        [[0.0, inset], [1.0, 1.0 - inset]]
    } else {
        let content_width = crop.width * output_height / crop.height;
        let inset = (output_width - content_width) as f32 / output_width.max(1) as f32 / 2.0;
        [[inset, 0.0], [1.0 - inset, 1.0]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(left: f32, right: f32) -> bool { (left - right).abs() < 1e-5 }

    #[test]
    fn hit_testing_selects_each_of_the_eight_resize_handles() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        for (handle, point) in handles(region) { assert_eq!(hit_handle(region, point, [0.01, 0.01]), Some(handle)); }
        assert_eq!(hit_handle(region, [0.4, 0.4], [0.01, 0.01]), None);
    }

    const TOL: [f32; 2] = [0.02, 0.03];

    #[test]
    fn edges_can_be_grabbed_anywhere_along_their_length() {
        let region = Region::new(0.2, 0.3, 0.4, 0.4);
        // A quarter of the way along each edge, far from the edge's middle marker.
        assert_eq!(hit_handle(region, [0.3, 0.3], TOL), Some(Handle::North));
        assert_eq!(hit_handle(region, [0.5, 0.7], TOL), Some(Handle::South));
        assert_eq!(hit_handle(region, [0.2, 0.4], TOL), Some(Handle::West));
        assert_eq!(hit_handle(region, [0.6, 0.6], TOL), Some(Handle::East));
    }

    #[test]
    fn edges_grab_within_the_tolerance_on_either_side() {
        let region = Region::new(0.2, 0.3, 0.4, 0.4);
        assert_eq!(hit_handle(region, [0.4, 0.3 - 0.025], TOL), Some(Handle::North));
        assert_eq!(hit_handle(region, [0.4, 0.3 + 0.025], TOL), Some(Handle::North));
        assert_eq!(hit_handle(region, [0.6 + 0.015, 0.5], TOL), Some(Handle::East));
        assert_eq!(hit_handle(region, [0.6 - 0.015, 0.5], TOL), Some(Handle::East));
    }

    #[test]
    fn tolerance_is_per_axis() {
        let region = Region::new(0.2, 0.3, 0.4, 0.4);
        // 0.025 is inside the vertical tolerance (0.03) but outside the horizontal one (0.02).
        assert_eq!(hit_handle(region, [0.4, 0.3 - 0.025], TOL), Some(Handle::North));
        assert_eq!(hit_handle(region, [0.2 - 0.025, 0.5], TOL), None);
    }

    #[test]
    fn corners_win_over_edges() {
        let region = Region::new(0.2, 0.3, 0.4, 0.4);
        assert_eq!(hit_handle(region, [0.21, 0.31], TOL), Some(Handle::NorthWest));
        assert_eq!(hit_handle(region, [0.59, 0.31], TOL), Some(Handle::NorthEast));
        assert_eq!(hit_handle(region, [0.21, 0.69], TOL), Some(Handle::SouthWest));
        assert_eq!(hit_handle(region, [0.61, 0.71], TOL), Some(Handle::SouthEast));
    }

    #[test]
    fn points_away_from_the_edges_grab_nothing() {
        let region = Region::new(0.2, 0.3, 0.4, 0.4);
        assert_eq!(hit_handle(region, [0.4, 0.5], TOL), None, "inside moves the region");
        assert_eq!(hit_handle(region, [0.1, 0.5], TOL), None, "left of the region");
        assert_eq!(hit_handle(region, [0.4, 0.9], TOL), None, "below the region");
        // On the extension of the top edge, but past its end.
        assert_eq!(hit_handle(region, [0.7, 0.3], TOL), None);
    }

    #[test]
    fn a_thin_region_picks_the_closer_edge() {
        let region = Region::new(0.4, 0.3, 0.05, 0.4);
        assert_eq!(hit_handle(region, [0.41, 0.5], TOL), Some(Handle::West));
        assert_eq!(hit_handle(region, [0.44, 0.5], TOL), Some(Handle::East));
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
        assert_eq!(hit_handle(region, source, [0.01, 0.01]), Some(Handle::West));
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

    #[test]
    fn grab_pan_keeps_the_grabbed_source_point_under_the_pointer() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        let start = [0.25, 0.75];
        let current = [0.5, 0.5];
        let grabbed = screen_to_source(start, region, false);
        let moved = grab_pan(region, start, current, false);
        assert!(approx(moved.x, 0.1) && approx(moved.y, 0.35));
        assert!(moved.x < region.x, "grab-pan moves opposite to the legacy editor-style drag");
        assert!(source_to_screen(grabbed, moved, false).iter().zip(current).all(|(a, b)| approx(*a, b)));
    }

    #[test]
    fn mirrored_grab_pan_keeps_the_grabbed_source_point_under_the_pointer() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        let start = [0.25, 0.75];
        let current = [0.5, 0.5];
        let grabbed = screen_to_source(start, region, true);
        let moved = grab_pan(region, start, current, true);
        assert!(approx(moved.x, 0.3) && approx(moved.y, 0.35));
        assert!(source_to_screen(grabbed, moved, true).iter().zip(current).all(|(a, b)| approx(*a, b)));
    }

    #[test]
    fn grab_pan_clamps_at_frame_edges() {
        let region = Region::new(0.2, 0.3, 0.4, 0.2);
        assert_eq!(grab_pan(region, [0.5, 0.5], [1.0, 0.0], false), Region::new(0.0, 0.4, 0.4, 0.2));
    }

    #[test]
    fn output_content_uv_excludes_crop_fit_bars_for_a_non_widescreen_region() {
        let uv = output_content_uv(Region::new(0.0, 0.0, 0.5, 1.0), [1920, 1080], [1280, 720]);
        assert_eq!(uv, [[0.25, 0.0], [0.75, 1.0]]);
    }
}
