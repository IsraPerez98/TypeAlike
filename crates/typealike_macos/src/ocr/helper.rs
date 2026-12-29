//! The OCR helper process. TypeAlike starts its own program with [`OCR_HELPER_FLAG`], and that
//! process runs Vision for it: it warms up Vision, tells that it is ready, then answers each
//! request of its standard input with the lines of the image of the request, on its standard
//! output ([`super::frame`]). A recognition that hangs or a Vision that keeps failing then ends
//! with the process, which TypeAlike can kill and start again.

use std::env;
use std::io::{self, BufWriter, Write};
use std::process::{self, Child, Command, Stdio};
use std::ptr;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSAttributedStringNSStringDrawing, NSColor, NSFont, NSGraphicsContext};
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace,
    CGContext, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
};
use objc2_foundation::NSAttributedString;

use super::frame::{self, HelperAnswer, ImageLayout};
use super::recovery::HUNG_LIMIT;
use super::{recognize, to_pixels, warm_up_image};
use crate::overlay::attributed;

/// The command line flag that starts the program as the OCR helper process.
pub const OCR_HELPER_FLAG: &str = "--ocr-helper";
/// The flag after [`OCR_HELPER_FLAG`] that starts a process that only compiles the models of the
/// [`OTHER_SCRIPT_WORDS`].
const OTHER_SCRIPTS_FLAG: &str = "--other-scripts";
const GRAY_COMPONENTS: u32 = 1;
/// The least time of a first recognition that had to compile its models. With the compiled models
/// on the disk it takes 0.1 to 0.9 s, and more than 20 s without them.
const COMPILE_TIME: Duration = Duration::from_secs(5);
/// A word in each script whose model Vision compiles apart from the model of the Latin script. A
/// capture with much text can have a line that Vision takes for one of these scripts.
const OTHER_SCRIPT_WORDS: [&str; 2] = ["سلام", "नमस्ते"];
const OTHER_SCRIPTS_IMAGE: CGSize = CGSize::new(120.0, 60.0);
const DRAWN_FONT_POINTS: f64 = 16.0;

/// Runs the OCR helper process until TypeAlike closes its standard input, also while a
/// recognition hangs. Call it at the start of `main`, before any other setup, when the program
/// started with [`OCR_HELPER_FLAG`]. Its standard output carries only frames.
///
/// # Errors
///
/// Fails when the standard output fails, when a request is not valid, or when the thread that
/// reads the requests does not start.
pub fn run_ocr_helper() -> io::Result<()> {
    run_at_utility_priority();
    let requests = read_requests_in_background()?;
    if env::args_os()
        .nth(2)
        .is_some_and(|flag| flag == OTHER_SCRIPTS_FLAG)
    {
        return compile_other_scripts();
    }
    let mut answers = BufWriter::new(io::stdout().lock());
    let started = Instant::now();
    let warm_up_lines = recognized_lines(warm_up_image);
    let is_compile = started.elapsed() >= COMPILE_TIME;
    write_answer(&mut answers, &HelperAnswer::Ready { warm_up_lines })?;
    let _compile = is_compile.then(start_compile_of_other_scripts);
    for payload in requests {
        let answer = autoreleasepool(|_| answer_request(&payload))?;
        write_answer(&mut answers, &answer)?;
    }
    Ok(())
}

/// Gives the helper the priority of the thread of the screen reads of TypeAlike, so that its
/// recognitions do not slow down the app in front.
fn run_at_utility_priority() {
    // SAFETY: plain call that changes the quality of service of the calling thread.
    let result = unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
    if result != 0 {
        tracing::debug!(result, "failed to lower the priority of the OCR helper");
    }
}

/// Reads the requests of the standard input on a thread of their own. When the input ends, the
/// thread ends the process, because then TypeAlike quit or gave up on the helper.
fn read_requests_in_background() -> io::Result<mpsc::Receiver<Vec<u8>>> {
    let (sender, requests) = mpsc::channel();
    thread::Builder::new()
        .name("OCR requests".to_owned())
        .spawn(move || {
            let mut input = io::stdin().lock();
            while let Ok(payload) = frame::read_frame(&mut input) {
                if sender.send(payload).is_err() {
                    return;
                }
            }
            process::exit(0);
        })?;
    Ok(requests)
}

/// Starts a process of this program that compiles the models of the other scripts, so that the
/// reads of this process do not wait for them. Keep the process until this process ends: then its
/// standard input closes, and it ends too ([`read_requests_in_background`]). When it does not
/// start, macOS compiles the models at the first read that needs them.
fn start_compile_of_other_scripts() -> io::Result<Child> {
    Command::new(env::current_exe()?)
        .args([OCR_HELPER_FLAG, OTHER_SCRIPTS_FLAG])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
}

