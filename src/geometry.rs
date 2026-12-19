//! Rectangles and the position calculation of the clock window.
//! No Windows calls. All functions have tests.

use crate::config::{HorizontalPosition, TextAlign, VerticalEdge};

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

/// Top-left position of a clock window of the given size on the monitor.
/// `offset_x` and `offset_y` are in pixels (already scaled). `offset_x` is the
/// distance from the left or right edge and is not used for a centered clock.
/// The window always stays inside the monitor rectangle.
pub fn place(
    monitor: Rect,
    width: i32,
    height: i32,
    vertical: VerticalEdge,
    horizontal: HorizontalPosition,
    offset_x: i32,
    offset_y: i32,
) -> (i32, i32) {
    let x = match horizontal {
        HorizontalPosition::Left => monitor.left + offset_x,
        HorizontalPosition::Center => monitor.left + (monitor.width() - width) / 2,
        HorizontalPosition::Right => monitor.right - offset_x - width,
    };
    let y = match vertical {
        VerticalEdge::Top => monitor.top + offset_y,
        VerticalEdge::Bottom => monitor.bottom - offset_y - height,
    };
    (
        x.min(monitor.right - width).max(monitor.left),
        y.min(monitor.bottom - height).max(monitor.top),
    )
}

/// Convert a size in pixels back to device-independent units (96 per inch).
pub fn unscale(value: i32, dpi: u32) -> i32 {
    let dpi = i64::from(dpi.max(1));
    ((i64::from(value) * 96 + dpi / 2) / dpi) as i32
}

/// Position settings for a clock window that the user dropped at `window`
/// (build P1, user decisions 2026-12-19): the nearer top or bottom edge, and
/// the nearer left or right edge. The clock is centered only when its center
/// is at most `center_snap` pixels from the monitor center, so that it stays
/// where the user dropped it. Offsets are in units of 1/96 inch (the unit of
/// the settings). For a centered clock `offset_x` is the old value.
pub fn placement_from_window(
    monitor: Rect,
    window: Rect,
    dpi: u32,
    center_snap: i32,
    old_offset_x: i32,
) -> (VerticalEdge, HorizontalPosition, i32, i32) {
    let limit = |pixels: i32| unscale(pixels.max(0), dpi).min(crate::config::MAX_OFFSET);
    let top_gap = window.top - monitor.top;
    let bottom_gap = monitor.bottom - window.bottom;
    let (vertical, offset_y) = if top_gap < bottom_gap {
        (VerticalEdge::Top, limit(top_gap))
    } else {
        (VerticalEdge::Bottom, limit(bottom_gap))
    };
    let window_center = window.left + window.width() / 2;
    let monitor_center = monitor.left + monitor.width() / 2;
    let left_gap = window.left - monitor.left;
    let right_gap = monitor.right - window.right;
    let (horizontal, offset_x) = if (window_center - monitor_center).abs() <= center_snap {
        (HorizontalPosition::Center, old_offset_x)
    } else if left_gap < right_gap {
        (HorizontalPosition::Left, limit(left_gap))
    } else {
        (HorizontalPosition::Right, limit(right_gap))
    };
    (vertical, horizontal, offset_x, offset_y)
}

/// A point that is always inside the clock window: near the corner (or edge
/// center) where the clock is anchored. `inset` is a distance that is smaller
/// than the padding of the clock box. Used to find the window below the clock
/// also before the clock is drawn or while it is hidden.
pub fn anchor_point(
    monitor: Rect,
    vertical: VerticalEdge,
    horizontal: HorizontalPosition,
    offset_x: i32,
    offset_y: i32,
    inset: i32,
) -> (i32, i32) {
    let x = match horizontal {
        HorizontalPosition::Left => monitor.left + offset_x + inset,
        HorizontalPosition::Center => monitor.left + monitor.width() / 2,
        HorizontalPosition::Right => monitor.right - offset_x - inset - 1,
    };
    let y = match vertical {
        VerticalEdge::Top => monitor.top + offset_y + inset,
        VerticalEdge::Bottom => monitor.bottom - offset_y - inset - 1,
    };
    (
        x.clamp(monitor.left, monitor.right - 1),
        y.clamp(monitor.top, monitor.bottom - 1),
    )
}

/// One piece of a clock text line: a single digit 0-9, or other text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Digit(char),
    Text(String),
}

/// Split a line into digits and the text between them. Each digit gets a
/// cell of the same width, so a changing digit (1 to 2) does not move the
/// other text (M4b test, 2026-12-15). Text between digits is drawn as one
/// piece, so letters keep their normal spacing and shaping.
pub fn split_digits(line: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    for c in line.chars() {
        if c.is_ascii_digit() {
            if !text.is_empty() {
                pieces.push(Piece::Text(std::mem::take(&mut text)));
            }
            pieces.push(Piece::Digit(c));
        } else {
            text.push(c);
        }
    }
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
    pieces
}

