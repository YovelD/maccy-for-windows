//! DPAPI and publication of immutable clip files and the mutable index.

use super::{Result, invalid};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};
use std::path::Path;
use std::ptr::{null, null_mut};
use uuid::Uuid;
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
    Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
};
use zeroize::{Zeroize, Zeroizing};

// 128 MiB captured data plus room for metadata and framing. Bound input even
// when handed an unrelated or malformed file through a custom profile path.
const MAX_FILE: u64 = 160 * 1024 * 1024;
pub(super) const INDEX: &str = "history-v1.dat";

struct Blob {
    data: CRYPT_INTEGER_BLOB,
    plaintext: bool,
}

impl Blob {
    fn dpapi(input: &[u8], decrypt: bool) -> Result<Self> {
        let src = CRYPT_INTEGER_BLOB {
            cbData: input.len().try_into().map_err(|_| invalid())?,
            pbData: input.as_ptr().cast_mut(),
        };
        let mut data = CRYPT_INTEGER_BLOB::default();
        // SAFETY: src borrows input until the call returns. Both functions
        // read src, allocate a new output buffer, and use current-user scope.
        // Keep entropy empty for interoperability with ProtectedData.
        let ok = unsafe {
            if decrypt {
                CryptUnprotectData(
                    &src,
                    null_mut(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut data,
                )
            } else {
                CryptProtectData(
                    &src,
                    null(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut data,
                )
            }
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if data.pbData.is_null() {
            return Err(invalid());
        }
        Ok(Self {
            data,
            plaintext: decrypt,
        })
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: a successful DPAPI call owns cbData bytes until LocalFree.
        unsafe { std::slice::from_raw_parts_mut(self.data.pbData, self.data.cbData as usize) }
    }
}

impl Drop for Blob {
    fn drop(&mut self) {
        if self.plaintext {
            self.bytes().zeroize();
        }
        // SAFETY: the blob uniquely owns this LocalAlloc allocation.
        unsafe {
            LocalFree(self.data.pbData.cast());
        }
    }
}

pub(super) fn lock(directory: &Path) -> Result<File> {
    File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .share_mode(0)
        .open(directory.join("session.lock"))
}

pub(super) fn read<T>(path: &Path, decode: fn(&[u8]) -> Result<T>) -> Result<T> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    self::decode(file, size, decode)
}

pub(super) fn decode<T>(file: File, size: u64, decode: fn(&[u8]) -> Result<T>) -> Result<T> {
    if size == 0 || size > MAX_FILE {
        return Err(invalid());
    }
    let mut buffer = Vec::with_capacity(size as usize);
    file.take(MAX_FILE + 1).read_to_end(&mut buffer)?;
    if buffer.len() != size as usize {
        return Err(invalid());
    }
    let mut plain = Blob::dpapi(&buffer, true)?;
    drop(buffer);
    decode(plain.bytes())
}

/// Never truncate a previously published file or follow a pre-existing
/// temporary-file symlink. Clean up only a file that this call created.
pub(super) fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .open(path)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    if result.is_err() {
        drop(file);
        let _ = fs::remove_file(path);
    }
    result
}

pub(super) fn write(path: &Path, bytes: Vec<u8>) -> Result<()> {
    let plain = Zeroizing::new(bytes);
    let mut encrypted = Blob::dpapi(&plain, false)?;
    drop(plain);
    if u64::from(encrypted.data.cbData) > MAX_FILE {
        return Err(invalid());
    }
    create(path, encrypted.bytes())
}

pub(super) fn publish(directory: &Path, bytes: Vec<u8>) -> Result<()> {
    let tmp = directory.join(format!("history-{}.tmp", Uuid::new_v4().simple()));
    write(&tmp, bytes)?;
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let from = wide(&tmp);
    let to = wide(&directory.join(INDEX));
    // SAFETY: NUL-terminated paths remain alive for the call. Same-directory
    // rename, never a copy/delete fallback across volumes.
    let ok = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        let err = io::Error::last_os_error();
        let _ = fs::remove_file(tmp);
        return Err(err);
    }
    Ok(())
}
