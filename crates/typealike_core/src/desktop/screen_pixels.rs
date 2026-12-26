//! The pixels of the screen after the caret, which show what follows the caret where the field does
//! not tell it.

mod cursor;
mod pane;

use std::fmt;
use std::ops::Range;

use super::{AfterCaret, FIELD_EDGE_GAP, ScreenRect};

/// The lines below the line of the caret that the pixels after the caret show. A ghost text wraps
/// only onto these lines, and a long suggestion needs at most about 3 lines in a narrow terminal.
const LINES_BELOW_IN_PIXELS: i32 = 4;
/// The most that a channel can change across pixels that count as one color, out of 255: about 5
/// percent. The highlight of the line of the caret in a dark theme can differ from the background
/// by less, and the faintest text, such as a rule line in a terminal, differs by more.
const SAME_COLOR_RANGE: u8 = 12;
/// The part of the caret height at the top and the bottom of the line of the caret where a column
/// of the cursor can have another color, as one in this many. The highlight of the line, or its
/// border, can end there.
const CURSOR_END_DIVISOR: i32 = 8;
/// The part of the caret height that the text of the line of the caret can reach below the caret,
/// as one in this many. The caret of a terminal of xterm.js is shorter than its line, so the
/// descenders and the cursor of the line reach below it.
const CARET_LINE_TEXT_BELOW_DIVISOR: i32 = 3;

/// The opaque color of one pixel of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PixelColor {
    /// The red channel.
    pub red: u8,
    /// The green channel.
    pub green: u8,
    /// The blue channel.
    pub blue: u8,
}

impl PixelColor {
    fn channels(self) -> [u8; 3] {
        [self.red, self.green, self.blue]
    }
}

/// What the pixels after the caret show, and the field that a ghost text after the caret fits
/// into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PixelsAfterCaret {
    /// What follows the caret: text on its line, text only on the lines below, or nothing.
    pub(crate) after: AfterCaret,
    /// The field that a ghost text after the caret fits into. It ends at the edge of a box of the
    /// app on the line of the caret.
    pub(crate) field: ScreenRect,
}

/// The colors of the pixels of a rectangle of the screen, row by row, top row first. A platform
/// gives one pixel for each unit of [`ScreenRect`]. `Debug` shows only the rectangle, so logs never
/// hold what the screen shows.
#[derive(Clone, PartialEq, Eq)]
pub struct ScreenPixels {
    frame: ScreenRect,
    colors: Vec<PixelColor>,
}

impl ScreenPixels {
    /// The pixels of `frame`, from `colors`, row by row. `None` when `colors` does not have one
    /// color for each pixel of `frame`.
    #[must_use]
    pub fn new(frame: ScreenRect, colors: Vec<PixelColor>) -> Option<Self> {
        let width = usize::try_from(frame.right.checked_sub(frame.left)?).ok()?;
        let height = usize::try_from(frame.bottom.checked_sub(frame.top)?).ok()?;
        (width.checked_mul(height)? == colors.len()).then_some(Self { frame, colors })
    }

    /// The rectangle of the screen that the pixels show.
    #[must_use]
    pub fn frame(&self) -> ScreenRect {
        self.frame
    }

    /// The rectangle of the screen that a platform captures to tell what follows `caret` in
    /// `field`: the field from the top of the line of the caret to at most 4 lines below it.
    /// `None` when that rectangle has no area.
    #[must_use]
    pub fn area_after_caret(caret: ScreenRect, field: ScreenRect) -> Option<ScreenRect> {
        let line_height = caret.bottom.checked_sub(caret.top).filter(|height| *height > 0)?;
        let lines_bottom = caret
            .bottom
            .saturating_add(line_height.saturating_mul(LINES_BELOW_IN_PIXELS));
        let area = ScreenRect {
            left: field.left,
            top: caret.top,
            right: field.right,
            bottom: lines_bottom.min(field.bottom).max(caret.bottom),
        };
        area.has_area().then_some(area)
    }

