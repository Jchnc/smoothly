//! What is written in a picture: words, and codes made for cameras.
use crate::image::Pixels;
use windows::core::*;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// Smaller pictures are read at twice their size.
const SMALL: u32 = 1400;

/// The words in it, line by line. Takes its time, and never leaves the computer.
pub fn words(p: &Pixels) -> Result<String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let most = OcrEngine::MaxImageDimension()?;
    let large = (p.w.max(p.h) < SMALL).then(|| p.doubled());
    let p = large.as_ref().unwrap_or(p);
    let small = (p.w.max(p.h) > most).then(|| p.shrink(p.w * most / p.w.max(p.h), p.h * most / p.w.max(p.h)));
    let p = small.as_ref().unwrap_or(p);
    let writer = DataWriter::new()?;
    writer.WriteBytes(&p.bgra)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, p.w as i32, p.h as i32)?;
    let found = engine.RecognizeAsync(&bitmap)?.join()?;
    let lines: Vec<String> = found.Lines()?.into_iter().filter_map(|l| l.Text().ok()).map(|t| t.to_string()).collect();
    Ok(lines.join("\r\n"))
}

/// What the first QR code in it says.
pub fn code(p: &Pixels) -> Option<String> {
    let grey = |x: usize, y: usize| {
        let i = (y * p.w as usize + x) * 4;
        let c = &p.bgra[i..i + 3];
        ((c[0] as u32 * 29 + c[1] as u32 * 150 + c[2] as u32 * 77) >> 8) as u8
    };
    let mut seen = rqrr::PreparedImage::prepare_from_greyscale(p.w as usize, p.h as usize, grey);
    seen.detect_grids().into_iter().find_map(|g| g.decode().ok()).map(|(_, text)| text).filter(|t| !t.is_empty())
}

/// A QR code, row after row. True is dark.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Code {
    pub size: usize,
    pub dark: Vec<bool>,
}
/// Not there: it is too much for one.
pub fn encode(text: &str) -> Option<Code> {
    let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let n = q.size();
    Some(Code { size: n as usize, dark: (0..n).flat_map(|y| (0..n).map(move |x| (x, y))).map(|(x, y)| q.get_module(x, y)).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_code_that_was_made_can_be_read_again() {
        let c = encode("https://example.com/menú").unwrap();
        // As a camera likes it: six pixels for each, and a white edge.
        let n = (c.size as u32 + 8) * 6;
        let dark = |x: u32, y: u32| {
            let (x, y) = ((x / 6) as i32 - 4, (y / 6) as i32 - 4);
            let on = 0..c.size as i32;
            on.contains(&x) && on.contains(&y) && c.dark[y as usize * c.size + x as usize]
        };
        let bgra = (0..n).flat_map(|y| (0..n).map(move |x| (x, y))).flat_map(|(x, y)| if dark(x, y) { [0, 0, 0, 255] } else { [255; 4] }).collect();
        assert_eq!(code(&Pixels { w: n, h: n, bgra }).as_deref(), Some("https://example.com/menú"));
    }
    #[test]
    #[ignore = "needs a language that Windows can read"]
    fn words_are_read_from_a_picture() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let p = crate::image::load(&std::env::var("SMOOTHLY_PICTURE").unwrap(), 0).unwrap();
        println!("{}", words(&p).unwrap());
    }
    #[test]
    fn too_much_for_a_code_is_no_code() {
        assert_eq!(encode(&"x".repeat(5000)), None);
    }
}
