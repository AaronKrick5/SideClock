//! The program icon, calculated as pixels. No image file and no Windows calls.
//!
//! The icon is a blue disc with a white ring and two white clock hands.
//! It is visible on a light taskbar and on a dark taskbar.

const SAMPLES: i32 = 4;

/// Shortest distance from point (px, py) to the line segment (ax, ay)-(bx, by).
fn distance_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared == 0.0 {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / length_squared).clamp(0.0, 1.0)
    };
    let (cx, cy) = (ax + t * dx, ay + t * dy);
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/// Color of one point of the icon. Coordinates are 0.0 to 1.0.
/// Returns (red, green, blue, alpha), each 0.0 to 1.0.
fn sample(x: f32, y: f32) -> (f32, f32, f32, f32) {
    let (cx, cy) = (0.5, 0.5);
    let radius = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
    if radius > 0.48 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let white = (1.0, 1.0, 1.0, 1.0);
    // Ring.
    if radius > 0.39 {
        return white;
    }
    // Minute hand: from the center up. Hour hand: from the center to the right.
    let hand = 0.055;
    if distance_to_segment(x, y, cx, cy, cx, 0.20) < hand
        || distance_to_segment(x, y, cx, cy, 0.70, cy) < hand
    {
        return white;
    }
    (0.10, 0.37, 0.71, 1.0)
}

/// Icon pixels for a square of `size` pixels: premultiplied BGRA, first row at the top.
pub fn clock_icon(size: usize) -> Vec<u32> {
    let mut pixels = Vec::with_capacity(size * size);
    let scale = 1.0 / (size as f32 * SAMPLES as f32);
    for row in 0..size {
        for column in 0..size {
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = ((column as i32 * SAMPLES + sx) as f32 + 0.5) * scale;
                    let y = ((row as i32 * SAMPLES + sy) as f32 + 0.5) * scale;
                    let (sr, sg, sb, sa) = sample(x, y);
                    // Premultiplied sum.
                    r += sr * sa;
                    g += sg * sa;
                    b += sb * sa;
                    a += sa;
                }
            }
            let n = (SAMPLES * SAMPLES) as f32;
            let to_byte = |v: f32| ((v / n) * 255.0 + 0.5) as u32;
            pixels.push((to_byte(a) << 24) | (to_byte(r) << 16) | (to_byte(g) << 8) | to_byte(b));
        }
    }
    pixels
}

/// Icon pixels for the settings window: bytes red, green, blue, alpha, not
/// premultiplied, first row at the top.
pub fn clock_icon_rgba(size: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(size * size * 4);
    for p in clock_icon(size) {
        let a = p >> 24;
        let straight = |c: u32| {
            (c * 255 + a / 2)
                .checked_div(a)
                .map_or(0, |v| v.min(255) as u8)
        };
        bytes.push(straight((p >> 16) & 0xFF));
        bytes.push(straight((p >> 8) & 0xFF));
        bytes.push(straight(p & 0xFF));
        bytes.push(a as u8);
    }
    bytes
}

/// Sizes in the icon file of the program (Explorer, Task Manager, Start).
pub const FILE_SIZES: [usize; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

/// The icon as an `.ico` file with all `FILE_SIZES`, for the program file
/// resource. Used by `build.rs` (the build step); not by the program.
/// Each image is a 32-bit bitmap with straight alpha, rows from the bottom.
#[allow(dead_code)]
pub fn ico_file() -> Vec<u8> {
    let images: Vec<Vec<u8>> = FILE_SIZES.iter().map(|&s| ico_image(s)).collect();
    let mut out = Vec::new();
    // Header: reserved, type 1 (icon), number of images.
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (&size, image) in FILE_SIZES.iter().zip(&images) {
        // Width and height: 0 means 256.
        let side = if size >= 256 { 0 } else { size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // color planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += image.len();
    }
    for image in images {
        out.extend_from_slice(&image);
    }
    out
}

/// One image of the icon file: bitmap header, pixels, and the 1-bit mask.
fn ico_image(size: usize) -> Vec<u8> {
    let rgba = clock_icon_rgba(size);
    let mask_row = size.div_ceil(32) * 4;
    let mut out = Vec::new();
    // BITMAPINFOHEADER. The height counts the pixels and the mask.
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // no compression
    out.extend_from_slice(&((size * size * 4 + mask_row * size) as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]); // resolution and colors: not used
    for row in (0..size).rev() {
        for column in 0..size {
            let i = (row * size + column) * 4;
            // Blue, green, red, alpha.
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    // The alpha channel decides; the mask is all zero.
    out.resize(out.len() + mask_row * size, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ico_file_has_all_sizes_and_correct_offsets() {
        let file = ico_file();
        let u16_at = |i: usize| u16::from_le_bytes([file[i], file[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes(file[i..i + 4].try_into().unwrap());
        assert_eq!(
            (u16_at(0), u16_at(2), u16_at(4) as usize),
            (0, 1, FILE_SIZES.len())
        );
        let mut expected_offset = 6 + 16 * FILE_SIZES.len();
        for (n, &size) in FILE_SIZES.iter().enumerate() {
            let entry = 6 + 16 * n;
            let side = if size == 256 { 0 } else { size as u8 };
            assert_eq!(file[entry], side);
            let length = u32_at(entry + 8) as usize;
            assert_eq!(u32_at(entry + 12) as usize, expected_offset);
            // Pixels plus mask rows of 4-byte steps.
            assert_eq!(length, 40 + size * size * 4 + size.div_ceil(32) * 4 * size);
            // Bitmap header: width, double height, 32 bits.
            let image = expected_offset;
            assert_eq!(u32_at(image), 40);
            assert_eq!(u32_at(image + 4) as usize, size);
            assert_eq!(u32_at(image + 8) as usize, size * 2);
            expected_offset += length;
        }
        assert_eq!(file.len(), expected_offset);
    }

    #[test]
    fn ico_center_pixel_is_opaque_and_corner_transparent() {
        let image = ico_image(32);
        // Bottom row first: the first pixel is the bottom-left corner.
        assert_eq!(image[40 + 3], 0);
        let center = 40 + (16 * 32 + 16) * 4;
        assert_eq!(image[center + 3], 255);
    }

    #[test]
    fn icon_has_the_correct_size() {
        assert_eq!(clock_icon(16).len(), 256);
        assert_eq!(clock_icon(32).len(), 1024);
    }

    #[test]
    fn corners_are_transparent_and_center_is_opaque() {
        let size = 32;
        let px = clock_icon(size);
        assert_eq!(px[0] >> 24, 0);
        assert_eq!(px[size * size - 1] >> 24, 0);
        let center = px[(size / 2) * size + size / 2];
        assert_eq!(center >> 24, 255);
    }

    #[test]
    fn pixels_are_premultiplied() {
        for p in clock_icon(24) {
            let a = p >> 24;
            assert!((p & 0xFF) <= a && ((p >> 8) & 0xFF) <= a && ((p >> 16) & 0xFF) <= a);
        }
    }

    #[test]
    fn rgba_icon_has_straight_colors() {
        let size = 32;
        let bytes = clock_icon_rgba(size);
        assert_eq!(bytes.len(), size * size * 4);
        // Center: white hand, fully opaque.
        let c = ((size / 2) * size + size / 2) * 4;
        assert_eq!(&bytes[c..c + 4], &[255, 255, 255, 255]);
        // Corner: transparent.
        assert_eq!(&bytes[0..4], &[0, 0, 0, 0]);
    }
}
