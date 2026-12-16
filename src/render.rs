//! Pixel calculation for the transparent clock window.
//! No Windows calls. All functions have tests.

/// Convert a text image into the pixel format of a transparent window.
/// White text only (builds M1 to M4a). Kept to test `compose_text` against it.
///
/// Input: 32-bit pixels where white text was drawn on a black background.
/// The brightness of each pixel is the text coverage (0 = no text, 255 = text).
///
/// Output: white text on a black background with opacity `background_alpha`,
/// as premultiplied BGRA pixels.
#[cfg(test)]
pub fn compose_white_text(pixels: &mut [u32], background_alpha: u8) {
    let bg = u32::from(background_alpha);
    for p in pixels.iter_mut() {
        let b = *p & 0xFF;
        let g = (*p >> 8) & 0xFF;
        let r = (*p >> 16) & 0xFF;
        let coverage = r.max(g).max(b);
        // alpha = coverage + (1 - coverage) * background alpha
        let alpha = coverage + ((255 - coverage) * bg + 127) / 255;
        // White text, black background: each premultiplied color value is the coverage.
        *p = (alpha << 24) | (coverage << 16) | (coverage << 8) | coverage;
    }
}

/// Convert a text image into the pixel format of a transparent window, with
/// the selected colors.
///
/// Input: 32-bit pixels where white text was drawn on a black background
/// (the brightness is the text coverage). Output: premultiplied BGRA pixels,
/// text color `text`, background color `background` with opacity
/// `background_alpha` (0 to 255). Colors are (red, green, blue).
pub fn compose_text(
    pixels: &mut [u32],
    text: (u8, u8, u8),
    background: (u8, u8, u8),
    background_alpha: u8,
) {
    let bg_a = u32::from(background_alpha);
    // Premultiplied background color values.
    let pre = |c: u8| (u32::from(c) * bg_a + 127) / 255;
    let (bg_r, bg_g, bg_b) = (pre(background.0), pre(background.1), pre(background.2));
    for p in pixels.iter_mut() {
        let b = *p & 0xFF;
        let g = (*p >> 8) & 0xFF;
        let r = (*p >> 16) & 0xFF;
        let coverage = r.max(g).max(b);
        let rest = 255 - coverage;
        // Text over background ("over" operation, premultiplied).
        let mix = |t: u8, bg: u32| (u32::from(t) * coverage + bg * rest + 127) / 255;
        let alpha = coverage + (rest * bg_a + 127) / 255;
        let (cr, cg, cb) = (mix(text.0, bg_r), mix(text.1, bg_g), mix(text.2, bg_b));
        *p = (alpha << 24) | (cr.min(alpha) << 16) | (cg.min(alpha) << 8) | cb.min(alpha);
    }
}

/// Like `compose_text`, but the background is an outline around the text
/// (user decision 2026-12-16), `width` pixels wide, with soft edges.
/// `columns` is the width of the image in pixels.
pub fn compose_outline(
    pixels: &mut [u32],
    columns: usize,
    text: (u8, u8, u8),
    background: (u8, u8, u8),
    background_alpha: u8,
    width: u32,
) {
    if columns == 0 || pixels.is_empty() {
        return;
    }
    let rows = pixels.len() / columns;
    let coverage: Vec<u32> = pixels.iter().map(|&p| pixel_coverage(p)).collect();
    // Distance of each pixel to the nearest text pixel.
    let inside: Vec<bool> = coverage.iter().map(|&c| c >= 128).collect();
    let distance = distance_to_text(&inside, columns, rows);
    let radius = width as f32;
    let bg_a = f32::from(background_alpha);
    for (i, p) in pixels.iter_mut().enumerate() {
        // Distances are between pixel centers; the edge of a text pixel is
        // half a pixel from its center. 1 inside the outline, 0 outside, a
        // soft step of one pixel between.
        let outline = (radius + 1.0 - distance[i]).clamp(0.0, 1.0);
        let alpha = (outline * bg_a).round() as u32;
        *p = over(coverage[i], text, background, alpha);
    }
}

