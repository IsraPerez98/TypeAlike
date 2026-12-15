//! The OCR helper process. TypeAlike starts its own program with [`OCR_HELPER_FLAG`], and that
//! process runs Vision for it: it warms up Vision, tells that it is ready, then answers each
//! request of its standard input with the lines of the image of the request, on its standard
//! output ([`super::frame`]). A recognition that hangs or a Vision that keeps failing then ends
//! with the process, which TypeAlike can kill and start again.

use std::io::{self, BufWriter, Write};
use std::process;
use std::ptr;
use std::sync::mpsc;
use std::thread;

use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFData, CFRetained, CGSize};
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage};

use super::frame::{self, HelperAnswer, ImageLayout};
use super::{recognize, warm_up_image};

/// The command line flag that starts the program as the OCR helper process.
pub const OCR_HELPER_FLAG: &str = "--ocr-helper";
const GRAY_COMPONENTS: u32 = 1;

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
    let mut answers = BufWriter::new(io::stdout().lock());
    let warm_up_lines = warm_up();
    write_answer(&mut answers, &HelperAnswer::Ready { warm_up_lines })?;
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

/// Recognizes the warm-up image, so that Vision loads its model. Gives the count of its lines, or
/// nothing when it failed.
fn warm_up() -> Option<u32> {
    let lines = autoreleasepool(|_| warm_up_image().and_then(|image| recognize(&image, CGSize::ZERO).ok()))?;
    Some(u32::try_from(lines.len()).unwrap_or(u32::MAX))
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
