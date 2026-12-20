use super::{Buffer, ClipError};
use std::io::{self, Cursor};
use windows::{
    Win32::{
        Foundation::HGLOBAL,
        System::{
            Com::{
                DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
            },
            Ole::{CF_DIB, DROPEFFECT_COPY},
        },
        UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHDoDragDrop},
    },
    core::HSTRING,
};

fn attach_bitmap(data: &IDataObject, path: &str) -> Option<()> {
    let reader = image::ImageReader::open(path).ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if u64::from(width) * u64::from(height) > 64_000_000 {
        return None;
    }
    let rgb = image::open(path).ok()?.into_rgb8();
    let mut bmp = Cursor::new(Vec::new());
    rgb.write_to(&mut bmp, image::ImageFormat::Bmp).ok()?;
    let buffer = Buffer::new(bmp.get_ref().get(14..)?).ok()?;
    let format = FORMATETC {
        cfFormat: CF_DIB.0,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    };
    let medium = STGMEDIUM {
        tymed: format.tymed,
        u: STGMEDIUM_0 {
            hGlobal: HGLOBAL(buffer.0),
        },
        ..Default::default()
    };
    unsafe { data.SetData(&format, &medium, true) }.ok()?;
    // On success the shell owns the HGLOBAL and will release it.
    std::mem::forget(buffer);
    Some(())
}

/// Drag a previously exported PNG. The shell's own IDataObject offers a
/// file drop and an optional CF_DIB fallback. The caller retains the file
/// for asynchronous readers after SHDoDragDrop's nested message loop exits.
pub fn drag_file(path: &str) -> Result<(), ClipError> {
    let error = |e| ClipError::Other(io::Error::other(e));
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).map_err(error)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).map_err(error)?;
        let _ = attach_bitmap(&data, path);
        SHDoDragDrop(None, &data, None, DROPEFFECT_COPY).map_err(error)?;
    }
    Ok(())
}
