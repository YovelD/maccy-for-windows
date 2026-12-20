//! Windows logon and opt-in updates for the portable edition. No request is
//! made on initialization. A check only sends the repository and app version.
use std::{
    ffi::c_void,
    io,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        Networking::WinHttp::*,
        System::Registry::*,
    },
    core::w,
};

const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const STARTUP_NAME: *const u16 = w!("Maccy for Windows");

/// Preserve the original registration across a failed settings commit. It
/// may refer to a different portable folder or to the earlier C# executable.
pub(crate) struct StartupValue(Option<(REG_VALUE_TYPE, Vec<u16>)>);

impl StartupValue {
    pub(crate) fn read() -> io::Result<Self> {
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let mut size = 0;
        let mut kind = 0;
        // SAFETY: both names are static strings. Query the byte count first.
        // A concurrent resize causes an error instead of a partial snapshot.
        unsafe {
            let result = RegGetValueW(
                HKEY_CURRENT_USER,
                RUN,
                STARTUP_NAME,
                flags,
                &mut kind,
                null_mut(),
                &mut size,
            );
            if result == ERROR_FILE_NOT_FOUND {
                return Ok(Self(None));
            }
            if result != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(result as i32));
            }
            let mut value = vec![0u16; size.div_ceil(2) as usize];
            let result = RegGetValueW(
                HKEY_CURRENT_USER,
                RUN,
                STARTUP_NAME,
                flags,
                &mut kind,
                value.as_mut_ptr().cast(),
                &mut size,
            );
            if result != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(result as i32));
            }
            value.truncate(size.div_ceil(2) as usize);
            Ok(Self(Some((kind, value))))
        }
    }

    pub(crate) fn write(self) -> io::Result<()> {
        // SAFETY: only the current user's named value is changed. The REG_SZ
        // length includes both quotation marks and the final NUL in bytes.
        let result = unsafe {
            if let Some((kind, command)) = &self.0 {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN,
                    STARTUP_NAME,
                    *kind,
                    command.as_ptr().cast(),
                    std::mem::size_of_val(command.as_slice()) as u32,
                )
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, STARTUP_NAME)
            }
        };
        if result == ERROR_SUCCESS || (self.0.is_none() && result == ERROR_FILE_NOT_FOUND) {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(result as i32))
        }
    }
}

pub fn startup_enabled() -> bool {
    StartupValue::read().is_ok_and(|value| value.0.is_some())
}

fn startup_command(path: &Path) -> Vec<u16> {
    let quote = '"' as u16;
    std::iter::once(quote)
        .chain(path.as_os_str().encode_wide())
        .chain([quote, 0])
        .collect()
}

pub fn set_startup(enabled: bool) -> io::Result<()> {
    let value = if enabled {
        Some((REG_SZ, startup_command(&std::env::current_exe()?)))
    } else {
        None
    };
    StartupValue(value).write()
}

pub const DEFAULT_REPOSITORY: &str = "YovelD/maccy-for-windows";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const FAILED: &str = "Update check failed.";
const NO_RELEASES: &str = "No Windows release found.";
const MAX_BYTES: usize = 4 * 1024 * 1024;

pub fn valid_repository(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    let valid = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
    !owner.is_empty()
        && owner.bytes().all(valid)
        && !name.is_empty()
        && !name.starts_with('.')
        && name.bytes().all(|b| valid(b) || b == b'.')
}

type Version = [u32; 4];

fn version(tag: &str) -> Option<Version> {
    let mut parts = [0; 4];
    let mut count = 0;
    for part in tag.trim_start_matches(['v', 'V']).split('.') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *parts.get_mut(count)? = part.parse::<i32>().ok()? as u32;
        count += 1;
    }
    (count >= 2).then_some(parts)
}

type Update = Option<(String, String)>;

fn search_pages(
    repo: &str,
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<Update, String> {
    let repo = if repo.trim().is_empty() {
        DEFAULT_REPOSITORY
    } else {
        repo.trim()
    };
    if !valid_repository(repo) {
        return Err("Enter the Windows release repository (owner/name).".into());
    }
    let installed = version(VERSION).ok_or(FAILED)?;
    let mut newest: Option<(Version, String)> = None;
    for page in 1u32.. {
        let path = format!("/repos/{repo}/releases?per_page=100&page={page}");
        let bytes = fetch(&path)?;
        if bytes.len() > MAX_BYTES {
            return Err(FAILED.into());
        }
        let releases: Vec<serde_json::Value> =
            serde_json::from_slice(&bytes).map_err(|_| FAILED)?;
        for release in &releases {
            if release["draft"] == true || release["prerelease"] == true {
                continue;
            }
            if !release["assets"].as_array().is_some_and(|assets| {
                assets.iter().any(|a| {
                    a["name"]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case("Maccy-Windows.zip"))
                })
            }) {
                continue;
            }
            let Some(tag) = release["tag_name"].as_str() else {
                continue;
            };
            if let Some(v) = version(tag)
                && newest.as_ref().is_none_or(|(best, _)| v > *best)
            {
                newest = Some((v, tag.to_owned()));
            }
        }
        if releases.len() < 100 {
            break;
        }
    }
    let (v, tag) = newest.ok_or(NO_RELEASES)?;
    if v <= installed {
        return Ok(None);
    }
    let label = format!("{}.{}.{}", v[0], v[1], v[2]);
    // Never launch a URL supplied by the release feed. Both repository and
    // numeric tag have been checked before constructing this GitHub link.
    Ok(Some((
        label,
        format!("https://github.com/{repo}/releases/tag/{tag}"),
    )))
}