    /// What these pixels show after `caret` in `field`, where a ghost text after the caret would
    /// show, and the field that this ghost text fits into: on the line of the caret up to the
    /// right edge of the field, and on the lines below that the pixels show. `None` when the
    /// pixels do not show the line of the caret.
    ///
    /// The line of the caret is empty when each row of its pixels has one color, as an empty line
    /// and a highlight of the line do. Near the caret, a column of one color is the cursor: a bar,
    /// or the block of a terminal. When each row changes its color at the same column, that
    /// column is the edge of a box of the app: the line is empty before it, and the field ends
    /// there. The lines below are empty when all their pixels in the field have one color.
    #[must_use]
    pub(crate) fn after_caret(&self, caret: ScreenRect, field: ScreenRect) -> Option<PixelsAfterCaret> {
        let caret_line = ScreenRect {
            left: caret.right,
            top: caret.top,
            right: field.right.saturating_sub(FIELD_EDGE_GAP).max(caret.right),
            bottom: caret.bottom,
        };
        if !self.shows(caret_line) {
            return None;
        }
        let field = match self.line_after_cursor(caret_line) {
            LineAfterCursor::Text => {
                return Some(PixelsAfterCaret {
                    after: AfterCaret::Text,
                    field,
                });
            }
            LineAfterCursor::Empty => field,
            LineAfterCursor::EdgeAt(edge) => ScreenRect { right: edge, ..field },
        };
        Some(PixelsAfterCaret {
            after: self.lines_below(caret, field),
            field,
        })
    }

    /// What `line`, the line of the caret from the caret to the right edge of the field, shows
    /// after the cursor, as the first column where each row stops having one color tells it.
    fn line_after_cursor(&self, line: ScreenRect) -> LineAfterCursor {
        let columns = self.column_after_cursor(line)..line.right;
        let mut color_changes =
            (line.top..line.bottom).map(|row| self.color_change_in_row(row, columns.clone()));
        let Some(first_change) = color_changes.next() else {
            return LineAfterCursor::Empty;
        };
        if !color_changes.all(|change| change == first_change) {
            return LineAfterCursor::Text;
        }
        first_change.map_or(LineAfterCursor::Empty, LineAfterCursor::EdgeAt)
    }

    /// The first column after the cursor at the left of `line`. The cursor is the run of columns
    /// from the caret, at most as wide as the line is high, that each have one color between the
    /// rows at the top and the bottom of the line where the highlight of the line can end.
    fn column_after_cursor(&self, line: ScreenRect) -> i32 {
        let line_height = line.bottom.saturating_sub(line.top);
        let widest_cursor_end = line.left.saturating_add(line_height).min(line.right);
        let end_rows = line_height / CURSOR_END_DIVISOR;
        let inside_rows = line.top.saturating_add(end_rows)..line.bottom.saturating_sub(end_rows);
        (line.left..widest_cursor_end)
            .find(|&column| !is_one_color(inside_rows.clone().map(|row| self.color_at(column, row))))
            .unwrap_or(widest_cursor_end)
    }

    /// The first of `columns` where `row` stops having one color, as [`is_one_color`] tells it for
    /// the pixels of the row from the start of `columns`. `None` when the row has one color.
    fn color_change_in_row(&self, row: i32, mut columns: Range<i32>) -> Option<i32> {
        let mut channels = ChannelRange::EMPTY;
        columns.find(|&column| {
            channels = channels.with(self.color_at(column, row));
            !channels.is_one_color()
        })
    }

    /// What the lines below the line of `caret` in `field` show: [`AfterCaret::TextBelow`] when
    /// they have text, or when the pixels do not show them all, else [`AfterCaret::Nothing`]. They
    /// start one third of the caret height below the caret, where the text of the line of the
    /// caret ends.
    fn lines_below(&self, caret: ScreenRect, field: ScreenRect) -> AfterCaret {
        let line_height = caret.bottom.saturating_sub(caret.top);
        let lines_below = ScreenRect {
            left: field.left.saturating_add(FIELD_EDGE_GAP),
            top: caret
                .bottom
                .saturating_add(line_height / CARET_LINE_TEXT_BELOW_DIVISOR),
            right: field.right.saturating_sub(FIELD_EDGE_GAP),
            bottom: field.bottom.min(self.frame.bottom),
        };
        let is_below_empty =
            !lines_below.has_area() || self.shows(lines_below) && is_one_color(self.pixels_in(lines_below));
        if is_below_empty {
            AfterCaret::Nothing
        } else {
            AfterCaret::TextBelow
        }
    }

