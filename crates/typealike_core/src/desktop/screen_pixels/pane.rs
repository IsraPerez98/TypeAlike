//! The pane of a terminal in the pixels of a window that does not tell the frame of its panes.

use std::collections::HashMap;

use super::{PixelColor, ScreenPixels};
use crate::desktop::ScreenRect;

/// The least width of a row of a pane, as one in this many of its widest row. The open tab of a
/// panel can have the background of the pane and no edge to it, and it is much narrower.
const MIN_ROW_WIDTH_DIVISOR: i32 = 2;

/// The columns of one row that belong to a pane.
#[derive(Debug, Clone, Copy)]
struct RowSpan {
    left: i32,
    right: i32,
}

impl RowSpan {
    fn width(self) -> i32 {
        self.right - self.left
    }
}

impl ScreenPixels {
    /// The pane that holds `cell`, a cell of a terminal: the frame of the pixels that have the
    /// color of the background around `cell` and that connect to it. A line or another color at
    /// the edge of the pane ends it, and text inside the pane does not. `None` when these pixels
    /// do not show `cell`.
    #[must_use]
    pub fn pane_around(&self, cell: ScreenRect) -> Option<ScreenRect> {
        let line_height = cell.bottom - cell.top;
        let near = ScreenRect {
            left: (cell.left - line_height).max(self.frame.left),
            top: (cell.top - line_height).max(self.frame.top),
            right: (cell.right + line_height).min(self.frame.right),
            bottom: (cell.bottom + line_height).min(self.frame.bottom),
        };
        if !self.shows(cell) || !cell.has_area() {
            return None;
        }
        let beside_cell = [cell.left - 1, cell.right]
            .into_iter()
            .flat_map(|column| (cell.top..cell.bottom).map(move |row| (column, row)));
        let rows = self.connected_rows(beside_cell.collect(), self.most_frequent_color(near)?);
        let row_at = |row: i32| {
            usize::try_from(row - self.frame.top)
                .ok()
                .and_then(|index| *rows.get(index)?)
        };
        let widest = rows.iter().flatten().map(|span| span.width()).max()?;
        let is_pane_row =
            |row: &i32| row_at(*row).is_some_and(|span| span.width() >= widest / MIN_ROW_WIDTH_DIVISOR);
        let top = (self.frame.top..=cell.top).rev().take_while(is_pane_row).last()?;
        let last_row = (cell.top..self.frame.bottom).take_while(is_pane_row).last()?;
        let spans = (top..=last_row).filter_map(row_at);
        Some(ScreenRect {
            left: spans.clone().map(|span| span.left).min()?,
            top,
            right: spans.map(|span| span.right).max()?,
            bottom: last_row + 1,
        })
    }

    /// The color of the most pixels of `area`.
    fn most_frequent_color(&self, area: ScreenRect) -> Option<PixelColor> {
        let mut counts = HashMap::<PixelColor, usize>::new();
        for color in self.pixels_in(area) {
            *counts.entry(color).or_default() += 1;
        }
        counts
            .into_iter()
            .max_by_key(|&(_, count)| count)
            .map(|(color, _)| color)
    }

    /// The columns of each row of these pixels that hold pixels of `color` which connect, side by
    /// side, to a pixel of `color` in `start`, each one a column and a row of the screen.
    fn connected_rows(&self, start: Vec<(i32, i32)>, color: PixelColor) -> Vec<Option<RowSpan>> {
        let frame = self.frame;
        let width = frame.right - frame.left;
        let mut is_open = self
            .colors
            .iter()
            .map(|&pixel| pixel == color)
            .collect::<Vec<_>>();
        let mut rows = vec![None::<RowSpan>; usize::try_from(frame.bottom - frame.top).unwrap_or(0)];
        let mut next = start;
        while let Some((column, row)) = next.pop() {
            let is_inside =
                (frame.left..frame.right).contains(&column) && (frame.top..frame.bottom).contains(&row);
            let index = (row - frame.top) * width + (column - frame.left);
            let Some(pixel) = usize::try_from(index)
                .ok()
                .filter(|_| is_inside)
                .and_then(|index| is_open.get_mut(index))
                .filter(|pixel| **pixel)
            else {
                continue;
            };
            *pixel = false;
            if let Some(span) = usize::try_from(row - frame.top)
                .ok()
                .and_then(|index| rows.get_mut(index))
            {
                let known = span.unwrap_or(RowSpan {
                    left: column,
                    right: column + 1,
                });
                *span = Some(RowSpan {
                    left: known.left.min(column),
                    right: known.right.max(column + 1),
                });
            }
            next.extend([
                (column - 1, row),
                (column + 1, row),
                (column, row - 1),
                (column, row + 1),
            ]);
        }
        rows
    }
}