struct Internet(*mut c_void);
impl Internet {
    fn new(raw: *mut c_void) -> Result<Self, String> {
        if raw.is_null() {
            Err(FAILED.into())
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        // SAFETY: each successful WinHTTP operation transfers one owned handle.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn check(success: i32) -> Result<(), String> {
    if success == 0 {
        Err(FAILED.into())
    } else {
        Ok(())
    }
}

/// Synchronous operation for a background worker. Uses the system TLS trust
/// store. Cookies, auth challenges and HTTP redirects are disabled.
pub fn latest(repo: &str) -> Result<Update, String> {
    // SAFETY: WinHTTP is in synchronous mode. Handles outlive their children,
    // paths are NUL-terminated, and buffers live through each call.
    unsafe {
        let user_agent: Vec<u16> = format!("Maccy-Windows/{VERSION}")
            .encode_utf16()
            .chain([0])
            .collect();
        let session = Internet::new(WinHttpOpen(
            user_agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        check(WinHttpSetTimeouts(
            session.0, 15_000, 15_000, 15_000, 15_000,
        ))?;
        let connection = Internet::new(WinHttpConnect(
            session.0,
            w!("api.github.com"),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ))?;
        search_pages(repo, |path| {
            let started = Instant::now();
            let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let request = Internet::new(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let disabled = WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_AUTHENTICATION
                | WINHTTP_DISABLE_REDIRECTS;
            check(WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&disabled as *const u32).cast(),
                4,
            ))?;
            check(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
            check(WinHttpReceiveResponse(request.0, null_mut()))?;
            let (mut status, mut size) = (0u32, 4);
            check(WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut size,
                null_mut(),
            ))?;
            if status != 200 {
                return Err(FAILED.into());
            }
            let mut body = Vec::new();
            let mut buffer = [0u8; 16 * 1024];
            loop {
                let mut n = 0;
                check(WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut n,
                ))?;
                if n == 0 {
                    return Ok(body);
                }
                if body.len() + n as usize > MAX_BYTES
                    || started.elapsed() > Duration::from_secs(15)
                {
                    return Err(FAILED.into());
                }
                body.extend_from_slice(&buffer[..n as usize]);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn quoted_unicode_logon_command() {
        let command = startup_command(Path::new(r"C:\My Apps\Ελληνικά\Maccy.exe"));
        assert_eq!(
            String::from_utf16(&command).unwrap(),
            "\"C:\\My Apps\\Ελληνικά\\Maccy.exe\"\0"
        );
    }

    #[test]
    fn updater_rejects_malformed_names_without_requests() {
        for name in [
            "../repo",
            "user",
            "https://github.com/user/repo",
            "user/.",
            "user/repo?#",
            "a/a/b",
            "a/b\0",
        ] {
            assert!(search_pages(name, |_| panic!("unexpected fetch")).is_err());
        }
        assert!(valid_repository("my-company/My.Project_1"));
        for tag in [
            "v-1.0",
            "1.2/redirect",
            "v2.0.0-rc",
            "1.2.3.4.5",
            "mac",
            "2",
        ] {
            assert!(version(tag).is_none());
        }
    }

    #[test]
    fn only_newer_portable_stable_releases() {
        let fixture =
            |tag: &str| json!({"tag_name": tag, "assets": [{"name": "Maccy-Windows.zip"}]});
        let mut first = vec![fixture("v8.1"); 100];
        first[1] = json!({"tag_name":"v999.0", "assets": [{"name":"Linux.zip"}]});
        first[2] = fixture("v999.0");
        first[2]["prerelease"] = true.into();
        first[3] = fixture("v999.0");
        first[3]["draft"] = true.into();
        let mut requests = Vec::new();
        let available = search_pages("fixture/windows", |path| {
            requests.push(path.to_owned());
            match requests.len() {
                1 => Ok(serde_json::to_vec(&first).unwrap()),
                2 => Ok(serde_json::to_vec(&[fixture("V9.0.0")]).unwrap()),
                _ => panic!(),
            }
        })
        .unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[1],
            "/repos/fixture/windows/releases?per_page=100&page=2"
        );
        assert_eq!(
            available,
            Some((
                "9.0.0".into(),
                "https://github.com/fixture/windows/releases/tag/V9.0.0".into()
            ))
        );
        assert_eq!(
            search_pages("", |path| {
                assert!(path.contains(DEFAULT_REPOSITORY));
                Ok(serde_json::to_vec(&[fixture(VERSION)]).unwrap())
            })
            .unwrap(),
            None
        );
        assert_eq!(
            search_pages(DEFAULT_REPOSITORY, |_| Ok(b"[]".to_vec())),
            Err(NO_RELEASES.into())
        );
        assert!(search_pages(DEFAULT_REPOSITORY, |_| Ok(vec![0; MAX_BYTES + 1])).is_err());
    }
}