    /// Whether the pixels show all of `area`.
    fn shows(&self, area: ScreenRect) -> bool {
        area.left >= self.frame.left
            && area.top >= self.frame.top
            && area.right <= self.frame.right
            && area.bottom <= self.frame.bottom
    }

    /// The colors of the pixels of `area`, which the pixels show.
    fn pixels_in(&self, area: ScreenRect) -> impl Iterator<Item = PixelColor> + '_ {
        (area.top..area.bottom)
            .flat_map(move |row| (area.left..area.right).map(move |column| self.color_at(column, row)))
    }

    /// The color of the pixel at `column` and `row` on the screen, inside the frame.
    fn color_at(&self, column: i32, row: i32) -> PixelColor {
        let width = self.frame.right.saturating_sub(self.frame.left);
        let index = row
            .saturating_sub(self.frame.top)
            .saturating_mul(width)
            .saturating_add(column.saturating_sub(self.frame.left));
        usize::try_from(index)
            .ok()
            .and_then(|index| self.colors.get(index).copied())
            .expect("the caller asks only for a pixel inside the frame")
    }
}

/// What the line of the caret shows after the cursor, up to the right edge of the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineAfterCursor {
    /// Each row has one color: an empty line, or the highlight of the line.
    Empty,
    /// Each row has one color up to this column, where each row changes its color: the edge of a
    /// box of the app, as the input box of opencode, which has its own background.
    EdgeAt(i32),
    /// The rows change their color at different columns, as the glyphs of a text do.
    Text,
}

/// The lowest and the highest value of each channel of some colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ChannelRange {
    lowest: [u8; 3],
    highest: [u8; 3],
}

impl ChannelRange {
    /// The range of no colors, which counts as one color.
    const EMPTY: Self = Self {
        lowest: [u8::MAX; 3],
        highest: [u8::MIN; 3],
    };

    /// This range, made wider to also hold `color`.
    fn with(self, color: PixelColor) -> Self {
        let channels = color.channels();
        Self {
            lowest: [0, 1, 2].map(|channel| self.lowest[channel].min(channels[channel])),
            highest: [0, 1, 2].map(|channel| self.highest[channel].max(channels[channel])),
        }
    }

    /// Whether the colors of this range count as one color: no channel changes by more than
    /// [`SAME_COLOR_RANGE`].
    fn is_one_color(self) -> bool {
        self.lowest
            .iter()
            .zip(self.highest)
            .all(|(low, high)| high <= low.saturating_add(SAME_COLOR_RANGE))
    }
}

/// Whether `colors` count as one color: no channel changes by more than [`SAME_COLOR_RANGE`].
/// No colors count as one color.
fn is_one_color(colors: impl IntoIterator<Item = PixelColor>) -> bool {
    colors
        .into_iter()
        .fold(ChannelRange::EMPTY, ChannelRange::with)
        .is_one_color()
}

impl fmt::Debug for ScreenPixels {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ScreenPixels")
            .field("frame", &self.frame)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACKGROUND: PixelColor = gray(30);
    const TEXT: PixelColor = gray(220);
    const CURSOR: PixelColor = gray(190);
    /// The highlight of the line of the caret, as faint as in a dark theme.
    const HIGHLIGHT: PixelColor = gray(39);
    const RULE: PixelColor = gray(50);
    /// A field of 120 x 80 pixels at the top left of the screen.
    const FIELD: ScreenRect = rect(0, 0, 120, 80);
    /// A caret 16 pixels high at 40, on the line from 10 to 26.
    const CARET: ScreenRect = rect(40, 10, 40, 26);
    /// The background of a terminal around the box of a terminal app, darker than the box.
    const TERMINAL_BACKGROUND: PixelColor = gray(10);
    /// The part of the field inside a box of a terminal app that has its own background and no
    /// border on the right, as the input box of opencode.
    const FIELD_OF_THE_BOX: ScreenRect = rect(0, 0, 90, 80);

    const fn gray(level: u8) -> PixelColor {
        PixelColor {
            red: level,
            green: level,
            blue: level,
        }
    }

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// A picture of the screen, painted one rectangle at a time on the background.
    struct Canvas {
        frame: ScreenRect,
        colors: Vec<PixelColor>,
    }

    impl Canvas {
        fn of(frame: ScreenRect) -> Self {
            let width = usize::try_from(frame.right - frame.left).unwrap();
            let height = usize::try_from(frame.bottom - frame.top).unwrap();
            Self {
                frame,
                colors: vec![BACKGROUND; width * height],
            }
        }