/// Text coverage of a pixel where white text was drawn on black (0 to 255).
fn pixel_coverage(p: u32) -> u32 {
    let b = p & 0xFF;
    let g = (p >> 8) & 0xFF;
    let r = (p >> 16) & 0xFF;
    r.max(g).max(b)
}

/// Text (coverage 0 to 255) over a background of opacity `bg_a` (0 to 255).
/// Returns a premultiplied BGRA pixel.
fn over(coverage: u32, text: (u8, u8, u8), background: (u8, u8, u8), bg_a: u32) -> u32 {
    let rest = 255 - coverage;
    let pre = |c: u8| (u32::from(c) * bg_a + 127) / 255;
    let mix = |t: u8, bg: u32| (u32::from(t) * coverage + bg * rest + 127) / 255;
    let alpha = coverage + (rest * bg_a + 127) / 255;
    let (cr, cg, cb) = (
        mix(text.0, pre(background.0)),
        mix(text.1, pre(background.1)),
        mix(text.2, pre(background.2)),
    );
    (alpha << 24) | (cr.min(alpha) << 16) | (cg.min(alpha) << 8) | cb.min(alpha)
}

/// Euclidean distance (pixels) from each pixel to the nearest `true` pixel.
/// Exact, linear time (Felzenszwalb and Huttenlocher). With no `true`
/// pixel, all distances are large.
fn distance_to_text(inside: &[bool], columns: usize, rows: usize) -> Vec<f32> {
    const FAR: f32 = 1.0e10;
    let mut squared: Vec<f32> = inside.iter().map(|&t| if t { 0.0 } else { FAR }).collect();
    let mut line = Vec::new();
    // Columns first, then rows.
    for x in 0..columns {
        line.clear();
        line.extend((0..rows).map(|y| squared[y * columns + x]));
        let done = distance_1d(&line);
        for (y, d) in done.into_iter().enumerate() {
            squared[y * columns + x] = d;
        }
    }
    for y in 0..rows {
        let row = &mut squared[y * columns..(y + 1) * columns];
        let done = distance_1d(row);
        row.copy_from_slice(&done);
    }
    squared.into_iter().map(f32::sqrt).collect()
}

