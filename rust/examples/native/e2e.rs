//! Launch the actual tray process and CLI. Selection never invokes
//! SendInput. Only our two in-process controls receive WM_PASTE.
use super::{check, guard::Guard, pump, register};
use maccy::{
    clipboard,
    model::{Clip, Format, Preferences},
    storage::History,
};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, Result},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{DataExchange::*, LibraryLoader::*, StationsAndDesktops::*, Threading::*},
        UI::{Controls::EM_SETSEL, WindowsAndMessaging::*},
    },
    w,
};

const PROFILE: &str = "MACCY_HISTORY_DIRECTORY";
const TEXT: &str = "Maccy résumé";
const RTF: &[u8] = b"{\\rtf1\\ansi\\ansicpg1252\\b Maccy\\b0  r\\'e9sum\\'e9}\0";

fn require(condition: bool, error: &'static str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(error))
    }
}

fn wait_until(mut ready: impl FnMut() -> Result<bool>, failure: &'static str) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        pump();
        if ready()? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other(failure));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

struct App {
    process: Child,
    client: PathBuf,
    profile: PathBuf,
    thread: u32,
}

impl App {
    fn start(profile: &Path) -> Result<Self> {
        let exe = env::current_exe()?;
        let base = exe.parent().unwrap().parent().unwrap();
        let client = base.join("maccy-cli.exe");
        require(
            client.is_file() && base.join("Maccy.exe").is_file(),
            "Build the Maccy and maccy-cli binaries first",
        )?;
        let name = exe
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| io::Error::other("Missing test generator name"))?;
        let mut history = History::open(profile)?;
        history.configure(Preferences {
            hotkey: 0,
            hide_tray: true,
            auto_update: false,
            paused: false,
            paste_by_default: false,
            clear_clipboard: false,
            clear_on_quit: false,
            allowlist: true,
            ignored_apps: name.to_owned(),
            patterns: "^Maccy excluded".into(),
            ..Default::default()
        })?;
        drop(history);
        let process = Command::new(base.join("Maccy.exe"))
            .arg("--background")
            .env(PROFILE, profile)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut app = Self {
            process,
            client,
            profile: profile.to_owned(),
            thread: 0,
        };
        wait_until(
            || {
                app.alive()?;
                app.thread = app.find_thread();
                Ok(app.thread != 0
                    && unsafe { WaitForInputIdle(app.process.as_raw_handle(), 10) } == 0)
            },
            "Maccy did not start on the hidden desktop",
        )?;
        require(
            app.cli(&["capture"])?["paused"] == false,
            "The synthetic listener was not active",
        )?;
        Ok(app)
    }

    fn find_thread(&self) -> u32 {
        unsafe extern "system" fn find(hwnd: HWND, context: LPARAM) -> i32 {
            let (pid, thread) = unsafe { &mut *(context as *mut (u32, u32)) };
            let mut owner = 0;
            let id = unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
            if owner == *pid {
                let mut buf = [0u16; 128];
                let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
                if String::from_utf16_lossy(&buf[..n as usize]) == "Maccy.Rust.Picker" {
                    *thread = id;
                    return 0;
                }
            }
            1
        }
        let mut query = (self.process.id(), 0u32);
        unsafe {
            EnumDesktopWindows(
                GetThreadDesktop(GetCurrentThreadId()),
                Some(find),
                (&mut query as *mut (u32, u32)) as isize,
            );
        }
        query.1
    }

    fn alive(&self) -> Result<()> {
        require(
            unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) } == WAIT_TIMEOUT,
            "The isolated Maccy process exited unexpectedly",
        )
    }

    fn cli(&self, args: &[&str]) -> Result<Value> {
        self.alive()?;
        let mut child = Command::new(&self.client)
            .args(args)
            .env(PROFILE, &self.profile)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        // The owner thread must pump WM_DESTROYCLIPBOARD while the other
        // process replaces its data. Replies are bounded synthetic fixtures.
        if let Err(e) = wait_until(|| Ok(child.try_wait()?.is_some()), "CLI timed out") {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let output = child.wait_with_output()?;
        require(output.status.success(), "CLI command failed")?;
        serde_json::from_slice(&output.stdout).map_err(|_| io::Error::other("Invalid CLI response"))
    }

    fn stop(&mut self) -> Result<()> {
        if self.thread != 0 && self.alive().is_ok() {
            check(unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) })?;
            wait_until(
                || Ok(self.process.try_wait()?.is_some()),
                "Isolated Maccy did not quit",
            )?;
            self.thread = 0;
        }
        Ok(())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if self.stop().is_err() || self.alive().is_ok() {
            let _ = self.process.kill();
        }
        let _ = self.process.wait();
    }
}

