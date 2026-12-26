//! The block cursor of a terminal in the pixels of a field that gives no caret.

use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;

use super::{ChannelRange, PixelColor, ScreenPixels, is_one_color};
use crate::desktop::ScreenRect;

/// The widths of a block cursor, in the units of [`ScreenRect`]: one cell of a terminal font from
/// about 8 to 30 points.
const CURSOR_WIDTHS: RangeInclusive<i32> = 4..=20;
/// The heights of a block cursor: one line of a terminal font from about 8 to 30 points.
const CURSOR_HEIGHTS: RangeInclusive<i32> = 10..=40;
/// The width of a block cursor in percent of its height. A cell of a terminal font is about half
/// as wide as it is high. A bar cursor is narrower, and a run of highlighted cells is wider.
const CURSOR_WIDTH_PERCENTS: RangeInclusive<i32> = 30..=75;
/// The lowest contrast of a block cursor to the background, as a contrast ratio of the Web Content
/// Accessibility Guidelines (WCAG): 3:1, the least that they ask for a part of a user interface. A
/// highlight behind text, as in a diff, has less, so that its text stays readable.
const MIN_CURSOR_CONTRAST: f64 = 3.0;
/// The distance between pixels of the background that the search for its color counts.
const BACKGROUND_SAMPLE_STEP: usize = 4;
/// The fewest rows of a block cursor above the letter that it shows. A hollow cursor, which a
/// terminal draws in a pane without the focus, has a top edge of one row.
const MIN_ROWS_ABOVE_LETTER: i32 = 2;
/// The fewest rows of a block cursor below the letter that it shows.
const MIN_ROWS_BELOW_LETTER: i32 = 1;
/// The least share, in percent, of the pixels of the rows of a letter in a block cursor that have
/// the color of the cursor. A letter covers less than half of its cell, and a hollow cursor has
/// that color only on its two sides.
const MIN_CURSOR_PERCENT_AROUND_LETTER: usize = 40;

/// A run of pixels of one color on one row, from `left` to `right`.
#[derive(Debug, Clone, Copy)]
struct Run {
    left: i32,
    right: i32,
    color: PixelColor,
}

/// Runs of the same columns and color on consecutive rows.
#[derive(Debug, Clone, Copy)]
struct Block {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
    color: PixelColor,
}

impl Block {
    fn continues_with(&self, run: &Run) -> bool {
        run.left == self.left && run.right == self.right && is_one_color([self.color, run.color])
    }

    fn rect(&self) -> ScreenRect {
        ScreenRect {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }

    fn has_cursor_shape(&self) -> bool {
        let width = self.right - self.left;
        let height = self.bottom - self.top;
        CURSOR_WIDTHS.contains(&width)
            && CURSOR_HEIGHTS.contains(&height)
            && CURSOR_WIDTH_PERCENTS.contains(&(width * 100 / height))
    }
}

impl ScreenPixels {
    /// The blocks of these pixels that can be the block cursor of a terminal: rectangles of one
    /// color, about as wide as a cell and as high as a line, with another color at the left and
    /// the right of each row, and with the contrast of a cursor to the background, the color of
    /// the most pixels. A block cursor on a letter, which shows the letter in the color of the
    /// background, also counts, and so does a block cursor that a letter beside it touches.
    #[must_use]
    pub fn cursor_blocks(&self) -> Vec<ScreenRect> {
        let background = Luminance::of(self.most_common_color());
        let mut open: Vec<Block> = Vec::new();
        let mut closed = Vec::new();
        for row in self.frame.top..self.frame.bottom {
            let runs = self.cell_runs(row, background);
            let mut is_taken = vec![false; runs.len()];
            let mut next = Vec::with_capacity(runs.len());
            for block in open {
                let continuing = runs
                    .iter()
                    .enumerate()
                    .find(|(index, run)| !is_taken[*index] && block.continues_with(run));
                match continuing {
                    Some((index, _)) => {
                        is_taken[index] = true;
                        next.push(Block {
                            bottom: row + 1,
                            ..block
                        });
                    }
                    None => closed.push(block),
                }
            }
            next.extend(
                runs.iter()
                    .zip(&is_taken)
                    .filter(|(_, is_taken)| !**is_taken)
                    .map(|(run, _)| Block {
                        left: run.left,
                        right: run.right,
                        top: row,
                        bottom: row + 1,
                        color: run.color,
                    }),
            );
            open = next;
        }
        closed.extend(open);
        self.with_joined_cursors(closed)
            .iter()
            .filter(|block| block.has_cursor_shape())
            .map(Block::rect)
            .collect()
    }

    /// Returns `blocks` with the parts of each block cursor that a letter divides joined into one
    /// block: a letter in the cell, which has the color of the background, or a letter beside the
    /// cell that touches it ([`ScreenPixels::cursor_at_letter`]).
    fn with_joined_cursors(&self, blocks: Vec<Block>) -> Vec<Block> {
        let mut by_columns: BTreeMap<(i32, i32), Vec<Block>> = BTreeMap::new();
        for block in blocks {
            by_columns
                .entry((block.left, block.right))
                .or_default()
                .push(block);
        }
        by_columns
            .into_values()
            .flat_map(|mut column| {
                column.sort_by_key(|block| block.top);
                column
                    .into_iter()
                    .fold(Vec::new(), |mut joined: Vec<Block>, block| {
                        match joined
                            .last()
                            .and_then(|above| self.cursor_at_letter(above, &block))
                        {
                            Some(cursor) => *joined.last_mut().expect("a block above") = cursor,
                            None => joined.push(block),
                        }
                        joined
                    })
            })
            .collect()
    }