/// Recognizes the image of the other scripts, so that macOS compiles their models and keeps them on
/// the disk for the helper. The process ends after [`HUNG_LIMIT`] when Vision hangs.
fn compile_other_scripts() -> io::Result<()> {
    thread::Builder::new()
        .name("Compile limit".to_owned())
        .spawn(|| {
            thread::sleep(HUNG_LIMIT);
            process::exit(1);
        })?;
    recognized_lines(other_scripts_image);
    Ok(())
}

/// The count of the lines that Vision recognizes in the image of `make_image`, or nothing when it
/// failed.
fn recognized_lines(make_image: fn() -> Option<CFRetained<CGImage>>) -> Option<u32> {
    let lines = autoreleasepool(|_| recognize(&*make_image()?, CGSize::ZERO).ok())?;
    Some(u32::try_from(lines.len()).unwrap_or(u32::MAX))
}

/// An image with the [`OTHER_SCRIPT_WORDS`], one on each line.
fn other_scripts_image() -> Option<CFRetained<CGImage>> {
    let [first, second] = OTHER_SCRIPT_WORDS;
    let lines = [
        (first, CGPoint::new(10.0, 5.0)),
        (second, CGPoint::new(10.0, 32.0)),
    ];
    drawn_image(OTHER_SCRIPTS_IMAGE, 2.0, &lines)
}

/// Draws `lines` in black on white, each at its top left corner in points, into an image of `points`
/// at `scale` pixels for each point. The image has the layout of a capture of `ScreenCaptureKit`:
/// BGRA, and rows that are a multiple of 64 bytes.
pub(super) fn drawn_image(
    points: CGSize,
    scale: f64,
    lines: &[(&str, CGPoint)],
) -> Option<CFRetained<CGImage>> {
    let width = to_pixels(points.width, scale);
    let rgb = CGColorSpace::new_device_rgb()?;
    // SAFETY: a null pointer lets the context own its pixels.
    let context = unsafe {
        CGBitmapContextCreate(
            ptr::null_mut(),
            width,
            to_pixels(points.height, scale),
            8,
            (width * 4).next_multiple_of(64),
            Some(&rgb),
            CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0,
        )
    }?;
    CGContext::scale_ctm(Some(&context), scale, scale);
    CGContext::set_rgb_fill_color(Some(&context), 1.0, 1.0, 1.0, 1.0);
    CGContext::fill_rect(Some(&context), CGRect::new(CGPoint::ZERO, points));
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&NSGraphicsContext::graphicsContextWithCGContext_flipped(
        &context, false,
    )));
    for &(text, top_left) in lines {
        let line = drawn_line(text);
        let bottom = points.height - top_left.y - line.size().height;
        line.drawAtPoint(CGPoint::new(top_left.x, bottom));
    }
    NSGraphicsContext::restoreGraphicsState_class();
    CGBitmapContextCreateImage(Some(&context))
}

/// `text` as [`drawn_image`] draws it.
pub(super) fn drawn_line(text: &str) -> Retained<NSAttributedString> {
    let font = NSFont::systemFontOfSize(DRAWN_FONT_POINTS);
    attributed(text, &font, &NSColor::blackColor(), None)
}

fn write_answer(answers: &mut impl Write, answer: &HelperAnswer) -> io::Result<()> {
    frame::write_frame(answers, &frame::encode_answer(answer))
}

/// The answer to the request in `payload`.
fn answer_request(payload: &[u8]) -> io::Result<HelperAnswer> {
    let (layout, pixels) = frame::decode_request(payload)?;
    let image = image_of(&layout, pixels)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "the request holds no valid image"))?;
    Ok(match recognize(&image, layout.points) {
        Ok(lines) => HelperAnswer::Lines(lines),
        Err(error) => HelperAnswer::Failed(error),
    })
}

/// The image of `pixels` with `layout`, in the device color space with the components of the
/// layout.
fn image_of(layout: &ImageLayout, pixels: &[u8]) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(pixels);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let color_space = if layout.components == GRAY_COMPONENTS {
        CGColorSpace::new_device_gray()
    } else {
        CGColorSpace::new_device_rgb()
    }?;
    // SAFETY: `frame::decode_request` checked that the pixels hold the rows of the layout, and the
    // decode array can be null.
    unsafe {
        CGImage::new(
            usize::try_from(layout.width).ok()?,
            usize::try_from(layout.height).ok()?,
            usize::try_from(layout.bits_per_component).ok()?,
            usize::try_from(layout.bits_per_pixel).ok()?,
            usize::try_from(layout.bytes_per_row).ok()?,
            Some(&color_space),
            CGBitmapInfo(layout.bitmap_info),
            Some(&provider),
            ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "runs Vision at the Accurate level, which loads its models for seconds"]
    fn image_of_the_other_scripts_gives_their_words() {
        let image = other_scripts_image().expect("the image of the other scripts");

        let texts = recognize(&image, OTHER_SCRIPTS_IMAGE)
            .map(|lines| lines.into_iter().map(|line| line.text).collect::<Vec<_>>());

        assert_eq!(texts, Ok(OTHER_SCRIPT_WORDS.map(str::to_owned).to_vec()));
    }
}