/// One-dimensional squared distance transform of `f` (lower envelope of
/// parabolas).
fn distance_1d(f: &[f32]) -> Vec<f32> {
    let n = f.len();
    let mut result = vec![0.0; n];
    if n == 0 {
        return result;
    }
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f32; n + 1];
    let mut k = 0usize;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    let intersection = |q: usize, p: usize| {
        let (qf, pf) = (q as f32, p as f32);
        ((f[q] + qf * qf) - (f[p] + pf * pf)) / (2.0 * qf - 2.0 * pf)
    };
    for q in 1..n {
        let mut s = intersection(q, v[k]);
        while s <= z[k] {
            k -= 1;
            s = intersection(q, v[k]);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    for (q, out) in result.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let d = q as f32 - v[k] as f32;
        *out = d * d + f[v[k]];
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Image with one white text pixel in the middle.
    fn dot(columns: usize, rows: usize) -> Vec<u32> {
        let mut pixels = vec![0u32; columns * rows];
        pixels[(rows / 2) * columns + columns / 2] = 0x00FF_FFFF;
        pixels
    }

    #[test]
    fn distance_transform_is_exact() {
        let (columns, rows) = (9, 7);
        let mut inside = vec![false; columns * rows];
        inside[3 * columns + 4] = true;
        let d = distance_to_text(&inside, columns, rows);
        assert_eq!(d[3 * columns + 4], 0.0);
        assert!((d[3 * columns + 7] - 3.0).abs() < 1e-4);
        assert!((d[columns + 2] - 8.0f32.sqrt()).abs() < 1e-4);
        assert!((d[0] - 25.0f32.sqrt()).abs() < 1e-4);
    }

    #[test]
    fn outline_is_round_and_width_wide() {
        let (columns, rows) = (21, 21);
        let mut pixels = dot(columns, rows);
        compose_outline(&mut pixels, columns, (255, 255, 255), (0, 0, 0), 255, 3);
        let alpha = |x: usize, y: usize| pixels[y * columns + x] >> 24;
        // Text pixel: opaque white.
        assert_eq!(pixels[10 * columns + 10], 0xFFFF_FFFF);
        // Inside the outline (distance 3): opaque black.
        assert_eq!(alpha(13, 10), 255);
        assert_eq!(pixels[10 * columns + 13] & 0x00FF_FFFF, 0);
        // Soft edge (distance 3 to 4) and nothing beyond.
        assert_eq!(alpha(14, 10), 0);
        assert_eq!(alpha(15, 10), 0);
        // Round, not square: the corner at (3, 3) is 4.24 away.
        assert_eq!(alpha(13, 13), 0);
        assert_eq!(alpha(12, 12), 255);
        // Far away: fully transparent.
        assert_eq!(pixels[0], 0);
    }

    #[test]
    fn outline_uses_background_opacity() {
        let (columns, rows) = (11, 11);
        let mut pixels = dot(columns, rows);
        compose_outline(&mut pixels, columns, (255, 255, 255), (255, 0, 0), 128, 3);
        let p = pixels[5 * columns + 7];
        assert_eq!(p >> 24, 128);
        // Premultiplied red at half opacity.
        assert_eq!((p >> 16) & 0xFF, 128);
    }

    #[test]
    fn outline_on_empty_image_is_transparent() {
        let mut pixels = vec![0u32; 30];
        compose_outline(&mut pixels, 6, (255, 255, 255), (0, 0, 0), 255, 3);
        assert!(pixels.iter().all(|&p| p == 0));
        compose_outline(&mut [], 0, (255, 255, 255), (0, 0, 0), 255, 3);
    }

    #[test]
    fn background_pixel_gets_background_alpha() {
        let mut px = [0x0000_0000u32];
        compose_white_text(&mut px, 160);
        assert_eq!(px[0], 160 << 24);
    }

    #[test]
    fn full_text_pixel_is_opaque_white() {
        let mut px = [0x00FF_FFFFu32];
        compose_white_text(&mut px, 160);
        assert_eq!(px[0], 0xFFFF_FFFF);
    }

    #[test]
    fn edge_pixel_is_between_and_premultiplied() {
        let mut px = [0x0080_8080u32];
        compose_white_text(&mut px, 0);
        // With a fully transparent background, alpha equals coverage.
        assert_eq!(px[0], 0x8080_8080);
    }

    #[test]
    fn color_never_exceeds_alpha() {
        for c in 0..=255u32 {
            let mut px = [(c << 16) | (c << 8) | c];
            compose_white_text(&mut px, 100);
            let a = px[0] >> 24;
            assert!((px[0] & 0xFF) <= a);
        }
    }

    #[test]
    fn colored_text_matches_white_text_for_default_colors() {
        for c in [0u32, 1, 60, 128, 200, 254, 255] {
            let input = (c << 16) | (c << 8) | c;
            let mut a = [input];
            let mut b = [input];
            compose_white_text(&mut a, 170);
            compose_text(&mut b, (255, 255, 255), (0, 0, 0), 170);
            assert_eq!(a, b, "coverage {c}");
        }
    }

    #[test]
    fn colored_text_and_background() {
        // Background only: premultiplied background color.
        let mut px = [0u32];
        compose_text(&mut px, (255, 0, 0), (0, 0, 255), 128);
        assert_eq!(px[0], (128 << 24) | 128);
        // Full text: opaque text color.
        let mut px = [0x00FF_FFFF];
        compose_text(&mut px, (255, 0, 0), (0, 0, 255), 128);
        assert_eq!(px[0], 0xFFFF_0000);
        // Any input: color never exceeds alpha.
        for c in 0..=255u32 {
            for a in [0u8, 100, 255] {
                let mut px = [(c << 16) | (c << 8) | c];
                compose_text(&mut px, (200, 255, 30), (255, 255, 255), a);
                let alpha = px[0] >> 24;
                assert!(
                    (px[0] & 0xFF) <= alpha
                        && ((px[0] >> 8) & 0xFF) <= alpha
                        && ((px[0] >> 16) & 0xFF) <= alpha
                );
            }
        }
    }
}
