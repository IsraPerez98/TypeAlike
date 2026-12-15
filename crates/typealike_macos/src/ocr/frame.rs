//! The frames between TypeAlike and its OCR helper process: a length of 4 bytes (little endian),
//! then that many bytes of payload. TypeAlike sends one image in each request, and the helper sends
//! one answer for each request, after one answer that tells that it is ready.

use std::error::Error;
use std::io::{self, Read, Write};

use objc2_core_foundation::{CGPoint, CGRect, CGSize};

use super::{ErrorCode, RecognizedLine, VisionError};

/// The longest payload of a frame. A capture of a band of a window on a 6K display at full
/// resolution has about 65 MB. A longer length shows a broken stream.
const MAX_PAYLOAD_BYTES: usize = 256 * 1024 * 1024;

/// The bytes of the layout before the pixels of a request: 7 numbers of 4 bytes and 2 of 8 bytes.
const REQUEST_HEADER_BYTES: usize = 7 * 4 + 2 * 8;
const READY_TAG: u8 = 0;
const LINES_TAG: u8 = 1;
const FAILED_TAG: u8 = 2;
const ABSENT: u8 = 0;
const PRESENT: u8 = 1;

/// An answer of the helper.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum HelperAnswer {
    /// The helper warmed up Vision and reads requests now. It tells how many lines the warm-up
    /// recognized, or nothing when the warm-up failed.
    Ready { warm_up_lines: Option<u32> },
    /// The lines that Vision recognized in the image of the request.
    Lines(Vec<RecognizedLine>),
    /// Vision failed to recognize the image of the request.
    Failed(VisionError),
}

/// How the pixels of the image of a request lie in memory, and the points of the screen that the
/// image shows. The fields have the meaning of the functions of `CGImage` with the same names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ImageLayout {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bits_per_component: u32,
    pub(super) bits_per_pixel: u32,
    pub(super) bytes_per_row: u32,
    pub(super) bitmap_info: u32,
    /// The color components of the color space: 1 for gray, 3 for RGB.
    pub(super) components: u32,
    pub(super) points: CGSize,
}

impl ImageLayout {
    /// The bytes of all the rows of the image.
    fn pixel_bytes(&self) -> Option<usize> {
        usize::try_from(u64::from(self.bytes_per_row) * u64::from(self.height)).ok()
    }
}