/// Positions of the pieces of one line. `widths` is the measured width of
/// each piece; `digit_cell` is the width of the widest digit of the font.
/// A digit is centered in its cell. Returns the line width and the x
/// position of each piece.
pub fn piece_layout(pieces: &[Piece], widths: &[i32], digit_cell: i32) -> (i32, Vec<i32>) {
    let mut x = 0;
    let mut positions = Vec::with_capacity(pieces.len());
    for (piece, &w) in pieces.iter().zip(widths) {
        match piece {
            Piece::Digit(_) => {
                let cell = digit_cell.max(w);
                positions.push(x + (cell - w) / 2);
                x += cell;
            }
            Piece::Text(_) => {
                positions.push(x);
                x += w;
            }
        }
    }
    (x, positions)
}

/// Layout of text lines in the clock window. Each line is aligned in the box
/// as selected (FR-21a; default center, so a time that is narrower than the
/// date stands in the middle above it). Input: size (width, height) of each
/// line. Output: window width, window height, and the top-left position of
/// each line.
pub fn layout_lines(
    sizes: &[(i32, i32)],
    pad_x: i32,
    pad_y: i32,
    align: TextAlign,
) -> (i32, i32, Vec<(i32, i32)>) {
    let text_width = sizes.iter().map(|s| s.0).max().unwrap_or(0);
    let text_height: i32 = sizes.iter().map(|s| s.1).sum();
    let width = (text_width + 2 * pad_x).max(1);
    let height = (text_height + 2 * pad_y).max(1);
    let mut y = pad_y;
    let mut positions = Vec::with_capacity(sizes.len());
    for &(w, h) in sizes {
        let free = text_width - w;
        let x = match align {
            TextAlign::Left => 0,
            TextAlign::Center => free / 2,
            TextAlign::Right => free,
        };
        positions.push((pad_x + x, y));
        y += h;
    }
    (width, height, positions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_time_is_centered_above_wide_date() {
        let (w, h, pos) = layout_lines(&[(60, 20), (80, 18)], 10, 4, TextAlign::Center);
        assert_eq!((w, h), (100, 46));
        assert_eq!(pos, vec![(20, 4), (10, 24)]);
    }

    #[test]
    fn narrow_date_is_centered_below_wide_time() {
        let (_, _, pos) = layout_lines(&[(90, 20), (71, 18)], 10, 4, TextAlign::Center);
        // Odd difference: the extra pixel goes to the right side.
        assert_eq!(pos, vec![(10, 4), (19, 24)]);
    }

    #[test]
    fn one_line_layout() {
        let (w, h, pos) = layout_lines(&[(50, 20)], 10, 4, TextAlign::Center);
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
    fn digits_and_text_are_split() {
        assert_eq!(
            split_digits("12:05 PM"),
            vec![
                Piece::Digit('1'),
                Piece::Digit('2'),
                Piece::Text(":".into()),
                Piece::Digit('0'),
                Piece::Digit('5'),
                Piece::Text(" PM".into()),
            ]
        );
        assert_eq!(split_digits("Tue"), vec![Piece::Text("Tue".into())]);
        assert!(split_digits("").is_empty());
    }

    #[test]
    fn line_width_does_not_change_with_digits() {
        // Narrow "1" (4 px) and wide "8" (9 px), digit cell 9 px, ":" 3 px.
        let a = split_digits("11:11");
        let b = split_digits("18:58");
        let (wa, pa) = piece_layout(&a, &[4, 4, 3, 4, 4], 9);
        let (wb, pb) = piece_layout(&b, &[4, 9, 3, 9, 9], 9);
        assert_eq!(wa, 39);
        assert_eq!(wa, wb);
        // The colon is at the same place in both.
        assert_eq!(pa[2], pb[2]);
        // A narrow digit is centered in its cell.
        assert_eq!(pa[0], 2);
        assert_eq!(pb[1], 9);
    }

    #[test]
    fn left_and_right_text_alignment() {
        let (_, _, left) = layout_lines(&[(60, 20), (80, 18)], 10, 4, TextAlign::Left);
        assert_eq!(left, vec![(10, 4), (10, 24)]);
        let (_, _, right) = layout_lines(&[(60, 20), (80, 18)], 10, 4, TextAlign::Right);
        assert_eq!(right, vec![(30, 4), (10, 24)]);
    }

    const MAIN: Rect = Rect {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1440,
    };
    // The user's LG monitor, to the left of the main monitor.
    const LEFT: Rect = Rect {
        left: -3440,
        top: 0,
        right: 0,
        bottom: 1440,
    };

    use HorizontalPosition as H;
    use VerticalEdge as V;

    #[test]
    fn bottom_right_is_the_same_as_before_build_m4a() {
        assert_eq!(
            place(MAIN, 100, 30, V::Bottom, H::Right, 10, 10),
            (2450, 1400)
        );
        assert_eq!(
            place(LEFT, 100, 30, V::Bottom, H::Right, 10, 10),
            (-110, 1400)
        );
    }

    #[test]
    fn all_positions_on_the_monitor() {
        assert_eq!(
            place(LEFT, 100, 30, V::Bottom, H::Left, 10, 10),
            (-3430, 1400)
        );
        assert_eq!(
            place(LEFT, 100, 30, V::Bottom, H::Center, 10, 10),
            (-1770, 1400)
        );
        assert_eq!(place(LEFT, 100, 30, V::Top, H::Left, 20, 5), (-3420, 5));
        assert_eq!(place(LEFT, 100, 30, V::Top, H::Center, 999, 0), (-1770, 0));
        assert_eq!(place(LEFT, 100, 30, V::Top, H::Right, 0, 0), (-100, 0));
    }

    #[test]
    fn window_stays_inside_the_monitor() {
        let small = Rect {
            left: 100,
            top: 100,
            right: 150,
            bottom: 120,
        };
        assert_eq!(
            place(small, 500, 500, V::Bottom, H::Right, 10, 10),
            (100, 100)
        );
        // Offsets larger than the monitor do not move the clock off the monitor.
        assert_eq!(
            place(MAIN, 100, 30, V::Top, H::Left, 5000, 5000),
            (2460, 1410)
        );
    }

    fn window_at(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }

    #[test]
    fn unscale_is_the_reverse_of_scale() {
        assert_eq!(unscale(15, 144), 10);
        assert_eq!(unscale(75, 144), 50);
        assert_eq!(unscale(10, 96), 10);
        for dpi in [96, 120, 144, 168, 192] {
            for v in [0, 1, 10, 50, 333, 2000] {
                assert_eq!(unscale(scale(v, dpi), dpi), v, "{v} at {dpi}");
            }
        }
    }

    #[test]
    fn dropped_clock_gets_the_nearest_edges() {
        // Lower left part of the LG monitor.
        let p = placement_from_window(LEFT, window_at(-3300, 1300, 100, 30), 96, 16, 10);
        assert_eq!(p, (V::Bottom, H::Left, 140, 110));
        // Upper right part.
        let p = placement_from_window(LEFT, window_at(-300, 20, 100, 30), 96, 16, 10);
        assert_eq!(p, (V::Top, H::Right, 200, 20));
        // Near the center: centered, the old side offset stays.
        let p = placement_from_window(LEFT, window_at(-1770 + 10, 700, 100, 30), 96, 16, 77);
        assert_eq!(p, (V::Top, H::Center, 77, 700));
        // Outside the snap distance: stays where it is.
        let p = placement_from_window(LEFT, window_at(-1770 - 40, 700, 100, 30), 96, 16, 77);
        assert_eq!(p, (V::Top, H::Left, 1630, 700));
    }

    #[test]
    fn dropped_clock_comes_back_to_the_same_place() {
        // 4K monitor at 150 %: offsets in settings units, then placed again.
        let main = Rect {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2160,
        };
        for (x, y) in [(15, 2085), (3000, 30), (1200, 1500), (3700, 2100)] {
            let w = window_at(x, y, 120, 45);
            let (v, h, ox, oy) = placement_from_window(main, w, 144, 24, 10);
            let (px, py) = place(main, 120, 45, v, h, scale(ox, 144), scale(oy, 144));
            assert!(
                (px - x).abs() <= 1 && (py - y).abs() <= 1,
                "{x},{y} -> {px},{py}"
            );
        }
    }

    #[test]
    fn dropped_clock_offsets_are_limited() {
        let wide = Rect {
            left: 0,
            top: 0,
            right: 9000,
            bottom: 1000,
        };
        let p = placement_from_window(wide, window_at(4000, 0, 100, 30), 96, 16, 10);
        assert_eq!(p, (V::Top, H::Left, crate::config::MAX_OFFSET, 0));
    }

    #[test]
    fn anchor_point_is_inside_the_clock() {
        for v in [V::Top, V::Bottom] {
            for h in [H::Left, H::Center, H::Right] {
                let (x, y) = place(LEFT, 100, 30, v, h, 10, 10);
                let (px, py) = anchor_point(LEFT, v, h, 10, 10, 4);
                assert!(px >= x && px < x + 100, "{v:?} {h:?} x {px}");
                assert!(py >= y && py < y + 30, "{v:?} {h:?} y {py}");
            }
        }
        // Same point as before build M4a for the default position.
        assert_eq!(
            anchor_point(LEFT, V::Bottom, H::Right, 10, 10, 4),
            (-15, 1425)
        );
    }
}