        fn paint(mut self, area: ScreenRect, color: PixelColor) -> Self {
            let width = self.frame.right - self.frame.left;
            for y in area.top.max(self.frame.top)..area.bottom.min(self.frame.bottom) {
                for x in area.left.max(self.frame.left)..area.right.min(self.frame.right) {
                    let index = (y - self.frame.top) * width + (x - self.frame.left);
                    self.colors[usize::try_from(index).unwrap()] = color;
                }
            }
            self
        }

        fn pixels(self) -> ScreenPixels {
            ScreenPixels::new(self.frame, self.colors).unwrap()
        }
    }

    /// The box of a terminal app in [`FIELD_OF_THE_BOX`], on the background of the terminal.
    fn box_up_to_its_edge() -> Canvas {
        Canvas::of(FIELD).paint(
            rect(FIELD_OF_THE_BOX.right, 0, FIELD.right, FIELD.bottom),
            TERMINAL_BACKGROUND,
        )
    }

    fn seen_in(canvas: Canvas) -> Option<PixelsAfterCaret> {
        canvas.pixels().after_caret(CARET, FIELD)
    }

    fn after_caret_in(canvas: Canvas) -> Option<AfterCaret> {
        seen_in(canvas).map(|seen| seen.after)
    }

    #[test]
    fn colors_must_fill_the_frame() {
        let frames = [rect(0, 0, 3, 2), rect(0, 0, 2, 2), rect(0, 0, 3, -2)];

        let pixels = frames.map(|frame| ScreenPixels::new(frame, vec![BACKGROUND; 6]).is_some());

        assert_eq!(pixels, [true, false, false]);
    }

    #[test]
    fn area_after_caret_spans_the_field_from_the_caret_line_to_four_lines_below_it() {
        let fields = [FIELD, rect(0, 0, 120, 40), rect(0, 0, 120, 20)];

        let areas = fields.map(|field| ScreenPixels::area_after_caret(CARET, field));

        assert_eq!(
            areas,
            [
                Some(rect(0, 10, 120, 80)),
                Some(rect(0, 10, 120, 40)),
                Some(rect(0, 10, 120, 26)),
            ]
        );
    }

    #[test]
    fn caret_without_height_has_no_area_after_it() {
        let area = ScreenPixels::area_after_caret(rect(40, 10, 40, 10), FIELD);

        assert_eq!(area, None);
    }

    #[test]
    fn background_after_the_caret_shows_nothing() {
        let after = after_caret_in(Canvas::of(FIELD));

        assert_eq!(after, Some(AfterCaret::Nothing));
    }