struct Edit(HWND);
impl Edit {
    fn receive(rich: bool, guard: &Guard) -> Result<()> {
        unsafe {
            let class = if rich {
                let module =
                    LoadLibraryExW(w!("msftedit.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                require(!module.is_null(), "Could not load Windows RichEdit")?;
                w!("RICHEDIT50W")
            } else {
                w!("EDIT")
            };
            let edit = Self(CreateWindowExW(
                0,
                class,
                null(),
                // Real windows on a non-interactive desktop. Message-only
                // windows lack the layout needed by the standard EDIT.
                WS_POPUP | WS_VISIBLE | (ES_MULTILINE | ES_AUTOHSCROLL) as u32,
                0,
                0,
                500,
                60,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            ));
            require(
                !edit.0.is_null(),
                "Could not create native text destination",
            )?;
            wait_until(
                || {
                    guard.expected()?;
                    SendMessageW(edit.0, WM_PASTE, 0, 0);
                    guard.expected()?;
                    Ok(GetWindowTextLengthW(edit.0) > 0)
                },
                "Destination stayed empty after WM_PASTE",
            )?;
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(edit.0, buf.as_mut_ptr(), buf.len() as i32);
            let expected = if rich {
                "RichEdit did not receive the synthetic text"
            } else {
                "EDIT did not receive the synthetic text"
            };
            require(
                String::from_utf16_lossy(&buf[..n as usize]) == TEXT,
                expected,
            )?;
            if rich {
                // CHARFORMATW starts with cbSize, dwMask, dwEffects. Check
                // bold in the first word and its absence in the second.
                for (offset, bold) in [(0usize, true), (6, false)] {
                    SendMessageW(edit.0, EM_SETSEL, offset, (offset + 2) as isize);
                    let mut format = [0u32; 23];
                    format[0] = size_of_val(&format) as u32;
                    SendMessageW(
                        edit.0,
                        WM_USER + 58, /* EM_GETCHARFORMAT */
                        1,
                        format.as_mut_ptr() as isize,
                    );
                    require(
                        format[1] & 1 != 0 && (format[2] & 1 != 0) == bold,
                        "RichEdit lost RTF styling",
                    )?;
                }
            }
        }
        Ok(())
    }
}

impl Drop for Edit {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }
}

fn restore(window: HWND, clip: &Clip, plain: bool, guard: &Guard) -> Result<()> {
    let expected = guard.expected()?;
    wait_until(
        || {
            guard.expected()?;
            match clipboard::restore(window, clip, plain, Some(expected)) {
                Ok(_) => Ok(true),
                Err(clipboard::ClipError::Busy) => Ok(false),
                Err(e) => Err(io::Error::other(e)),
            }
        },
        "Could not restore the synthetic clip",
    )
}

pub fn run(root: &Path, window: HWND, guard: &mut Guard, shared: bool) -> Result<()> {
    let profile = root.join("profile");
    fs::create_dir(&profile)?;
    let mut app = App::start(&profile)?;
    let cloud = register("CanUploadToCloudClipboard");
    let rich = register("Rich Text Format");
    let csv = register("text/csv");
    let text = Clip::from_text(TEXT);
    let excluded = Clip::from_text("Maccy excluded");
    guard.write(&[(cloud, &[0; 4]), (13, &excluded.parts[&Format::Text])])?;
    let wait = Instant::now();
    wait_until(
        || Ok(wait.elapsed() > Duration::from_millis(180)),
        "Timeout awaiting filter",
    )?;
    guard.expected()?;
    require(
        History::read_index(&profile)?.0.is_empty(),
        "Text exclusion failed",
    )?;
    guard.write(&[
        (cloud, &[0; 4]),
        (rich, RTF),
        (13, &text.parts[&Format::Text]),
        (csv, b"one,two"),
    ])?;
    wait_until(
        || {
            app.alive()?;
            guard.expected()?;
            Ok(!History::read_index(&profile)?.0.is_empty())
        },
        "Maccy missed WM_CLIPBOARDUPDATE",
    )?;
    let entries = History::read_index(&profile)?.0;
    require(
        entries.len() == 1 && entries[0].title == TEXT,
        "Unexpected history contents",
    )?;
    let id = entries[0].id.to_string();
    let output = app.cli(&["get", &id])?;
    require(
        output["text"] == TEXT
            && output["formats"]["Rtf"].is_string()
            && output["formats"]["text/csv"].is_string(),
        "CLI get lost text or companion formats",
    )?;
    // Replace the source so a no-op restore cannot pass the test.
    guard.write(&[(cloud, &[0; 4]), (13, &excluded.parts[&Format::Text])])?;
    if !shared {
        let selected = app.cli(&["select", &id])?;
        require(selected["pasted"] == false, "Unexpected keyboard paste")?;
        Edit::receive(false, guard)?;
        Edit::receive(true, guard)?;
    }
    app.stop()?;
    let history = History::open(&profile)?;
    require(
        history.items.len() == 1,
        "Restore generated a feedback capture",
    )?;
    let clip = history.load(&history.items[0])?;
    require(
        clip.parts.contains_key(&Format::LocalOnly) && clip.plain_text().as_deref() == Some(TEXT),
        "Encrypted round trip lost the cloud opt-out or text",
    )?;
    // Shared desktop writes require compare-and-swap under OpenClipboard.
    // CLI select has no such precondition, so it only runs on a private station.
    restore(window, &clip, false, guard)?;
    Edit::receive(false, guard)?;
    Edit::receive(true, guard)?;
    restore(window, &clip, true, guard)?;
    Edit::receive(false, guard)?;
    guard.expected()?;
    require(
        unsafe { IsClipboardFormatAvailable(cloud) } != 0
            && unsafe { IsClipboardFormatAvailable(rich) } == 0
            && unsafe { IsClipboardFormatAvailable(csv) } == 0,
        "Plain paste lost privacy or leaked formatting",
    )
}
