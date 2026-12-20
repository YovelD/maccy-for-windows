//! Windows OCR stays local. A missing language pack or unreadable image
//! returns None, allowing the scheduler to retry on a subsequent launch.
use crate::{actions, localization, model::Clip};
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn bitmap(clip: &Clip) -> Option<SoftwareBitmap> {
    let limit = OcrEngine::MaxImageDimension().ok()?;
    let decoded = actions::decode(clip).ok()?;
    let pixels = if decoded.width().max(decoded.height()) > limit {
        decoded.resize(limit, limit, image::imageops::FilterType::Triangle)
    } else {
        decoded
    }
    .into_luma8();
    let writer = DataWriter::new().ok()?;
    writer.WriteBytes(pixels.as_raw()).ok()?;
    let buffer = writer.DetachBuffer().ok()?;
    SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Gray8,
        pixels.width() as i32,
        pixels.height() as i32,
    )
    .ok()
}

fn read(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Option<String> {
    let result = engine.RecognizeAsync(bitmap).ok()?.join().ok()?;
    let lines = result.Lines().ok()?;
    let mut text = String::new();
    for i in 0..lines.Size().ok()? {
        if i != 0 {
            text.push_str("\r\n");
        }
        text.push_str(&lines.GetAt(i).ok()?.Text().ok()?.to_string_lossy());
    }
    Some(text)
}

fn matches_language(tag: &str, detected: Option<&str>) -> bool {
    detected.is_some_and(|lang| {
        tag.eq_ignore_ascii_case(lang)
            || tag
                .split_once('-')
                .is_some_and(|(base, _)| base.eq_ignore_ascii_case(lang))
    })
}

/// Call on a background MTA thread. Automatic retries use only installed
/// recognizers. An empty successful result differs from an unavailable OCR.
pub fn recognize(clip: &Clip) -> Option<String> {
    if !clip.has_image() {
        return None;
    }
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
    let _apartment = Apartment;
    let installed = OcrEngine::AvailableRecognizerLanguages().ok()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| OcrEngine::TryCreateFromLanguage(&installed.GetAt(0)?))
        .ok()?;
    let image = bitmap(clip)?;
    let text = read(&engine, &image)?;
    let count = installed.Size().unwrap_or_default();
    if count > 1 {
        let detected = localization::detect(&text);
        let current = engine
            .RecognizerLanguage()
            .and_then(|l| l.LanguageTag())
            .ok()?
            .to_string_lossy();
        if !matches_language(&current, detected.as_deref()) {
            for i in 0..count {
                let Ok(lang) = installed.GetAt(i) else {
                    continue;
                };
                let Ok(tag) = lang.LanguageTag() else {
                    continue;
                };
                let tag = tag.to_string_lossy();
                if tag == current
                    || (!text.trim().is_empty() && !matches_language(&tag, detected.as_deref()))
                {
                    continue;
                }
                if let Ok(alternate) = OcrEngine::TryCreateFromLanguage(&lang)
                    && let Some(retry) = read(&alternate, &image)
                    && !retry.trim().is_empty()
                {
                    return Some(retry);
                }
            }
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_matching_uses_subtag_boundaries() {
        assert!(matches_language("fr-FR", Some("fr")));
        assert!(matches_language("EN-US", Some("en-us")));
        assert!(!matches_language("fr-FR", Some("f")));
        assert!(!matches_language("en-US", None));
        assert_eq!(recognize(&Clip::from_text("sample")), None);
    }

    #[test]
    #[ignore = "Requires an installed Windows OCR language with a Latin alphabet"]
    fn recognizes_synthetic_image_without_clipboard() {
        use crate::model::Format;
        use std::{io::Cursor, ptr};
        use windows_sys::Win32::Graphics::Gdi::*;

        const TEXT: &str = "Saffron lighthouse";
        const W: usize = 740;
        const H: usize = 96;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W as i32,
                biHeight: -(H as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // Draw the same fixture as Checks/OfficeChecks.cs in an in-memory
        // bitmap. No desktop DC, file, installed Office app or clipboard.
        let pixels: Vec<u8> = unsafe {
            let mut bits = ptr::null_mut();
            let dc = CreateCompatibleDC(ptr::null_mut());
            let dib = CreateDIBSection(
                ptr::null_mut(),
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                ptr::null_mut(),
                0,
            );
            let font = CreateFontW(
                -43,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                windows_sys::w!("Arial"),
            );
            assert!(!dc.is_null() && !dib.is_null() && !font.is_null() && !bits.is_null());
            let old = SelectObject(dc, dib);
            let old_font = SelectObject(dc, font);
            ptr::write_bytes(bits.cast::<u8>(), 255, W * H * 4);
            let words: Vec<_> = TEXT.encode_utf16().collect();
            assert_ne!(TextOutW(dc, 12, 12, words.as_ptr(), words.len() as i32), 0);
            GdiFlush();
            let values = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), W * H)
                .iter()
                .map(|p| p[0])
                .collect();
            SelectObject(dc, old_font);
            SelectObject(dc, old);
            DeleteObject(font);
            DeleteObject(dib);
            DeleteDC(dc);
            values
        };
        let mut png = Cursor::new(Vec::new());
        image::GrayImage::from_raw(W as u32, H as u32, pixels)
            .unwrap()
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let mut clip = Clip::default();
        clip.parts.insert(Format::Png, png.into_inner());
        assert_eq!(recognize(&clip).as_deref(), Some(TEXT));
    }
}
