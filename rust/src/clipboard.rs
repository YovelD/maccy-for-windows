//! Native clipboard boundary. The owner window handles WM_CLIPBOARDUPDATE,
//! retries Busy after a short timer, and never needs to poll for changes.
mod clip;
mod drag;
mod ocr;
mod paste;
mod policy;

pub use drag::drag_file;
pub use ocr::recognize;
pub use paste::{PasteHook, focused_control, foreground, paste};
pub use policy::{matches_app, valid_formats, valid_patterns};

use crate::model::{Clip, Preferences};
use policy::{Key, RESTORED, Reader};
use std::{
    ffi::c_void,
    fmt, io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering},
};
use windows::Win32::{
    Foundation::HWND as Window, UI::WindowsAndMessaging::GetWindowThreadProcessId,
};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HGLOBAL, HWND, INVALID_HANDLE_VALUE},
    System::{DataExchange::*, Diagnostics::ToolHelp::*, Memory::*, Threading::*},
};

#[derive(Debug)]
pub enum ClipError {
    Busy,
    Changed,
    Other(io::Error),
}

impl ClipError {
    fn last() -> Self {
        Self::Other(io::Error::last_os_error())
    }

    fn invalid() -> Self {
        Self::Other(io::ErrorKind::InvalidData.into())
    }
}

impl fmt::Display for ClipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str("The clipboard is busy. Select the item again to retry."),
            Self::Changed => {
                f.write_str("Another app changed the clipboard. Select the item again to retry.")
            }
            Self::Other(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ClipError {}

pub fn window_app(window: HWND) -> (String, String) {
    let mut pid = 0;
    if window.is_null()
        || unsafe { GetWindowThreadProcessId(Window(window), Some(&mut pid)) } == 0
        || pid == 0
    {
        return Default::default();
    }
    if let Some(path) = image_path(pid) {
        return (process_stem(&path), path);
    }
    // A protected process may allow a name lookup but deny access to
    // its executable path. Preserve application exclusions in that case.
    (snapshot_name(pid).unwrap_or_default(), String::new())
}

fn process_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn snapshot_name(pid: u32) -> Option<String> {
    find_process(|candidate, file| {
        (candidate == pid).then(|| process_stem(&String::from_utf16_lossy(file)))
    })
}

pub(crate) fn find_process<T>(mut select: impl FnMut(u32, &[u16]) -> Option<T>) -> Option<T> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let snapshot = OwnedHandle::from_raw_handle(snapshot);
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = Process32FirstW(snapshot.as_raw_handle(), &mut item);
        while found != 0 {
            let file = item.szExeFile.split(|&v| v == 0).next().unwrap();
            if let Some(result) = select(item.th32ProcessID, file) {
                return Some(result);
            }
            found = Process32NextW(snapshot.as_raw_handle(), &mut item);
        }
    }
    None
}

pub(crate) fn image_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let process = OwnedHandle::from_raw_handle(process);
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        if QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len) == 0
        {
            return None;
        }
        String::from_utf16(&path[..len as usize]).ok()
    }
}

#[test]
fn snapshot_fallback_resolves_the_test_executable_without_its_full_path() {
    let exe = std::env::current_exe().unwrap();
    assert_eq!(
        snapshot_name(std::process::id()).as_deref(),
        exe.file_stem().and_then(|s| s.to_str())
    );
}

impl Key<'_> {
    fn id(self) -> Result<u32, ClipError> {
        match self {
            Key::Id(id) => Ok(id),
            Key::Name(name) => {
                let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
                let id = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
                if id == 0 {
                    Err(ClipError::last())
                } else {
                    Ok(id)
                }
            }
        }
    }
}

struct Open;
impl Open {
    fn new(owner: HWND) -> Result<Self, ClipError> {
        if unsafe { OpenClipboard(owner) } == 0 {
            Err(ClipError::Busy)
        } else {
            Ok(Self)
        }
    }

