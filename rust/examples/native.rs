//! Native clipboard and WM_PASTE integration. The default private station
//! never falls back to desktop clipboard access. The explicit, separate
//! --desktop-clipboard mode uses an in-memory backup on a hidden desktop.
#[path = "native/e2e.rs"]
mod e2e;
#[path = "native/guard.rs"]
mod guard;
use maccy::{
    clipboard,
    model::{Clip, Format, Preferences},
};
use std::{
    env, fs, io,
    ptr::{self, null, null_mut},
};
use uuid::Uuid;
use windows_sys::Win32::{
    Foundation::*,
    System::{
        DataExchange::*,
        Memory::*,
        Ole::{OleInitialize, OleUninitialize},
        StationsAndDesktops::*,
        Threading::*,
    },
    UI::WindowsAndMessaging::*,
};

fn pump() {
    let mut m = MSG::default();
    unsafe {
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

fn check(value: i32) -> io::Result<()> {
    if value == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn object_name(handle: HANDLE) -> io::Result<String> {
    let mut buffer = [0u16; 128];
    let mut bytes = 0;
    unsafe {
        check(GetUserObjectInformationW(
            handle,
            UOI_NAME,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut bytes,
        ))?;
    }
    Ok(String::from_utf16_lossy(&buffer[..bytes as usize / 2 - 1]))
}

struct TestDesktop {
    name: String,
    window: HWND,
    shared: bool,
}

impl TestDesktop {
    fn create(name: String, shared: bool) -> io::Result<Self> {
        unsafe {
            let mut private = Self {
                name,
                window: null_mut(),
                shared,
            };
            private.verify()?;
            private.window = CreateWindowExW(
                0,
                windows_sys::w!("Static"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            );
            if private.window.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(private)
        }
    }

    fn verify(&self) -> io::Result<()> {
        unsafe {
            let station = GetProcessWindowStation();
            let desktop = GetThreadDesktop(GetCurrentThreadId());
            let mut size = 0;
            if object_name(desktop)? != self.name {
                return Err(io::Error::other("Wrong desktop. Clipboard untouched."));
            }
            if self.shared {
                let mut active = 1u32;
                check(GetUserObjectInformationW(
                    desktop,
                    UOI_IO,
                    (&mut active as *mut u32).cast(),
                    size_of_val(&active) as u32,
                    &mut size,
                ))?;
                if active != 0 || !object_name(station)?.eq_ignore_ascii_case("WinSta0") {
                    return Err(io::Error::other("Guarded mode requires a hidden desktop"));
                }
                return Ok(());
            }
            let mut flags = USEROBJECTFLAGS::default();
            check(GetUserObjectInformationW(
                station,
                UOI_FLAGS,
                (&mut flags as *mut USEROBJECTFLAGS).cast(),
                size_of_val(&flags) as u32,
                &mut size,
            ))?;
            if flags.dwFlags & WSF_VISIBLE as u32 != 0 || object_name(station)? != self.name {
                return Err(io::Error::other(
                    "Refusing to access a non-private clipboard",
                ));
            }
        }
        Ok(())
    }

    fn write(&self, parts: &[(u32, &[u8])]) {
        assert!(!self.shared);
        self.verify().unwrap();
        unsafe {
            check(OpenClipboard(self.window)).unwrap();
            check(EmptyClipboard()).unwrap();
            for &(id, bytes) in parts {
                let handle = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len());
                assert!(!handle.is_null());
                let data = GlobalLock(handle);
                assert!(!data.is_null());
                ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast(), bytes.len());
                GlobalUnlock(handle);
                assert!(!SetClipboardData(id, handle).is_null());
            }
            check(CloseClipboard()).unwrap();
        }
    }

    fn check_bytes(&self, id: u32, expected: &[u8]) {
        self.verify().unwrap();
        unsafe {
            check(OpenClipboard(self.window)).unwrap();
            let handle = GetClipboardData(id);
            assert!(!handle.is_null());
            assert!(GlobalSize(handle) >= expected.len());
            let data = GlobalLock(handle);
            assert!(!data.is_null());
            assert_eq!(
                std::slice::from_raw_parts(data.cast::<u8>(), expected.len()),
                expected
            );
            GlobalUnlock(handle);
            check(CloseClipboard()).unwrap();
        }
    }

    fn read(&self, opts: &Preferences) -> Option<Clip> {
        self.verify().unwrap();
        clipboard::capture(self.window, opts)
            .unwrap()
            .1
            .map(|(clip, _, _)| clip)
    }
}
impl Drop for TestDesktop {
    fn drop(&mut self) {
        if !self.window.is_null() {
            unsafe {
                DestroyWindow(self.window);
            }
        }
    }
}

fn register(name: &str) -> u32 {
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    let id = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
    assert_ne!(id, 0);
    id
}

fn private_round_trips(env: &TestDesktop) -> io::Result<()> {
    assert!(!env.shared);
    env.verify()?;
    let opts = Preferences::default();
    let rich = register("Rich Text Format");
    let cloud = register("CanUploadToCloudClipboard");
    let csv = register("text/csv");
    let text = Clip::from_text("Grüße 📋");
    let unicode = &text.parts[&Format::Text];
    let rtf = br"{\rtf1 Synthetic}";
    env.write(&[
        (13, unicode),
        (rich, rtf),
        (cloud, &[0; 4]),
        (csv, b"one,two"),
    ]);
    let clip = env.read(&opts).unwrap();
    assert_eq!(clip.plain_text().as_deref(), Some("Grüße 📋"));
    assert!(clip.parts[&Format::Rtf].starts_with(rtf));
    assert!(clip.native["text/csv"].starts_with(b"one,two"));
    assert_eq!(clip.parts[&Format::LocalOnly], [0; 4]);
    let generation = clipboard::restore(env.window, &clip, false, None).unwrap();
    assert_eq!(generation, clipboard::sequence());
    assert!(clipboard::is_current(generation));
    assert!(env.read(&opts).is_none());
    env.check_bytes(rich, rtf);
    env.check_bytes(csv, b"one,two");
    clipboard::restore(env.window, &clip, true, Some(generation)).unwrap();
    env.check_bytes(13, unicode);
    env.check_bytes(cloud, &[0; 4]);
    assert_eq!(unsafe { IsClipboardFormatAvailable(rich) }, 0);
    assert_eq!(unsafe { IsClipboardFormatAvailable(csv) }, 0);
    for marker in [
        "ExcludeClipboardContentFromMonitorProcessing",
        "CanIncludeInClipboardHistory",
        "Clipboard Viewer Ignore",
    ] {
        env.write(&[(13, unicode), (register(marker), &[0; 4])]);
        assert!(env.read(&opts).is_none());
    }
    let files = Clip::from_file("C:\\one.txt\0D:\\例.png");
    env.write(&[(15, &files.parts[&Format::Files])]);
    let file_clip = env.read(&opts).unwrap();
    assert_eq!(file_clip.preview_text(), "C:\\one.txt\nD:\\例.png");
    assert!(matches!(
        clipboard::restore(env.window, &clip, false, Some(generation)),
        Err(clipboard::ClipError::Changed)
    ));
    env.check_bytes(15, &files.parts[&Format::Files]);
    let png = register("PNG");
    let image = include_bytes!("../../Assets/AppIcon.png");
    env.write(&[(png, image)]);
    let image_clip = env.read(&opts).unwrap();
    assert!(maccy::actions::decode(&image_clip).is_ok());
    clipboard::restore(env.window, &image_clip, false, None).unwrap();
    env.check_bytes(png, image);
    clipboard::clear(env.window).unwrap();
    Ok(())
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            OleUninitialize();
        }
    }
}

