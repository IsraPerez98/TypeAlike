//! Paints a solid block cursor over in a capture. Vision takes such a block for a part of the text
//! beside it: the frame of the line then holds the block, and sometimes the text gets a "|", a "_"
//! or a "1" for it.

use super::{PixelLayout, PixelRect};

/// The pixels of a capture, row by row, which the cover changes.
pub(super) struct CapturePixels<'a> {
    pub(super) bytes: &'a mut [u8],
    pub(super) layout: PixelLayout,
}

impl CapturePixels<'_> {
    /// Paints `block` with the color at the right of its top row, which no letter reaches, when all
    /// of its pixels have one color. A sample of one pixel for each point can miss the edges of a
    /// block, so the paint also covers up to `edge` columns and rows on each side that have one
    /// color. Returns whether it painted: a block with a letter in it stays.
    pub(super) fn cover_solid_block(&mut self, block: &PixelRect, edge: usize) -> bool {
        if !self.is_one_color(block) {
            return false;
        }
        let area = self.with_edges(block, edge);
        let Some(background) = self.pixel_at(area.right, area.top).map(<[u8]>::to_vec) else {
            return false;
        };
        for row in area.top..area.bottom {
            for column in area.left..area.right {
                let start = self.start_of(column, row);
                self.bytes[start..start + background.len()].copy_from_slice(&background);
            }
        }
        true
    }

    /// `block` with up to `edge` more columns and rows of one color on each side.
    fn with_edges(&self, block: &PixelRect, edge: usize) -> PixelRect {
        let mut area = *block;
        for _ in 0..edge {
            let left = PixelRect {
                left: area.left.saturating_sub(1),
                right: area.left,
                ..*block
            };
            let right = PixelRect {
                left: area.right,
                right: area.right + 1,
                ..*block
            };
            let above = PixelRect {
                top: area.top.saturating_sub(1),
                bottom: area.top,
                ..*block
            };
            let below = PixelRect {
                top: area.bottom,
                bottom: area.bottom + 1,
                ..*block
            };
            if self.is_one_color(&left) {
                area.left = left.left;
            }
            if self.is_one_color(&right) {
                area.right = right.right;
            }
            if self.is_one_color(&above) {
                area.top = above.top;
            }
            if self.is_one_color(&below) {
                area.bottom = below.bottom;
            }
        }
        area
    }

    /// Whether `area` lies in the capture and all of its pixels have one color.
    fn is_one_color(&self, area: &PixelRect) -> bool {
        let first = self.pixel_at(area.left, area.top);
        first.is_some()
            && (area.top..area.bottom)
                .flat_map(|row| (area.left..area.right).map(move |column| (column, row)))
                .all(|(column, row)| self.pixel_at(column, row) == first)
    }

    fn pixel_at(&self, column: usize, row: usize) -> Option<&[u8]> {
        if column >= self.layout.width || row >= self.layout.height {
            return None;
        }
        let start = self.start_of(column, row);
        self.bytes.get(start..start + self.layout.bytes_per_pixel)
    }

    fn start_of(&self, column: usize, row: usize) -> usize {
        row * self.layout.bytes_per_row + column * self.layout.bytes_per_pixel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 12;
    /// A solid block of 4 x 6 pixels after a stroke of a letter, in rows of [`WIDTH`] pixels with
    /// one byte each.
    const SOLID_BLOCK: [&str; 8] = [
        "............",
        "....####....",
        "...#####....",
        "...#####....",
        "...#####....",
        "....####....",
        "....####....",
        "............",
    ];

    /// Covers `block` in `rows`, and returns whether it painted, with the rows after it.
    fn covered(rows: [&str; 8], block: &PixelRect, edge: usize) -> (bool, Vec<String>) {
        let mut bytes = rows.concat().into_bytes();
        let mut pixels = CapturePixels {
            bytes: &mut bytes,
            layout: PixelLayout {
                width: WIDTH,
                height: rows.len(),
                bytes_per_row: WIDTH,
                bytes_per_pixel: 1,
            },
        };
        let is_painted = pixels.cover_solid_block(block, edge);
        let rows = bytes
            .chunks(WIDTH)
            .map(|row| String::from_utf8_lossy(row).into_owned());
        (is_painted, rows.collect())
    }

    #[test]
    fn solid_block_takes_the_color_at_its_right_and_the_letter_beside_it_stays() {
        let block = PixelRect {
            left: 4,
            top: 1,
            right: 8,
            bottom: 7,
        };

        let after = covered(SOLID_BLOCK, &block, 1);

        let expected = [
            "............",
            "............",
            "...#........",
            "...#........",
            "...#........",
            "............",
            "............",
            "............",
        ];
        assert_eq!(after, (true, expected.map(str::to_owned).to_vec()));
    }

    #[test]
    fn edges_that_the_sampled_pixels_miss_are_part_of_the_block() {
        let sampled = PixelRect {
            left: 5,
            top: 2,
            right: 7,
            bottom: 6,
        };
        let rows = SOLID_BLOCK.map(|row| row.replacen("...#####", "....####", 1));

        let (_, after) = covered(rows.each_ref().map(String::as_str), &sampled, 2);

        assert_eq!(after, vec!["............"; 8]);
    }

    #[test]
    fn block_with_a_letter_in_it_stays() {
        let block = PixelRect {
            left: 4,
            top: 1,
            right: 8,
            bottom: 7,
        };
        let mut rows = SOLID_BLOCK;
        rows[4] = "...##..#....";

        let after = covered(rows, &block, 1);

        assert_eq!(after, (false, rows.map(str::to_owned).to_vec()));
    }

    #[test]
    fn block_at_the_right_edge_of_the_capture_stays() {
        let block = PixelRect {
            left: 8,
            top: 1,
            right: 12,
            bottom: 7,
        };
        let rows = ["........####"; 8];

        let after = covered(rows, &block, 1);

        assert_eq!(after, (false, rows.map(str::to_owned).to_vec()));
    }
}