    fn empty(&self) -> Result<(), ClipError> {
        if unsafe { EmptyClipboard() } == 0 {
            Err(ClipError::last())
        } else {
            Ok(())
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

impl Reader for Open {
    fn available(&self, key: Key<'_>) -> Result<bool, ClipError> {
        Ok(unsafe { IsClipboardFormatAvailable(key.id()?) } != 0)
    }

    fn read(&self, key: Key<'_>, limit: usize) -> Option<Vec<u8>> {
        // The clipboard owns this handle while Open is alive. Never free it
        // or let callers retain a pointer beyond the matching GlobalUnlock.
        unsafe {
            let handle = GetClipboardData(key.id().ok()?);
            if handle.is_null() {
                return None;
            }
            let len = GlobalSize(handle);
            if len == 0 || len > limit {
                return None;
            }
            let data = GlobalLock(handle).cast::<u8>();
            if data.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(data, len).to_vec();
            GlobalUnlock(handle);
            Some(bytes)
        }
    }

    fn native_formats(&self) -> Vec<(u32, String)> {
        let mut formats = Vec::new();
        let mut buf = [0u16; 256];
        let mut id = 0;
        loop {
            id = unsafe { EnumClipboardFormats(id) };
            if id == 0 {
                break;
            }
            if id < 0xc000 {
                continue;
            }
            let len = unsafe { GetClipboardFormatNameW(id, buf.as_mut_ptr(), buf.len() as i32) };
            if len > 0 {
                formats.push((id, String::from_utf16_lossy(&buf[..len as usize])));
            }
        }
        formats
    }
}

/// Sequence number after any delayed data was rendered, plus the optional
/// captured content with its process name and full executable path.
pub type Capture = (u32, Option<(Clip, String, String)>);

pub fn capture(owner: HWND, prefs: &Preferences) -> Result<Capture, ClipError> {
    let opened = Open::new(owner)?;
    let (source, path) = window_app(unsafe { GetClipboardOwner() });
    let raw = policy::collect(&opened, &source, prefs, policy::BUDGET)?;
    let generation = sequence();
    // Never hold the desktop clipboard open while parsing markup or applying
    // user patterns. Everything we need now lives in our own buffers.
    drop(opened);
    let clip = raw.and_then(|clip| policy::filter(clip, prefs));
    Ok((generation, clip.map(|c| (c, source, path))))
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

static LAST_WRITER: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static LAST_PUBLISHED: AtomicU32 = AtomicU32::new(0);

fn owns(owner: HWND) -> bool {
    !owner.is_null()
        && unsafe { GetClipboardOwner() } == owner
        && RESTORED
            .id()
            .is_ok_and(|id| unsafe { IsClipboardFormatAvailable(id) != 0 })
}

pub fn is_current(expected: u32) -> bool {
    // Windows may advance the sequence while synthesizing a format at the
    // destination's request, even though no other owner replaced our item.
    sequence() == expected
        || (LAST_PUBLISHED.load(Ordering::Acquire) == expected
            && owns(LAST_WRITER.load(Ordering::Acquire)))
}

pub fn clear(owner: HWND) -> Result<(), ClipError> {
    Open::new(owner)?.empty()
}

/// Only used for outbound HGLOBALs. Until SetClipboardData or IDataObject
/// accepts ownership, every error path releases the allocation.
struct Buffer(HGLOBAL);
impl Buffer {
    fn new(bytes: &[u8]) -> Result<Self, ClipError> {
        if bytes.is_empty() {
            return Err(ClipError::invalid());
        }
        unsafe {
            let handle = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len());
            if handle.is_null() {
                return Err(ClipError::last());
            }
            let buffer = Self(handle);
            let dest = GlobalLock(handle);
            if dest.is_null() {
                return Err(ClipError::last());
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), dest.cast(), bytes.len());
            GlobalUnlock(handle);
            Ok(buffer)
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            GlobalFree(self.0);
        }
    }
}

pub fn restore(
    owner: HWND,
    clip: &Clip,
    plain: bool,
    expected: Option<u32>,
) -> Result<u32, ClipError> {
    if owner.is_null() {
        return Err(ClipError::invalid());
    }
    let opened = Open::new(owner)?;
    if expected.is_some_and(|generation| !is_current(generation)) {
        return Err(ClipError::Changed);
    }
    // Pre-allocate *all* data before EmptyClipboard. A failed allocation
    // must not erase the user's current selection. Publish privacy flags
    // before payloads so even a partial write honors the cloud opt-out.
    let mut buffers = vec![(RESTORED.id()?, Buffer::new(&[1])?)];
    for (key, bytes) in policy::restore_parts(clip, plain)? {
        buffers.push((key.id()?, Buffer::new(bytes)?));
    }
    LAST_WRITER.store(ptr::null_mut(), Ordering::Release);
    opened.empty()?;
    for (id, buffer) in buffers {
        if unsafe { SetClipboardData(id, buffer.0) }.is_null() {
            return Err(ClipError::last());
        }
        std::mem::forget(buffer);
    }
    drop(opened);
    let generation = sequence();
    if !owns(owner) {
        return Err(ClipError::Changed);
    }
    LAST_WRITER.store(owner, Ordering::Release);
    LAST_PUBLISHED.store(generation, Ordering::Release);
    Ok(generation)
}
