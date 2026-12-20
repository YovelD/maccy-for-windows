//! The picker borrows each icon for one DrawIconEx call. The cache owns the
//! handles and drops them on eviction, including when a profile is closed.
use super::*;
use std::{path::Path, time::Instant};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

const CAPACITY: usize = 256;
const RETRY: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct SourceIcons {
    entries: HashMap<(String, i32), (Icon, Instant)>,
}

impl SourceIcons {
    pub fn get(&mut self, entry: &Entry, dpi: i32) -> HICON {
        let legacy = entry.source_path.is_empty();
        let key = if legacy {
            &entry.source
        } else {
            &entry.source_path
        };
        if key.is_empty() || key.len() > 32768 * 3 {
            return null_mut();
        }
        // DrawIconEx uses 16 logical units on the scaled picker DC. Cache
        // one native raster per physical size when moving between displays.
        let size = px(16, dpi).max(1);
        let key = (key.to_lowercase(), size);
        if let Some((icon, since)) = self.entries.get(&key)
            && (!icon.0.is_null() || since.elapsed() < RETRY)
        {
            return icon.0;
        }
        let resolved;
        let path = if legacy {
            resolved = process_path(&entry.source);
            resolved.as_deref()
        } else {
            Some(entry.source_path.as_str())
        };
        let icon = path
            .and_then(|path| extract(path, size))
            .unwrap_or(Icon(null_mut()));
        let handle = icon.0;
        if self.entries.len() >= CAPACITY {
            self.entries.clear();
        }
        self.entries.insert(key, (icon, Instant::now()));
        handle
    }
}

// Reject UNC paths, device namespaces and relative paths before any file I/O.
fn drive_root(path: &str) -> Option<[u16; 4]> {
    let [drive, b':', b'\\' | b'/', rest @ ..] = path.as_bytes() else {
        return None;
    };
    if !drive.is_ascii_alphabetic() || rest.is_empty() || rest.contains(&0) || rest.contains(&b':')
    {
        return None;
    }
    Some([*drive as u16, b':' as u16, b'\\' as u16, 0])
}

fn extract(path: &str, size: i32) -> Option<Icon> {
    const DRIVE_FIXED: u32 = 3;
    let root = drive_root(path)?;
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED || !Path::new(path).is_file() {
        return None;
    }
    let mut icon = Icon(null_mut());
    // The low word selects the exact pixel size for the first output. Let
    // Shell select from the executable's full icon group at that resolution.
    let status = unsafe {
        SHDefExtractIconW(
            wide(path).as_ptr(),
            0,
            0,
            &mut icon.0,
            null_mut(),
            size as u32,
        )
    };
    (status == S_OK && !icon.0.is_null()).then_some(icon)
}

// Earlier histories contain a process name only. Compare UTF-16 names directly
// in the snapshot and open only matching processes, with limited query rights.
fn process_path(source: &str) -> Option<String> {
    if source.contains(['\\', '/', ':', '\0']) {
        return None;
    }
    let name: Vec<_> = source.encode_utf16().collect();
    clipboard::find_process(|pid, file| unsafe {
        let stem = file.rsplitn(2, |&v| v == b'.' as u16).last().unwrap();
        if CompareStringOrdinal(stem, &name, true) == CSTR_EQUAL
            || CompareStringOrdinal(file, &name, true) == CSTR_EQUAL
        {
            clipboard::image_path(pid)
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_absolute_drive_paths_reach_the_filesystem() {
        assert_eq!(drive_root(r"C:\Apps\example.exe"), Some([67, 58, 92, 0]));
        for path in [
            r"\\server\share\tool.exe",
            r"\\?\C:\tool.exe",
            r"C:tool.exe",
            r"\tool.exe",
            r"tool.exe",
            r"C:\tool.exe:stream",
            "C:\\tool.exe\0other",
        ] {
            assert!(drive_root(path).is_none());
        }
    }

    #[test]
    fn misses_are_cached_case_insensitively_and_bounded() {
        let mut cache = SourceIcons::default();
        let mut entry = Entry {
            source_path: r"\\server\test".into(),
            ..Default::default()
        };
        assert!(cache.get(&entry, 96).is_null());
        entry.source_path.make_ascii_uppercase();
        assert!(cache.get(&entry, 96).is_null());
        assert_eq!(cache.entries.len(), 1);
        for i in 0..CAPACITY {
            entry.source_path = format!(r"\\server\{i}");
            assert!(cache.get(&entry, 96).is_null());
            assert!(cache.entries.len() <= CAPACITY);
        }
    }

    #[test]
    fn icon_cache_distinguishes_physical_sizes_across_displays() {
        let mut cache = SourceIcons::default();
        let entry = Entry {
            source_path: r"\\server\test".into(),
            ..Default::default()
        };
        for (dpi, size) in [
            (96, 16),
            (120, 20),
            (144, 24),
            (168, 28),
            (192, 32),
            (96, 16),
        ] {
            assert!(cache.get(&entry, dpi).is_null());
            assert!(
                cache
                    .entries
                    .contains_key(&(entry.source_path.clone(), size))
            );
        }
        assert_eq!(cache.entries.len(), 5);
    }
}
