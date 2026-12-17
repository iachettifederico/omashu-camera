//! Per-frame pixel work: crop + scale an RGB frame, and convert RGB to YUYV for output.

use crate::viewport::CropRect;

/// Crops `rect` from a packed RGB24 `src` frame and scales it to `dst_width` x `dst_height`
/// with bilinear filtering. Returns packed RGB24.
pub fn crop_scale_rgb(
    src: &[u8],
    src_width: u32,
    src_height: u32,
    rect: CropRect,
    dst_width: u32,
    dst_height: u32,
) -> Vec<u8> {
    debug_assert_eq!(src.len(), (src_width * src_height * 3) as usize);
    debug_assert!(rect.x + rect.width <= src_width && rect.y + rect.height <= src_height);
    let _ = src_height;
    let stride = src_width as usize * 3;
    let xs = axis_samples(rect.x, rect.width, dst_width);
    let ys = axis_samples(rect.y, rect.height, dst_height);

    let mut out = Vec::with_capacity((dst_width * dst_height * 3) as usize);
    for &(y0, y1, fy) in &ys {
        let row0 = &src[y0 * stride..y0 * stride + stride];
        let row1 = &src[y1 * stride..y1 * stride + stride];
        for &(x0, x1, fx) in &xs {
            for c in 0..3 {
                let top = row0[x0 * 3 + c] as u32 * (256 - fx) + row0[x1 * 3 + c] as u32 * fx;
                let bottom = row1[x0 * 3 + c] as u32 * (256 - fx) + row1[x1 * 3 + c] as u32 * fx;
                out.push(((top * (256 - fy) + bottom * fy + 32768) >> 16) as u8);
            }
        }
    }
    out
}

/// Crops `rect`, preserving its aspect ratio, and centers it in a black RGB24 output.
/// The crop is scaled as large as it can be without filling the unused output area.
pub fn crop_fit_rgb(
    src: &[u8],
    src_width: u32,
    src_height: u32,
    rect: CropRect,
    dst_width: u32,
    dst_height: u32,
) -> Vec<u8> {
    debug_assert!(dst_width > 0 && dst_height > 0);
    let (scaled_width, scaled_height) = if rect.width * dst_height > rect.height * dst_width {
        let height = (rect.height * dst_width / rect.width).max(1);
        (dst_width, height)
    } else {
        let width = (rect.width * dst_height / rect.height).max(1);
        (width, dst_height)
    };
    let scaled = crop_scale_rgb(src, src_width, src_height, rect, scaled_width, scaled_height);
    let mut out = vec![0; (dst_width * dst_height * 3) as usize];
    let offset_x = (dst_width - scaled_width) / 2;
    let offset_y = (dst_height - scaled_height) / 2;
    for y in 0..scaled_height as usize {
        let dst_start = ((offset_y as usize + y) * dst_width as usize + offset_x as usize) * 3;
        let src_start = y * scaled_width as usize * 3;
        let len = scaled_width as usize * 3;
        out[dst_start..dst_start + len].copy_from_slice(&scaled[src_start..src_start + len]);
    }
    out
}

/// For each destination index on one axis: the two neighbouring source indices and the
/// weight of the second one in 1/256 steps. Samples pixel centers, clamped to the crop.
fn axis_samples(start: u32, len: u32, dst_len: u32) -> Vec<(usize, usize, u32)> {
    let scale = len as f32 / dst_len as f32;
    let last = (len - 1) as f32;
    (0..dst_len)
        .map(|d| {
            let s = ((d as f32 + 0.5) * scale - 0.5).clamp(0.0, last);
            let i0 = s.floor();
            let i1 = (i0 + 1.0).min(last);
            let weight = ((s - i0) * 256.0).round() as u32;
            (start as usize + i0 as usize, start as usize + i1 as usize, weight)
        })
        .collect()
}

/// Converts packed RGB24 to packed YUYV 4:2:2 (BT.601, limited range).
/// `width` must be even.
pub fn rgb_to_yuyv(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
    debug_assert!(width.is_multiple_of(2), "YUYV needs an even width");
    debug_assert_eq!(rgb.len(), (width * height * 3) as usize);
    let mut out = Vec::with_capacity((width * height * 2) as usize);
    for pair in rgb.as_chunks::<6>().0 {
        let (r0, g0, b0) = (pair[0] as i32, pair[1] as i32, pair[2] as i32);
        let (r1, g1, b1) = (pair[3] as i32, pair[4] as i32, pair[5] as i32);
        // Chroma is shared by the two pixels, so it uses their average color.
        let (r, g, b) = ((r0 + r1) / 2, (g0 + g1) / 2, (b0 + b1) / 2);
        out.push(luma(r0, g0, b0));
        out.push(chroma(-9714 * r - 19070 * g + 28784 * b));
        out.push(luma(r1, g1, b1));
        out.push(chroma(28784 * r - 24103 * g - 4681 * b));
    }
    out
}