    /// The block cursor that `above` and `below`, two blocks of one color with the same columns, form
    /// with the rows between them. Each of these rows shows the cell with a letter in it, or the
    /// whole cell with a letter that touches it at one side ([`ScreenPixels::is_cell_row`]). A
    /// letter in the cell leaves at least [`MIN_CURSOR_PERCENT_AROUND_LETTER`] of the rows in the
    /// color of the blocks. `None` for other blocks.
    fn cursor_at_letter(&self, above: &Block, below: &Block) -> Option<Block> {
        let letter_rows = above.bottom..below.top;
        let is_same_cell = above.left == below.left
            && above.right == below.right
            && is_one_color([above.color, below.color])
            && !letter_rows.is_empty()
            && above.bottom - above.top >= MIN_ROWS_ABOVE_LETTER
            && below.bottom - below.top >= MIN_ROWS_BELOW_LETTER;
        if !is_same_cell {
            return None;
        }
        let is_cursor_color = |column: i32, row: i32| is_one_color([above.color, self.color_at(column, row)]);
        let shows_cell = letter_rows.clone().all(|row| self.is_cell_row(above, row));
        let pixels = letter_rows
            .clone()
            .flat_map(|row| (above.left..above.right).map(move |column| (column, row)));
        let (cursor_pixels, all_pixels) = pixels.fold((0_usize, 0_usize), |(cursor, all), (column, row)| {
            (cursor + usize::from(is_cursor_color(column, row)), all + 1)
        });
        let has_room_around_letter =
            cursor_pixels.saturating_mul(100) >= all_pixels.saturating_mul(MIN_CURSOR_PERCENT_AROUND_LETTER);
        (shows_cell && has_room_around_letter).then_some(Block {
            bottom: below.bottom,
            ..*above
        })
    }

    /// Whether `row` shows the cell of `cursor`: both sides of the cell have the color of the cursor,
    /// and the pixels beside the cell have another color. A letter beside the cell can have the
    /// color of the cursor and touch it. Then the row still shows the cell when the whole cell has
    /// that color and the other side is free, because no letter touches both sides.
    fn is_cell_row(&self, cursor: &Block, row: i32) -> bool {
        let is_cursor_color = |column: i32| is_one_color([cursor.color, self.color_at(column, row)]);
        let has_sides = is_cursor_color(cursor.left) && is_cursor_color(cursor.right - 1);
        match [cursor.left - 1, cursor.right].map(is_cursor_color) {
            [false, false] => has_sides,
            [true, true] => false,
            [true, false] | [false, true] => (cursor.left..cursor.right).all(is_cursor_color),
        }
    }

    /// The runs of `row` of one color as wide as a cell, with another color on each side, in a
    /// color with the contrast of a cursor to `background`.
    fn cell_runs(&self, row: i32, background: Luminance) -> Vec<Run> {
        let mut runs = Vec::new();
        let mut left = self.frame.left;
        while left < self.frame.right {
            let color = self.color_at(left, row);
            let mut channels = ChannelRange::EMPTY.with(color);
            let mut right = left + 1;
            while right < self.frame.right {
                channels = channels.with(self.color_at(right, row));
                if !channels.is_one_color() {
                    break;
                }
                right += 1;
            }
            let is_bounded = left > self.frame.left && right < self.frame.right;
            if is_bounded
                && CURSOR_WIDTHS.contains(&(right - left))
                && Luminance::of(color).contrast_to(background) >= MIN_CURSOR_CONTRAST
                && !is_one_color([color, self.color_at(left - 1, row)])
                && !is_one_color([color, self.color_at(right, row)])
            {
                runs.push(Run { left, right, color });
            }
            left = right;
        }
        runs
    }

    /// The color that the most pixels have, the background of a terminal.
    fn most_common_color(&self) -> PixelColor {
        let mut counts: HashMap<PixelColor, usize> = HashMap::new();
        for color in self.colors.iter().step_by(BACKGROUND_SAMPLE_STEP) {
            *counts.entry(*color).or_default() += 1;
        }
        counts
            .into_iter()
            .max_by_key(|(color, count)| (*count, color.channels()))
            .map_or(
                PixelColor {
                    red: 0,
                    green: 0,
                    blue: 0,
                },
                |(color, _)| color,
            )
    }
}

/// The relative luminance of a color, from 0 for black to 1 for white, as WCAG defines it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Luminance(f64);

impl Luminance {
    fn of(color: PixelColor) -> Self {
        let [red, green, blue] = color.channels().map(linear_channel);
        Self(0.2126 * red + 0.7152 * green + 0.0722 * blue)
    }

    /// The contrast ratio of WCAG between this luminance and `other`, from 1 to 21.
    fn contrast_to(self, other: Self) -> f64 {
        let (lighter, darker) = if self.0 >= other.0 {
            (self.0, other.0)
        } else {
            (other.0, self.0)
        };
        (lighter + 0.05) / (darker + 0.05)
    }
}

/// The linear light of an sRGB channel, from 0 to 1.
fn linear_channel(channel: u8) -> f64 {
    let value = f64::from(channel) / 255.0;
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}
