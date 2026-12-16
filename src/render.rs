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

#[cfg(test)]
mod tests {
    use super::*;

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