// BT.601 limited-range coefficients in 1/65536 steps.
fn luma(r: i32, g: i32, b: i32) -> u8 {
    (16 + ((16829 * r + 33039 * g + 6416 * b + 32768) >> 16)).clamp(0, 255) as u8
}

fn chroma(weighted: i32) -> u8 {
    (128 + ((weighted + 32768) >> 16)).clamp(0, 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, color: [u8; 3]) -> Vec<u8> {
        color.iter().copied().cycle().take((w * h * 3) as usize).collect()
    }

    #[test]
    fn full_frame_at_same_size_is_unchanged() {
        let src: Vec<u8> = (0..4 * 3 * 3).map(|i| (i * 7 % 256) as u8).collect();
        let rect = CropRect { x: 0, y: 0, width: 4, height: 3 };
        assert_eq!(crop_scale_rgb(&src, 4, 3, rect, 4, 3), src);
    }

    #[test]
    fn crop_at_same_size_copies_the_region() {
        // 4x2 frame; pixel value = x + 10*y in every channel.
        let mut src = Vec::new();
        for y in 0..2u8 {
            for x in 0..4u8 {
                src.extend([x + 10 * y; 3]);
            }
        }
        let rect = CropRect { x: 1, y: 0, width: 2, height: 2 };
        let out = crop_scale_rgb(&src, 4, 2, rect, 2, 2);
        let expected: Vec<u8> = [1u8, 2, 11, 12].iter().flat_map(|&v| [v; 3]).collect();
        assert_eq!(out, expected);
    }

    #[test]
    fn upscaling_a_solid_region_stays_solid() {
        let src = solid(8, 8, [200, 100, 50]);
        let rect = CropRect { x: 2, y: 2, width: 2, height: 2 };
        let out = crop_scale_rgb(&src, 8, 8, rect, 16, 9);
        assert_eq!(out.len(), 16 * 9 * 3);
        assert_eq!(out, solid(16, 9, [200, 100, 50]));
    }

    #[test]
    fn upscaling_interpolates_between_pixels() {
        // 2x1 frame: black then white. Scaling to 4x1 must produce a monotonic ramp
        // that keeps the end colors.
        let src = vec![0, 0, 0, 255, 255, 255];
        let rect = CropRect { x: 0, y: 0, width: 2, height: 1 };
        let out = crop_scale_rgb(&src, 2, 1, rect, 4, 1);
        let reds: Vec<u8> = out.chunks(3).map(|p| p[0]).collect();
        assert_eq!(reds[0], 0);
        assert_eq!(reds[3], 255);
        assert!(reds[0] < reds[1] && reds[1] < reds[2] && reds[2] < reds[3]);
    }

    #[test]
    fn crop_is_fitted_and_centered_with_true_black_bars() {
        let src = solid(4, 2, [25, 50, 75]);
        let rect = CropRect { x: 1, y: 0, width: 2, height: 2 };
        let out = crop_fit_rgb(&src, 4, 2, rect, 8, 4);

        for y in 0..4 {
            for x in 0..8 {
                let pixel = &out[(y * 8 + x) * 3..(y * 8 + x + 1) * 3];
                if (2..6).contains(&x) {
                    assert_eq!(pixel, [25, 50, 75]);
                } else {
                    assert_eq!(pixel, [0, 0, 0]);
                }
            }
        }
        assert_eq!(rgb_to_yuyv(&out, 8, 4)[0..4], [16, 128, 16, 128]);
    }

    #[test]
    fn full_frame_crop_fit_matches_existing_v1_scaling() {
        let src: Vec<u8> = (0..4 * 3 * 3).map(|i| (i * 7 % 256) as u8).collect();
        let rect = CropRect { x: 0, y: 0, width: 4, height: 3 };
        assert_eq!(
            crop_fit_rgb(&src, 4, 3, rect, 8, 6),
            crop_scale_rgb(&src, 4, 3, rect, 8, 6),
        );
    }

    #[test]
    fn yuyv_has_two_bytes_per_pixel() {
        assert_eq!(rgb_to_yuyv(&solid(6, 4, [0, 0, 0]), 6, 4).len(), 6 * 4 * 2);
    }

    #[test]
    fn yuyv_of_white_black_and_red() {
        assert_eq!(rgb_to_yuyv(&solid(2, 1, [255, 255, 255]), 2, 1), vec![235, 128, 235, 128]);
        assert_eq!(rgb_to_yuyv(&solid(2, 1, [0, 0, 0]), 2, 1), vec![16, 128, 16, 128]);
        assert_eq!(rgb_to_yuyv(&solid(2, 1, [255, 0, 0]), 2, 1), vec![81, 90, 81, 240]);
    }
}
