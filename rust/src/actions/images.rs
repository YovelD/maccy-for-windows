//! Single-frame clipboard images. Decode only on demand and cap dimensions
//! before allocating pixel storage, including for QR scans and thumbnails.
use super::{Action, FAILED};
use crate::model::{Clip, Format};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{
    DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, Limits, Luma,
    codecs::{bmp::BmpDecoder, jpeg::JpegEncoder},
    imageops::FilterType,
};
use qrcode::{Color, EcLevel, QrCode, Version, bits::Bits};
use std::io::Cursor;

const INVALID: &str = "Could not decode this image.";
const NO_QR: &str = "No readable QR code found.";
const TOO_LONG: &str = "Choose a shorter, nonempty text for the QR code.";
const MAX_PIXELS: u64 = 64_000_000;
const IMAGE_FORMATS: [Format; 6] = [
    Format::Png,
    Format::Jpeg,
    Format::Tiff,
    Format::Gif,
    Format::DibV5,
    Format::Dib,
];

fn frame(mut decoder: impl ImageDecoder) -> Option<DynamicImage> {
    let (w, h) = decoder.dimensions();
    if !(1..=MAX_PIXELS).contains(&(u64::from(w) * u64::from(h))) {
        return None;
    }
    let mut limits = Limits::default();
    limits.reserve(decoder.total_bytes()).ok()?;
    decoder.set_limits(limits).ok()?;
    DynamicImage::from_decoder(decoder).ok()
}

fn dib(bytes: &[u8]) -> Option<DynamicImage> {
    let word = |offset: usize| {
        Some(u32::from_le_bytes(
            bytes.get(offset..offset + 4)?.try_into().ok()?,
        ))
    };
    let header = word(0)? as usize;
    if !(40..=bytes.len()).contains(&header) {
        return None;
    }
    let compression = word(16)?;
    let mut colors = word(32)? as usize;
    if header == 40 && matches!(compression, 0..=3) && colors == 0 {
        // Most captures are plain BITMAPINFOHEADERs. Avoid copying a large
        // buffer just to prepend a file header.
        return frame(BmpDecoder::new_without_file_header(Cursor::new(bytes)).ok()?);
    }

    // BITMAPV4/V5 store their masks inside the header. Specify bfOffBits
    // explicitly so that the decoder does not skip an extra 12-byte RGB mask.
    let bits = u16::from_le_bytes(bytes[14..16].try_into().ok()?);
    if colors == 0 && bits <= 8 {
        colors = 1 << bits;
    }
    let masks = if header == 40 {
        match compression {
            3 => 12,
            6 => 16,
            _ => 0,
        }
    } else {
        0
    };
    let offset = header
        .checked_add(colors.checked_mul(4)?)?
        .checked_add(masks)?;
    if offset >= bytes.len() {
        return None;
    }
    let size = u32::try_from(bytes.len().checked_add(14)?).ok()?;
    let mut bmp = Vec::with_capacity(size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&size.to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&(14 + offset as u32).to_le_bytes());
    bmp.extend_from_slice(bytes);
    frame(BmpDecoder::new(Cursor::new(bmp)).ok()?)
}

fn decode_bytes(bytes: &[u8]) -> Option<DynamicImage> {
    frame(
        ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?
            .into_decoder()
            .ok()?,
    )
}

/// Return the decoded image and the source representation size for F2.
pub fn decode_with_size(source: &Clip) -> Result<(DynamicImage, usize), &'static str> {
    IMAGE_FORMATS
        .iter()
        .find_map(|format| {
            let data = source.parts.get(format)?;
            let image = match format {
                Format::DibV5 | Format::Dib => dib(data),
                _ => decode_bytes(data),
            }?;
            Some((image, data.len()))
        })
        .ok_or(INVALID)
}

pub fn decode(source: &Clip) -> Result<DynamicImage, &'static str> {
    decode_with_size(source).map(|(image, _)| image)
}

fn encode(image: &DynamicImage, format: ImageFormat) -> Result<Vec<u8>, &'static str> {
    let mut output = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => JpegEncoder::new_with_quality(&mut output, 75).encode_image(image),
        ImageFormat::Bmp => DynamicImage::ImageRgb8(image.to_rgb8()).write_to(&mut output, format),
        ImageFormat::WebP => {
            DynamicImage::ImageRgba8(image.to_rgba8()).write_to(&mut output, format)
        }
        _ => image.write_to(&mut output, format),
    }
    .map_err(|_| FAILED)?;
    Ok(output.into_inner())
}

pub fn thumbnail(source: &Clip) -> Vec<u8> {
    let Ok(mut image) = decode(source) else {
        return Vec::new();
    };
    if image.width().max(image.height()) > 72 {
        image = image.thumbnail(72, 72);
    }
    encode(&image, ImageFormat::Png).unwrap_or_default()
}

pub fn export(source: &Clip, extension: &str) -> Result<Vec<u8>, &'static str> {
    let format = match extension
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::WebP,
        "bmp" => ImageFormat::Bmp,
        _ => return Err(FAILED),
    };
    if format == ImageFormat::Jpeg
        && !source.parts.contains_key(&Format::Png)
        && let Some(data) = source.parts.get(&Format::Jpeg)
        && data.starts_with(&[0xff, 0xd8])
        && decode_bytes(data).is_some()
    {
        // Reuse a compressed Smart Paste result without a second lossy pass.
        return Ok(data.clone());
    }
    encode(&decode(source)?, format)
}