/// Writes `payload` as one frame to `writer`.
///
/// # Errors
///
/// Fails when the payload is longer than [`MAX_PAYLOAD_BYTES`], or when `writer` fails, for
/// example with [`io::ErrorKind::BrokenPipe`] after the other process ended.
pub(super) fn write_frame(writer: &mut impl Write, payload: &[u8]) -> io::Result<()> {
    let length = u32::try_from(payload.len())
        .ok()
        .filter(|_| payload.len() <= MAX_PAYLOAD_BYTES)
        .ok_or_else(|| invalid("the payload is too long for a frame"))?;
    writer.write_all(&length.to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

/// Reads the payload of the next frame from `reader`, also when it comes in parts.
///
/// # Errors
///
/// Fails with [`io::ErrorKind::UnexpectedEof`] when the stream ends before the end of a frame,
/// and with [`io::ErrorKind::InvalidData`] for a length above [`MAX_PAYLOAD_BYTES`].
pub(super) fn read_frame(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut length = [0; 4];
    reader.read_exact(&mut length)?;
    let length = usize::try_from(u32::from_le_bytes(length))
        .ok()
        .filter(|&length| length <= MAX_PAYLOAD_BYTES)
        .ok_or_else(|| invalid("the frame is too long"))?;
    let mut payload = vec![0; length];
    reader.read_exact(&mut payload)?;
    Ok(payload)
}

/// The payload of a request for the lines of an image with `layout` and `pixels`. Zero bytes fill
/// the pixels up to the rows of the layout, because the data of an image can end without the
/// padding of its last row.
pub(super) fn encode_request(layout: &ImageLayout, pixels: &[u8]) -> Vec<u8> {
    let pixel_bytes = layout.pixel_bytes().unwrap_or(0).max(pixels.len());
    let mut payload = Vec::with_capacity(REQUEST_HEADER_BYTES + pixel_bytes);
    for value in [
        layout.width,
        layout.height,
        layout.bits_per_component,
        layout.bits_per_pixel,
        layout.bytes_per_row,
        layout.bitmap_info,
        layout.components,
    ] {
        payload.extend(value.to_le_bytes());
    }
    payload.extend(layout.points.width.to_le_bytes());
    payload.extend(layout.points.height.to_le_bytes());
    payload.extend(pixels);
    payload.resize(REQUEST_HEADER_BYTES + pixel_bytes, 0);
    payload
}

/// The layout and the pixels of the image of a request.
///
/// # Errors
///
/// Fails with [`io::ErrorKind::InvalidData`] when the payload is too short for its layout.
pub(super) fn decode_request(payload: &[u8]) -> io::Result<(ImageLayout, &[u8])> {
    let mut fields = Fields(payload);
    let layout = ImageLayout {
        width: fields.u32()?,
        height: fields.u32()?,
        bits_per_component: fields.u32()?,
        bits_per_pixel: fields.u32()?,
        bytes_per_row: fields.u32()?,
        bitmap_info: fields.u32()?,
        components: fields.u32()?,
        points: CGSize::new(fields.f64()?, fields.f64()?),
    };
    let needed = layout
        .pixel_bytes()
        .ok_or_else(|| invalid("the image is too large"))?;
    if fields.0.len() < needed {
        return Err(invalid("the request has fewer pixels than its layout"));
    }
    Ok((layout, fields.0))
}

/// The payload of `answer`.
pub(super) fn encode_answer(answer: &HelperAnswer) -> Vec<u8> {
    let mut payload = Vec::new();
    match answer {
        HelperAnswer::Ready { warm_up_lines } => {
            payload.push(READY_TAG);
            push_optional(&mut payload, warm_up_lines.as_ref(), |payload, lines| {
                payload.extend(lines.to_le_bytes());
            });
        }
        HelperAnswer::Lines(lines) => {
            payload.push(LINES_TAG);
            push_length(&mut payload, lines.len());
            for line in lines {
                for value in [
                    line.frame.origin.x,
                    line.frame.origin.y,
                    line.frame.size.width,
                    line.frame.size.height,
                ] {
                    payload.extend(value.to_le_bytes());
                }
                payload.extend(line.confidence.to_le_bytes());
                push_text(&mut payload, &line.text);
            }
        }
        HelperAnswer::Failed(error) => {
            payload.push(FAILED_TAG);
            push_error_code(&mut payload, &error.top);
            push_optional(&mut payload, error.underlying.as_ref(), push_error_code);
        }
    }
    payload
}

/// The answer in `payload`.
///
/// # Errors
///
/// Fails with [`io::ErrorKind::InvalidData`] when the payload holds no valid answer.
pub(super) fn decode_answer(payload: &[u8]) -> io::Result<HelperAnswer> {
    let mut fields = Fields(payload);
    let answer = match fields.u8()? {
        READY_TAG => HelperAnswer::Ready {
            warm_up_lines: fields.optional(Fields::u32)?,
        },
        LINES_TAG => {
            let count = fields.u32()?;
            HelperAnswer::Lines((0..count).map(|_| fields.line()).collect::<io::Result<_>>()?)
        }
        FAILED_TAG => HelperAnswer::Failed(VisionError {
            top: fields.error_code()?,
            underlying: fields.optional(Fields::error_code)?,
        }),
        _ => return Err(invalid("the answer has an unknown kind")),
    };
    if !fields.0.is_empty() {
        return Err(invalid("the answer has bytes after its end"));
    }
    Ok(answer)
}

fn push_optional<T>(payload: &mut Vec<u8>, value: Option<&T>, push: impl FnOnce(&mut Vec<u8>, &T)) {
    match value {
        Some(value) => {
            payload.push(PRESENT);
            push(payload, value);
        }
        None => payload.push(ABSENT),
    }
}

/// Pushes `length` as 4 bytes. A payload above [`MAX_PAYLOAD_BYTES`] fails to write anyway, so a
/// longer length saturates.
fn push_length(payload: &mut Vec<u8>, length: usize) {
    payload.extend(u32::try_from(length).unwrap_or(u32::MAX).to_le_bytes());
}

fn push_text(payload: &mut Vec<u8>, text: &str) {
    push_length(payload, text.len());
    payload.extend(text.as_bytes());
}

fn push_error_code(payload: &mut Vec<u8>, error: &ErrorCode) {
    push_text(payload, &error.domain);
    payload.extend(i64::try_from(error.code).unwrap_or(i64::MIN).to_le_bytes());
}

/// The fields of a payload that a decoder did not read yet.
struct Fields<'payload>(&'payload [u8]);

impl<'payload> Fields<'payload> {
    fn bytes(&mut self, count: usize) -> io::Result<&'payload [u8]> {
        if self.0.len() < count {
            return Err(invalid("the payload ends inside a field"));
        }
        let (field, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(field)
    }

    fn array<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut array = [0; N];
        array.copy_from_slice(self.bytes(N)?);
        Ok(array)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    fn u32(&mut self) -> io::Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn f32(&mut self) -> io::Result<f32> {
        self.array().map(f32::from_le_bytes)
    }

    fn f64(&mut self) -> io::Result<f64> {
        self.array().map(f64::from_le_bytes)
    }

    fn text(&mut self) -> io::Result<String> {
        let length = usize::try_from(self.u32()?).map_err(invalid)?;
        String::from_utf8(self.bytes(length)?.to_vec()).map_err(invalid)
    }

    fn optional<T>(&mut self, read: impl FnOnce(&mut Self) -> io::Result<T>) -> io::Result<Option<T>> {
        match self.u8()? {
            ABSENT => Ok(None),
            PRESENT => read(self).map(Some),
            _ => Err(invalid("the payload has an unknown mark of an optional field")),
        }
    }

    fn error_code(&mut self) -> io::Result<ErrorCode> {
        let domain = self.text()?;
        let code = isize::try_from(i64::from_le_bytes(self.array()?)).map_err(invalid)?;
        Ok(ErrorCode { domain, code })
    }

    fn line(&mut self) -> io::Result<RecognizedLine> {
        let frame = CGRect::new(
            CGPoint::new(self.f64()?, self.f64()?),
            CGSize::new(self.f64()?, self.f64()?),
        );
        let confidence = self.f32()?;
        Ok(RecognizedLine {
            text: self.text()?,
            frame,
            confidence,
        })
    }
}

fn invalid(reason: impl Into<Box<dyn Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// A reader that gives at most one byte for each read, as a pipe can.
    struct ByteByByte(Cursor<Vec<u8>>);

    impl Read for ByteByByte {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let end = buffer.len().min(1);
            self.0.read(&mut buffer[..end])
        }
    }

    fn framed(payload: &[u8]) -> Vec<u8> {
        let mut stream = Vec::new();
        write_frame(&mut stream, payload).expect("a vector takes each frame");
        stream
    }

    fn layout() -> ImageLayout {
        ImageLayout {
            width: 2,
            height: 2,
            bits_per_component: 8,
            bits_per_pixel: 8,
            bytes_per_row: 3,
            bitmap_info: 0,
            components: 1,
            points: CGSize::new(1.0, 1.5),
        }
    }

    fn error_code(domain: &str, code: isize) -> ErrorCode {
        ErrorCode {
            domain: domain.to_owned(),
            code,
        }
    }

    #[test]
    fn frames_that_come_one_byte_at_a_time_keep_their_payloads() {
        let stream = [framed(b"first"), framed(b""), framed(&[0, 255, 7])].concat();
        let mut reader = ByteByByte(Cursor::new(stream));

        let payloads = [
            read_frame(&mut reader).ok(),
            read_frame(&mut reader).ok(),
            read_frame(&mut reader).ok(),
        ];

        assert_eq!(
            payloads,
            [Some(b"first".to_vec()), Some(Vec::new()), Some(vec![0, 255, 7])]
        );
    }

    #[test]
    fn stream_that_ends_inside_a_frame_fails_as_an_unexpected_end() {
        let stream = framed(b"cut short");
        let cuts = [&stream[..2], &stream[..7], &[][..]];

        let errors = cuts.map(|cut| read_frame(&mut Cursor::new(cut)).err().map(|error| error.kind()));

        assert_eq!(errors, [Some(io::ErrorKind::UnexpectedEof); 3]);
    }

    #[test]
    fn frame_longer_than_the_limit_fails_without_its_payload() {
        let mut stream = Cursor::new(u32::MAX.to_le_bytes().to_vec());

        let error = read_frame(&mut stream).map_err(|error| error.kind());

        assert_eq!(error, Err(io::ErrorKind::InvalidData));
    }

    #[test]
    fn frame_to_a_pipe_without_a_reader_fails_as_a_broken_pipe() {
        let (reader, mut writer) = io::pipe().expect("the system gives a pipe");
        drop(reader);

        let error = write_frame(&mut writer, b"nobody reads this").map_err(|error| error.kind());

        assert_eq!(error, Err(io::ErrorKind::BrokenPipe));
    }

    #[test]
    fn request_keeps_its_layout_and_its_pixels() {
        let pixels = [1, 2, 0, 3, 4, 0];
        let payload = encode_request(&layout(), &pixels);

        let request = decode_request(&payload).map(|(layout, pixels)| (layout, pixels.to_vec()));

        assert_eq!(request.ok(), Some((layout(), pixels.to_vec())));
    }

    #[test]
    fn request_fills_the_padding_of_a_short_last_row() {
        let payload = encode_request(&layout(), &[1, 2, 0, 3, 4]);

        let pixels = decode_request(&payload).map(|(_, pixels)| pixels.to_vec());

        assert_eq!(pixels.ok(), Some(vec![1, 2, 0, 3, 4, 0]));
    }

    #[test]
    fn request_with_fewer_pixels_than_its_layout_fails() {
        let payload = encode_request(&layout(), &[1, 2, 0, 3, 4, 0]);

        let error = decode_request(&payload[..payload.len() - 2]).map_err(|error| error.kind());

        assert_eq!(error.err(), Some(io::ErrorKind::InvalidData));
    }

    #[test]
    fn answers_keep_their_content() {
        let answers = [
            HelperAnswer::Ready {
                warm_up_lines: Some(1),
            },
            HelperAnswer::Ready { warm_up_lines: None },
            HelperAnswer::Lines(vec![RecognizedLine {
                text: "Señal de prueba".to_owned(),
                frame: CGRect::new(CGPoint::new(1.5, 2.0), CGSize::new(300.0, 18.25)),
                confidence: 0.5,
            }]),
            HelperAnswer::Lines(Vec::new()),
            HelperAnswer::Failed(VisionError {
                top: error_code("com.example.vision", 9),
                underlying: Some(error_code("com.example.engine", -1)),
            }),
            HelperAnswer::Failed(VisionError {
                top: error_code("com.example.vision", 3),
                underlying: None,
            }),
        ];

        let decoded = answers
            .each_ref()
            .map(|answer| decode_answer(&encode_answer(answer)).ok());

        assert_eq!(decoded, answers.map(Some));
    }

    #[test]
    fn broken_answers_fail() {
        let lines = encode_answer(&HelperAnswer::Lines(vec![RecognizedLine {
            text: "text".to_owned(),
            frame: CGRect::ZERO,
            confidence: 1.0,
        }]));
        let broken = [
            vec![9],
            Vec::new(),
            lines[..lines.len() - 1].to_vec(),
            [&lines[..], &[0]].concat(),
            vec![READY_TAG, 7],
        ];

        let errors = broken.map(|payload| decode_answer(&payload).map_err(|error| error.kind()).err());

        assert_eq!(errors, [Some(io::ErrorKind::InvalidData); 5]);
    }
}
