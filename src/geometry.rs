//! Rectangles and the position calculation of the clock window.
//! No Windows calls. All functions have tests.

/// A rectangle in virtual screen coordinates. Coordinates can be negative
/// for monitors to the left of or above the main monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// Convert a size in device-independent units (96 per inch) to pixels.
pub fn scale(value: i32, dpi: u32) -> i32 {
    let dpi = i64::from(dpi.max(1));
    ((i64::from(value) * dpi + 48) / 96) as i32
}

/// Convert a font size in points (72 per inch) to pixels.
pub fn points_to_pixels(points: i32, dpi: u32) -> i32 {
    let dpi = i64::from(dpi.max(1));
    ((i64::from(points) * dpi + 36) / 72) as i32
}

/// Top-left position of a window of the given size in the bottom-right
/// corner of the monitor, with a margin. The window always stays inside
/// the monitor rectangle.
pub fn bottom_right(monitor: Rect, width: i32, height: i32, margin: i32) -> (i32, i32) {
    let x = (monitor.right - margin - width).max(monitor.left);
    let y = (monitor.bottom - margin - height).max(monitor.top);
    (x, y)
}

/// Layout of text lines in the clock window. Each line is centered in the
/// box (user decision 2026-12-15), so a time that is narrower than the date
/// stands in the middle above it. Input: size (width, height) of each line.
/// Output: window width, window height, and the top-left position of each line.
pub fn layout_lines(sizes: &[(i32, i32)], pad_x: i32, pad_y: i32) -> (i32, i32, Vec<(i32, i32)>) {
    let text_width = sizes.iter().map(|s| s.0).max().unwrap_or(0);
    let text_height: i32 = sizes.iter().map(|s| s.1).sum();
    let width = (text_width + 2 * pad_x).max(1);
    let height = (text_height + 2 * pad_y).max(1);
    let mut y = pad_y;
    let mut positions = Vec::with_capacity(sizes.len());
    for &(w, h) in sizes {
        positions.push((pad_x + (text_width - w) / 2, y));
        y += h;
    }
    (width, height, positions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_time_is_centered_above_wide_date() {
        let (w, h, pos) = layout_lines(&[(60, 20), (80, 18)], 10, 4);
        assert_eq!((w, h), (100, 46));
        assert_eq!(pos, vec![(20, 4), (10, 24)]);
    }

    #[test]
    fn narrow_date_is_centered_below_wide_time() {
        let (_, _, pos) = layout_lines(&[(90, 20), (71, 18)], 10, 4);
        // Odd difference: the extra pixel goes to the right side.
        assert_eq!(pos, vec![(10, 4), (19, 24)]);
    }

    #[test]
    fn one_line_layout() {
        let (w, h, pos) = layout_lines(&[(50, 20)], 10, 4);
        assert_eq!((w, h), (70, 28));
        assert_eq!(pos, vec![(10, 4)]);
    }

    #[test]
    fn scale_values() {
        assert_eq!(scale(12, 96), 12);
        assert_eq!(scale(12, 144), 18);
        assert_eq!(scale(12, 192), 24);
        assert_eq!(points_to_pixels(12, 96), 16);
        assert_eq!(points_to_pixels(9, 144), 18);
    }

    #[test]
    fn bottom_right_on_main_monitor() {
        let m = Rect {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        assert_eq!(bottom_right(m, 100, 30, 10), (2450, 1400));
    }

    #[test]
    fn bottom_right_on_monitor_with_negative_coordinates() {
        let m = Rect {
            left: -2560,
            top: -200,
            right: 0,
            bottom: 1240,
        };
        assert_eq!(bottom_right(m, 100, 30, 10), (-110, 1200));
    }

    #[test]
    fn window_larger_than_monitor_stays_at_monitor_origin() {
        let m = Rect {
            left: 100,
            top: 100,
            right: 150,
            bottom: 120,
        };
        assert_eq!(bottom_right(m, 500, 500, 10), (100, 100));
    }
}