fn image_clip(mut image: DynamicImage, jpeg: bool) -> Result<Clip, &'static str> {
    let mut clip = Clip::default();
    if jpeg {
        let bytes = encode(&image, ImageFormat::Jpeg)?;
        image = decode_bytes(&bytes).ok_or(INVALID)?;
        clip.parts.insert(Format::Jpeg, bytes);
    } else {
        clip.parts
            .insert(Format::Png, encode(&image, ImageFormat::Png)?);
    }
    let mut bmp = encode(&image, ImageFormat::Bmp)?;
    // CF_DIB omits the 14-byte BITMAPFILEHEADER.
    bmp.drain(..14);
    clip.parts.insert(Format::Dib, bmp);
    Ok(clip)
}

fn generate(text: &str) -> Result<DynamicImage, &'static str> {
    if text.is_empty() || text.len() > 2900 {
        return Err(TOO_LONG);
    }
    // Explicit UTF-8 ECI avoids interpreting international text as Latin-1
    // or Shift-JIS when scanned by other readers.
    let code = (1..=40)
        .find_map(|version| {
            let mut bits = Bits::new(Version::Normal(version));
            let header_bits = if version < 10 { 24 } else { 32 };
            if header_bits + text.len() * 8 > bits.max_len(EcLevel::L).ok()? {
                return None;
            }
            bits.push_eci_designator(26).ok()?;
            bits.push_byte_data(text.as_bytes()).ok()?;
            bits.push_terminator(EcLevel::L).ok()?;
            QrCode::with_bits(bits, EcLevel::L).ok()
        })
        .ok_or(TOO_LONG)?;
    let size = code.width();
    let scale = 512 / (size + 8);
    let margin = (512 - size * scale) / 2;
    let pixels = GrayImage::from_fn(512, 512, |x, y| {
        let (x, y) = (x as usize, y as usize);
        let border = margin + size * scale;
        if x < margin || y < margin || x >= border || y >= border {
            return Luma([255]);
        }
        Luma([
            if code[((x - margin) / scale, (y - margin) / scale)] == Color::Dark {
                0
            } else {
                255
            },
        ])
    });
    Ok(DynamicImage::ImageLuma8(pixels))
}

fn read_qr(mut image: DynamicImage) -> Result<String, &'static str> {
    if image.width().max(image.height()) > 2400 {
        image = image.thumbnail(2400, 2400);
    }
    let gray = image.into_luma8();
    let (width, height) = (gray.width() as usize, gray.height() as usize);
    if width.min(height) < 21 {
        return Err(NO_QR);
    }
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
        gray.as_raw()[y * width + x]
    });
    prepared
        .detect_grids()
        .into_iter()
        .filter_map(|grid| grid.decode().ok())
        .map(|(_, text)| text)
        .find(|text| !text.is_empty() && !text.contains('\0'))
        .ok_or(NO_QR)
}

pub(super) fn transform(action: Action, source: &Clip) -> Result<Clip, &'static str> {
    if action == Action::Qr {
        return image_clip(generate(&source.preview_text())?, false);
    }
    let image = decode(source)?;
    match action {
        Action::Image => image_clip(image, false),
        Action::Half => {
            let (w, h) = (image.width().div_ceil(2), image.height().div_ceil(2));
            image_clip(image.resize_exact(w, h, FilterType::Triangle), false)
        }
        Action::Jpeg => image_clip(image, true),
        Action::Scan => Ok(Clip::from_text(&read_qr(image)?)),
        Action::Base64 => Ok(Clip::from_text(
            &STANDARD.encode(encode(&image, ImageFormat::Png)?),
        )),
        _ => Err(FAILED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::apply;

    #[test]
    fn png_and_dib_preserve_unicode_qr() {
        let mut text = Clip::from_text("été 東京");
        text.parts.insert(Format::LocalOnly, vec![0; 4]);
        let mut qr = apply(Action::Qr, &text, "").unwrap();
        assert_eq!(decode(&qr).unwrap().width(), 512);
        assert_eq!(decode_bytes(&thumbnail(&qr)).unwrap().width(), 72);
        assert_eq!(apply(Action::Scan, &qr, "").unwrap(), text);
        qr.parts.remove(&Format::Png);
        assert_eq!(apply(Action::Scan, &qr, "").unwrap(), text);
        assert_eq!(
            decode(&apply(Action::Half, &qr, "").unwrap())
                .unwrap()
                .width(),
            256
        );
        assert_eq!(&export(&qr, ".webp").unwrap()[8..12], b"WEBP");
        assert!(export(&qr, ".jpg").unwrap().starts_with(&[0xff, 0xd8]));
        let jpeg = apply(Action::Jpeg, &qr, "").unwrap();
        assert_eq!(jpeg.parts[&Format::Jpeg], export(&jpeg, "JPEG").unwrap());
        assert_eq!(apply(Action::Ocr, &qr, "été 東京").unwrap(), text);
        let base64 = apply(Action::Base64, &qr, "").unwrap();
        assert_eq!(
            STANDARD.decode(base64.plain_text().unwrap()).unwrap(),
            export(&qr, "png").unwrap()
        );
    }

    #[test]
    fn malformed_or_oversized_images() {
        let mut clip = Clip::default();
        for header in [40, 108, 124, u32::MAX] {
            let mut data = vec![0; 128];
            data[..4].copy_from_slice(&header.to_le_bytes());
            data[4..8].copy_from_slice(&65535u32.to_le_bytes());
            data[8..12].copy_from_slice(&65535u32.to_le_bytes());
            data[12..14].copy_from_slice(&1u16.to_le_bytes());
            data[14..16].copy_from_slice(&32u16.to_le_bytes());
            clip.parts.insert(Format::DibV5, data);
            assert!(decode(&clip).is_err());
        }
        assert!(generate("").is_err());
        assert!(generate(&"é".repeat(1451)).is_err());
        assert!(read_qr(DynamicImage::new_luma8(1, 1)).is_err());
    }
}
