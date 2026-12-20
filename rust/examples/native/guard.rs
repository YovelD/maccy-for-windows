//! The optional desktop test owns only its synthetic writes. A private
//! station does not need this backup. Never serialize or log a backup.
use super::{check, pump};
use std::{
    io,
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HANDLE as Handle, HGLOBAL},
    System::{
        Com::{STGMEDIUM, STGMEDIUM_0, TYMED_ENHMF, TYMED_GDI, TYMED_HGLOBAL, TYMED_MFPICT},
        Ole::{CLIPBOARD_FORMAT, OleDuplicateData, ReleaseStgMedium},
    },
};
use windows_sys::Win32::{
    Foundation::*,
    System::{DataExchange::*, Memory::*},
};

struct Lock;
impl Lock {
    fn open(owner: HWND) -> io::Result<Self> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while unsafe { OpenClipboard(owner) } == 0 {
            if Instant::now() >= deadline {
                return Err(io::Error::other("Clipboard is busy"));
            }
            pump();
            thread::sleep(Duration::from_millis(10));
        }
        Ok(Self)
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

fn formats(_lock: &Lock) -> io::Result<Vec<u32>> {
    let mut ids = Vec::new();
    let mut current = 0;
    loop {
        unsafe {
            SetLastError(ERROR_SUCCESS);
            current = EnumClipboardFormats(current);
            if current == 0 {
                if GetLastError() != ERROR_SUCCESS {
                    return Err(io::Error::last_os_error());
                }
                return Ok(ids);
            }
        }
        if current > u16::MAX as u32 || ids.contains(&current) {
            return Err(io::Error::other("Cannot enumerate clipboard safely"));
        }
        ids.push(current);
    }
}

struct Item {
    id: u32,
    handle: HANDLE,
}

impl Item {
    fn backup(id: u32) -> io::Result<Self> {
        // Private/owner-display formats are not portable handles. Restoring
        // their bytes cannot reproduce their original owner or destructor.
        if id == 0x80 || (0x200..=0x3ff).contains(&id) {
            return Err(io::Error::other(
                "Unsupported owner-dependent clipboard format. Clipboard untouched.",
            ));
        }
        unsafe {
            let original = GetClipboardData(id);
            if !original.is_null() {
                let handle = OleDuplicateData(
                    Handle(original),
                    CLIPBOARD_FORMAT(id as u16),
                    Default::default(),
                )
                .0;
                if !handle.is_null() {
                    return Ok(Self { id, handle });
                }
            }
        }
        Err(io::Error::other(
            "Could not duplicate all clipboard formats. Clipboard untouched.",
        ))
    }

    fn synthetic(id: u32, bytes: &[u8]) -> io::Result<Self> {
        unsafe {
            let handle = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let item = Self { id, handle };
            let data = GlobalLock(handle);
            if data.is_null() {
                return Err(io::Error::last_os_error());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast(), bytes.len());
            GlobalUnlock(handle);
            Ok(item)
        }
    }

    fn publish(&mut self) -> io::Result<()> {
        if unsafe { SetClipboardData(self.id, self.handle) }.is_null() {
            return Err(io::Error::last_os_error());
        }
        self.handle = null_mut();
        Ok(())
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        if self.handle.is_null() {
            return;
        }
        let kind = match self.id {
            2 | 9 | 0x82 => TYMED_GDI,
            3 | 0x83 => TYMED_MFPICT,
            14 | 0x8e => TYMED_ENHMF,
            _ => TYMED_HGLOBAL,
        };
        let mut medium = STGMEDIUM {
            tymed: kind.0 as u32,
            u: STGMEDIUM_0 {
                hGlobal: HGLOBAL(self.handle),
            },
            ..Default::default()
        };
        unsafe { ReleaseStgMedium(&mut medium) };
    }
}

pub struct Guard {
    owner: HWND,
    initial: HWND,
    generation: u32,
    backup: Vec<Item>,
    dirty: bool,
    shared: bool,
}

impl Guard {
    pub fn new(owner: HWND, shared: bool) -> io::Result<Self> {
        let lock = Lock::open(owner)?;
        let mut backup = Vec::new();
        if shared {
            let ids = formats(&lock)?;
            for id in ids.iter().copied() {
                backup.push(Item::backup(id)?);
            }
            if ids != formats(&lock)? {
                return Err(io::Error::other(
                    "Clipboard formats changed during backup. Clipboard untouched.",
                ));
            }
        }
        Ok(Self {
            owner,
            initial: unsafe { GetClipboardOwner() },
            generation: unsafe { GetClipboardSequenceNumber() },
            backup,
            dirty: false,
            shared,
        })
    }

    pub fn expected(&self) -> io::Result<u32> {
        let generation = unsafe { GetClipboardSequenceNumber() };
        let owner = unsafe { GetClipboardOwner() };
        if self.shared
            && (if self.dirty {
                owner != self.owner
            } else {
                owner != self.initial || generation != self.generation
            })
        {
            return Err(io::Error::other(
                "Another application copied new content. Leaving it in place.",
            ));
        }
        Ok(generation)
    }

    pub fn write(&mut self, values: &[(u32, &[u8])]) -> io::Result<()> {
        let mut payloads = values
            .iter()
            .map(|(id, bytes)| Item::synthetic(*id, bytes))
            .collect::<io::Result<Vec<_>>>()?;
        let _lock = Lock::open(self.owner)?;
        self.expected()?;
        check(unsafe { EmptyClipboard() })?;
        self.dirty = true;
        for item in &mut payloads {
            item.publish()?;
        }
        Ok(())
    }

    pub fn finish(&mut self) -> io::Result<()> {
        if !self.shared || !self.dirty {
            return Ok(());
        }
        let _lock = Lock::open(self.owner)?;
        if unsafe { GetClipboardOwner() } != self.owner {
            self.dirty = false;
            return Err(io::Error::other(
                "Another application copied new content. Leaving it in place.",
            ));
        }
        check(unsafe { EmptyClipboard() })?;
        // Continue restoring other formats on an individual failure.
        self.dirty = false;
        let mut failed = false;
        for item in &mut self.backup {
            if item.publish().is_err() {
                failed = true;
            }
        }
        if failed {
            return Err(io::Error::other("Clipboard restore incomplete"));
        }
        Ok(())
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