    #[test]
    fn text_on_the_line_of_the_caret_follows_the_caret() {
        let canvas = Canvas::of(FIELD).paint(rect(90, 14, 96, 22), TEXT);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Text));
    }

    #[test]
    fn character_right_after_the_caret_follows_the_caret() {
        let canvas = Canvas::of(FIELD).paint(rect(41, 14, 43, 24), TEXT);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Text));
    }

    #[test]
    fn bar_cursor_at_the_caret_is_no_text() {
        let canvas = Canvas::of(FIELD).paint(rect(39, 10, 41, 26), CURSOR);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Nothing));
    }

    #[test]
    fn block_cursor_of_a_terminal_is_no_text() {
        let canvas = Canvas::of(FIELD).paint(rect(39, 9, 48, 27), CURSOR);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Nothing));
    }

    #[test]
    fn highlight_of_the_line_of_the_caret_is_no_text() {
        let canvas = Canvas::of(FIELD)
            .paint(rect(0, 11, 120, 26), HIGHLIGHT)
            .paint(rect(39, 11, 41, 26), CURSOR);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Nothing));
    }

    #[test]
    fn border_of_the_highlight_of_the_line_of_the_caret_is_no_text() {
        let canvas = Canvas::of(FIELD)
            .paint(rect(0, 10, 120, 12), RULE)
            .paint(rect(0, 24, 120, 26), RULE)
            .paint(rect(39, 10, 41, 26), CURSOR);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Nothing));
    }

    #[test]
    fn line_of_one_color_across_the_line_of_the_caret_ends_the_field_before_it() {
        let canvas = Canvas::of(FIELD).paint(rect(100, 0, 101, 80), RULE);

        assert_eq!(
            seen_in(canvas),
            Some(PixelsAfterCaret {
                after: AfterCaret::Nothing,
                field: rect(0, 0, 100, 80),
            })
        );
    }

    #[test]
    fn edge_of_a_box_in_every_row_of_the_line_of_the_caret_ends_the_field_there() {
        let seen = seen_in(box_up_to_its_edge());

        assert_eq!(
            seen,
            Some(PixelsAfterCaret {
                after: AfterCaret::Nothing,
                field: FIELD_OF_THE_BOX,
            })
        );
    }

    #[test]
    fn text_below_the_caret_inside_a_box_is_text_below_in_the_field_of_the_box() {
        let canvas = box_up_to_its_edge().paint(rect(10, 46, 30, 54), TEXT);

        assert_eq!(
            seen_in(canvas),
            Some(PixelsAfterCaret {
                after: AfterCaret::TextBelow,
                field: FIELD_OF_THE_BOX,
            })
        );
    }

    #[test]
    fn text_before_the_edge_of_a_box_follows_the_caret() {
        let canvas = box_up_to_its_edge().paint(rect(60, 14, 66, 22), TEXT);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Text));
    }

    #[test]
    fn glyph_that_does_not_fill_every_row_of_the_line_follows_the_caret() {
        let canvas = Canvas::of(FIELD).paint(rect(90, 11, 92, 25), TEXT);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Text));
    }

    #[test]
    fn text_before_the_caret_is_not_after_it() {
        let canvas = Canvas::of(FIELD).paint(rect(4, 14, 38, 24), TEXT);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Nothing));
    }

    #[test]
    fn text_at_the_right_edge_of_the_field_where_no_ghost_text_shows_is_no_text() {
        let canvas = Canvas::of(FIELD).paint(rect(118, 0, 120, 80), RULE);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Nothing));
    }

    #[test]
    fn text_before_a_caret_shorter_than_its_line_is_not_text_below() {
        let canvas = Canvas::of(FIELD).paint(rect(4, 14, 38, 31), TEXT);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::Nothing));
    }

    #[test]
    fn text_on_a_line_below_the_caret_is_text_below() {
        let canvas = Canvas::of(FIELD).paint(rect(10, 46, 30, 54), TEXT);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::TextBelow));
    }

    #[test]
    fn rule_line_below_the_caret_is_text_below() {
        let canvas = Canvas::of(FIELD).paint(rect(0, 33, 120, 34), RULE);

        assert_eq!(after_caret_in(canvas), Some(AfterCaret::TextBelow));
    }

    #[test]
    fn pixels_that_end_above_the_bottom_of_the_field_tell_about_the_lines_that_they_show() {
        let canvas = Canvas::of(rect(0, 10, 120, 42)).paint(rect(10, 36, 30, 42), TEXT);

        let after = canvas.pixels().after_caret(CARET, FIELD).map(|seen| seen.after);

        assert_eq!(after, Some(AfterCaret::TextBelow));
    }

    #[test]
    fn pixels_narrower_than_the_lines_below_do_not_let_the_ghost_text_wrap() {
        let canvas = Canvas::of(rect(20, 10, 120, 80));

        let after = canvas.pixels().after_caret(CARET, FIELD).map(|seen| seen.after);

        assert_eq!(after, Some(AfterCaret::TextBelow));
    }

    #[test]
    fn pixels_without_the_whole_line_of_the_caret_tell_nothing() {
        let frames = [rect(0, 12, 120, 80), rect(0, 0, 100, 80), rect(50, 0, 120, 80)];

        let seen = frames.map(|frame| Canvas::of(frame).pixels().after_caret(CARET, FIELD));

        assert_eq!(seen, [None, None, None]);
    }

    /// A block cursor of a terminal, one cell of 8 x 17 pixels.
    const CURSOR_BLOCK: ScreenRect = rect(40, 30, 48, 47);

    /// A line of text before the cursor: glyphs of 6 x 10 pixels, each an "H" of strokes 1 pixel
    /// wide, from 10 to 38.
    fn with_text_before_the_cursor(canvas: Canvas) -> Canvas {
        [10, 18, 26, 34].into_iter().fold(canvas, |canvas, left| {
            canvas
                .paint(rect(left, 34, left + 1, 44), TEXT)
                .paint(rect(left + 5, 34, left + 6, 44), TEXT)
                .paint(rect(left, 38, left + 6, 39), TEXT)
        })
    }

    #[test]
    fn cursor_blocks_give_the_block_cursor_after_the_text() {
        let canvas = with_text_before_the_cursor(Canvas::of(FIELD)).paint(CURSOR_BLOCK, CURSOR);

        assert_eq!(canvas.pixels().cursor_blocks(), [CURSOR_BLOCK]);
    }

    #[test]
    fn cursor_blocks_give_a_dark_block_on_a_light_background() {
        let canvas = Canvas::of(FIELD)
            .paint(FIELD, gray(245))
            .paint(CURSOR_BLOCK, gray(40));

        assert_eq!(canvas.pixels().cursor_blocks(), [CURSOR_BLOCK]);
    }

    #[test]
    fn cursor_blocks_give_each_block_of_two_panes() {
        let other = rect(90, 30, 98, 47);
        let canvas = Canvas::of(FIELD).paint(CURSOR_BLOCK, CURSOR).paint(other, CURSOR);

        assert_eq!(canvas.pixels().cursor_blocks(), [CURSOR_BLOCK, other]);
    }

    #[test]
    fn cursor_blocks_leave_out_shapes_that_are_not_a_cell() {
        let shapes = [
            rect(40, 30, 42, 47),
            rect(40, 30, 80, 47),
            rect(40, 10, 48, 70),
            rect(40, 30, 48, 36),
        ];

        let blocks = shapes.map(|shape| Canvas::of(FIELD).paint(shape, CURSOR).pixels().cursor_blocks());

        assert_eq!(blocks, [vec![], vec![], vec![], vec![]]);
    }

    /// The block cursor on a letter: [`CURSOR_BLOCK`] with an "o" of strokes 1 pixel wide in the
    /// color of the background, from 36 to 43, which does not touch the sides of the cell.
    fn cursor_on_a_letter(canvas: Canvas) -> Canvas {
        canvas
            .paint(CURSOR_BLOCK, CURSOR)
            .paint(rect(42, 36, 46, 37), BACKGROUND)
            .paint(rect(42, 42, 46, 43), BACKGROUND)
            .paint(rect(41, 37, 42, 42), BACKGROUND)
            .paint(rect(46, 37, 47, 42), BACKGROUND)
    }

    #[test]
    fn cursor_blocks_give_the_block_cursor_on_a_letter() {
        let canvas = cursor_on_a_letter(with_text_before_the_cursor(Canvas::of(FIELD)));

        assert_eq!(canvas.pixels().cursor_blocks(), [CURSOR_BLOCK]);
    }

    #[test]
    fn cursor_blocks_leave_out_a_hollow_cursor() {
        let canvas = Canvas::of(FIELD)
            .paint(CURSOR_BLOCK, CURSOR)
            .paint(rect(41, 31, 47, 46), BACKGROUND);

        assert_eq!(canvas.pixels().cursor_blocks(), []);
    }

    #[test]
    fn cursor_blocks_leave_out_a_letter_that_touches_a_side_of_the_cell() {
        let canvas = cursor_on_a_letter(Canvas::of(FIELD)).paint(rect(47, 38, 48, 40), BACKGROUND);

        assert_eq!(canvas.pixels().cursor_blocks(), []);
    }

    /// The stem and the bar of a letter in the color of the cursor, whose pixels touch the left side
    /// of [`CURSOR_BLOCK`] at two places.
    fn with_a_letter_that_touches_the_cursor(canvas: Canvas) -> Canvas {
        canvas
            .paint(rect(39, 35, 40, 39), CURSOR)
            .paint(rect(35, 41, 40, 42), CURSOR)
    }

    #[test]
    fn cursor_blocks_give_the_block_cursor_that_the_letter_before_it_touches() {
        let canvas = with_a_letter_that_touches_the_cursor(Canvas::of(FIELD)).paint(CURSOR_BLOCK, CURSOR);

        assert_eq!(canvas.pixels().cursor_blocks(), [CURSOR_BLOCK]);
    }

    #[test]
    fn cursor_blocks_leave_out_a_cross_and_a_cursor_on_a_letter_that_another_letter_touches() {
        let cross = Canvas::of(FIELD)
            .paint(CURSOR_BLOCK, CURSOR)
            .paint(rect(34, 35, 54, 41), CURSOR);
        let letter_in_the_cell = with_a_letter_that_touches_the_cursor(cursor_on_a_letter(Canvas::of(FIELD)));

        let blocks = [cross, letter_in_the_cell].map(|canvas| canvas.pixels().cursor_blocks());

        assert_eq!(blocks, [vec![], vec![]]);
    }

    #[test]
    fn cursor_blocks_leave_out_the_highlight_of_a_word_in_a_diff() {
        let highlight = PixelColor {
            red: 35,
            green: 110,
            blue: 45,
        };
        let canvas = Canvas::of(FIELD).paint(CURSOR_BLOCK, highlight);

        assert_eq!(canvas.pixels().cursor_blocks(), []);
    }

    #[test]
    fn cursor_blocks_leave_out_a_block_at_the_edge_of_the_pixels() {
        let at_edge = rect(0, 30, 8, 47);
        let canvas = Canvas::of(FIELD).paint(at_edge, CURSOR);

        assert_eq!(canvas.pixels().cursor_blocks(), []);
    }

    /// The border of the panes of a window, as faint as in a dark theme.
    const BORDER: PixelColor = gray(41);
    /// The pane of a terminal between borders in a window of [`FIELD`], whose other panes have the
    /// background of the terminal.
    const TERMINAL_PANE: ScreenRect = rect(31, 21, 119, 70);
    /// The cell of the cursor in [`TERMINAL_PANE`], after the text of its input line.
    const PANE_CELL: ScreenRect = rect(50, 50, 57, 64);

    /// A window with a side bar at the left, an editor above [`TERMINAL_PANE`] and a status bar
    /// below it.
    fn window_with_a_terminal_pane() -> Canvas {
        Canvas::of(FIELD)
            .paint(rect(30, 0, 31, 70), BORDER)
            .paint(rect(30, 20, 120, 21), BORDER)
            .paint(rect(30, 70, 120, 71), BORDER)
            .paint(rect(119, 20, 120, 71), BORDER)
            .paint(rect(36, 52, 48, 62), TEXT)
            .paint(PANE_CELL, CURSOR)
    }

    #[test]
    fn pane_of_a_terminal_ends_at_its_borders() {
        let pixels = window_with_a_terminal_pane().pixels();

        assert_eq!(pixels.pane_around(PANE_CELL), Some(TERMINAL_PANE));
    }

    #[test]
    fn pane_of_a_terminal_holds_the_text_on_both_sides_of_a_rule_line() {
        let rule = rect(TERMINAL_PANE.left + 2, 44, TERMINAL_PANE.right - 2, 45);

        let pixels = window_with_a_terminal_pane().paint(rule, RULE).pixels();

        assert_eq!(pixels.pane_around(PANE_CELL), Some(TERMINAL_PANE));
    }

    #[test]
    fn pane_of_a_terminal_leaves_out_the_open_tab_above_it() {
        let opening_of_the_tab = rect(40, 20, 60, 21);

        let pixels = window_with_a_terminal_pane()
            .paint(rect(30, 10, 120, 11), BORDER)
            .paint(rect(39, 10, 40, 21), BORDER)
            .paint(rect(60, 10, 61, 21), BORDER)
            .paint(opening_of_the_tab, BACKGROUND)
            .pixels();

        assert_eq!(pixels.pane_around(PANE_CELL), Some(TERMINAL_PANE));
    }

    #[test]
    fn terminal_without_borders_fills_the_window() {
        let pixels = Canvas::of(FIELD).paint(PANE_CELL, CURSOR).pixels();

        assert_eq!(pixels.pane_around(PANE_CELL), Some(FIELD));
    }

    #[test]
    fn cell_outside_the_pixels_has_no_pane() {
        let pixels = window_with_a_terminal_pane().pixels();

        assert_eq!(pixels.pane_around(rect(118, 50, 125, 64)), None);
    }

    #[test]
    fn debug_does_not_reveal_the_pixels() {
        let pixels = Canvas::of(rect(0, 0, 2, 1)).pixels();

        let shown = format!("{pixels:?}");

        assert_eq!(
            shown,
            "ScreenPixels { frame: ScreenRect { left: 0, top: 0, right: 2, bottom: 1 }, .. }"
        );
    }
}