fn worker(root: &std::path::Path, name: String, shared: bool) -> io::Result<()> {
    let desktop = TestDesktop::create(name, shared)?;
    if unsafe { OleInitialize(null()) } < 0 {
        return Err(io::Error::other("OleInitialize failed"));
    }
    let _apartment = Apartment;
    if !shared {
        private_round_trips(&desktop)?;
    }
    desktop.verify()?;
    let mut guard = guard::Guard::new(desktop.window, shared)?;
    let result = e2e::run(root, desktop.window, &mut guard, shared);
    guard.finish()?;
    result
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn launch(shared: bool) -> io::Result<()> {
    let id = Uuid::new_v4();
    let name = format!("MaccyChecks-{id}");
    let root = env::temp_dir().join(&name);
    let executable = env::current_exe()?;
    let mode = if shared {
        "--desktop-clipboard"
    } else {
        "--private"
    };
    let mut command = wide(&format!(
        r#""{}" --worker {id} {mode}"#,
        executable.display()
    ));
    unsafe {
        let station_name = if shared {
            object_name(GetProcessWindowStation())?
        } else {
            let initial = GetProcessWindowStation();
            let station =
                CreateWindowStationW(wide(&name).as_ptr(), CWF_CREATE_ONLY, 0x12f, null());
            if station.is_null() {
                return Err(io::Error::other(format!(
                    "Cannot create a private station. No clipboard access attempted. CreateWindowStationW failed with {}",
                    io::Error::last_os_error()
                )));
            }
            if station == initial {
                return Err(io::Error::other("Refusing to reuse the current station"));
            }
            check(SetProcessWindowStation(station))?;
            name.clone()
        };
        let desktop = CreateDesktopW(wide(&name).as_ptr(), null(), null(), 0, 0x1ff, null());
        if desktop.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut path = wide(&format!("{station_name}\\{name}"));
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: path.as_mut_ptr(),
            ..Default::default()
        };
        let mut child = PROCESS_INFORMATION::default();
        check(CreateProcessW(
            wide(&executable.to_string_lossy()).as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NO_WINDOW,
            null(),
            null(),
            &startup,
            &mut child,
        ))?;
        CloseHandle(child.hThread);
        WaitForSingleObject(child.hProcess, INFINITE);
        let mut exit = 1;
        let status = GetExitCodeProcess(child.hProcess, &mut exit);
        CloseHandle(child.hProcess);
        CloseDesktop(desktop);
        check(status)?;
        if exit != 0 {
            return Err(io::Error::other("Native worker failed"));
        }
    }
    let report = fs::read_to_string(root.join("status"))?;
    let checked = root.canonicalize()?;
    if checked == env::temp_dir().canonicalize()?.join(name) {
        fs::remove_dir_all(checked)?;
    }
    if report != "OK" {
        return Err(io::Error::other(report));
    }
    println!(
        "Passed WM_CLIPBOARDUPDATE, encrypted history, CLI get, native EDIT and RichEdit WM_PASTE, and plain restore."
    );
    if shared {
        println!("Original desktop clipboard restored from memory.");
    } else {
        println!("Passed private CLI select, native formats, privacy markers and sequence checks.");
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => launch(false),
        [mode] if mode == "--desktop-clipboard" => launch(true),
        [flag, id, mode]
            if flag == "--worker"
                && matches!(mode.as_str(), "--desktop-clipboard" | "--private") =>
        {
            let name = format!(
                "MaccyChecks-{}",
                Uuid::parse_str(id).map_err(io::Error::other)?
            );
            let root = env::temp_dir().join(&name);
            fs::create_dir(&root)?;
            let status = match worker(&root, name, mode == "--desktop-clipboard") {
                Ok(()) => "OK".to_owned(),
                Err(error) => error.to_string(),
            };
            fs::write(root.join("status"), status)
        }
        _ => Err(io::Error::other(
            "Use no arguments for a private station or --desktop-clipboard for explicit guarded desktop tests.",
        )),
    }
}
