//! Synthetic process benchmark and CLI integration test. Build both releases
//! first, then run "cargo run --release --example bench_cli". Only the two
//! generated, paused profiles are used, on a fresh noninteractive desktop.
use maccy::{
    model::{Clip, Preferences},
    storage::History,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Result},
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::null,
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;
use windows_sys::Win32::{
    Foundation::*,
    System::{ProcessStatus::*, StationsAndDesktops::*, Threading::*},
    UI::WindowsAndMessaging::*,
};

const COUNT: usize = 200;
const RUNS: usize = 5;
const IDLE: Duration = Duration::from_secs(5);
const PREFIX: &str = "MaccyBench-";
const TITLE: &str = "Épingle de test 📋";
const PROFILE: &str = "MACCY_HISTORY_DIRECTORY";

fn ok(status: i32) -> Result<()> {
    if status == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn object_name(handle: HANDLE) -> Result<String> {
    let mut buffer = [0u16; 512];
    let mut size = 0;
    unsafe {
        ok(GetUserObjectInformationW(
            handle,
            UOI_NAME,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut size,
        ))?;
    }
    Ok(String::from_utf16_lossy(&buffer[..size as usize / 2 - 1]))
}

struct Desktop(HDESK);
impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            CloseDesktop(self.0);
        }
    }
}

fn run_hidden(which: &str) -> Result<()> {
    let id = Uuid::new_v4();
    let name = format!("{PREFIX}{id}");
    let station = object_name(unsafe { GetProcessWindowStation() })?;
    let mut full = wide(&format!("{station}\\{name}"));
    let exe = env::current_exe()?;
    let mut command = wide(&format!(r#""{}" --worker {id} {which}"#, exe.display()));
    let root = env::temp_dir().join(&name);
    unsafe {
        let desktop = CreateDesktopW(wide(&name).as_ptr(), null(), null(), 0, 0x1ff, null());
        if desktop.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _desktop = Desktop(desktop);
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: full.as_mut_ptr(),
            ..Default::default()
        };
        let mut child = PROCESS_INFORMATION::default();
        ok(CreateProcessW(
            wide(&exe.to_string_lossy()).as_ptr(),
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
        ok(status)?;
        if exit != 0 {
            return Err(io::Error::other("Hidden benchmark worker failed"));
        }
    }
    let report = fs::read_to_string(root.join("result.json"))?;
    // Only remove the directory this worker created for the generated UUID.
    let checked = root.canonicalize()?;
    if checked == env::temp_dir().canonicalize()?.join(name) {
        fs::remove_dir_all(checked)?;
    }
    let result: Value = serde_json::from_str(&report)?;
    if let Some(error) = result.get("error") {
        return Err(io::Error::other(error.to_string()));
    }
    println!("{report}");
    Ok(())
}

fn prepare(path: &Path) -> Result<()> {
    let mut store = History::open(path)?;
    store.configure(Preferences {
        paused: true,
        hotkey: 0,
        hide_tray: true,
        clear_clipboard: false,
        clear_on_quit: false,
        auto_update: false,
        ..Default::default()
    })?;
    for n in 1..COUNT {
        store.add(
            &Clip::from_text(&format!("Synthetic note {n:04} — rust and windows")),
            "test",
            "",
        )?;
    }
    let id = store.add(&Clip::from_text(TITLE), "test", "")?;
    store.toggle_pin(id)?;
    Ok(())
}

// Keep a handle only on the process created by this trial. A failed
// assertion must never leave the hidden application running.
struct Trial(Child);
impl Trial {
    fn ui_thread(&self) -> Option<u32> {
        unsafe extern "system" fn find(hwnd: HWND, context: LPARAM) -> i32 {
            let (pid, thread) = unsafe { &mut *(context as *mut (u32, u32)) };
            let mut owner = 0;
            let id = unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
            if owner == *pid {
                *thread = id;
                return 0;
            }
            1
        }
        let mut query = (self.0.id(), 0u32);
        unsafe {
            EnumDesktopWindows(
                GetThreadDesktop(GetCurrentThreadId()),
                Some(find),
                (&mut query as *mut (u32, u32)) as isize,
            );
        }
        (query.1 != 0).then_some(query.1)
    }
}
impl Drop for Trial {
    fn drop(&mut self) {
        if let Some(thread) = self.ui_thread() {
            unsafe {
                PostThreadMessageW(thread, WM_QUIT, 0, 0);
                WaitForSingleObject(self.0.as_raw_handle(), 1000);
            }
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn counters(process: HANDLE) -> Result<(usize, usize, u64)> {
    let mut memory = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    let (mut birth, mut end, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe {
        ok(K32GetProcessMemoryInfo(
            process,
            (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            memory.cb,
        ))?;
        ok(GetProcessTimes(
            process,
            &mut birth,
            &mut end,
            &mut kernel,
            &mut user,
        ))?;
    }
    let ticks = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) + f.dwLowDateTime as u64;
    Ok((
        memory.WorkingSetSize,
        memory.PrivateUsage,
        ticks(kernel) + ticks(user),
    ))
}

fn check(value: bool, label: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(io::Error::other(label.to_owned()))
    }
}

fn ms(started: Instant) -> f64 {
    (started.elapsed().as_secs_f64() * 100000.).round() / 100.
}

fn benchmark(root: &Path, version: &str, trial: usize) -> Result<Value> {
    let (app, client) = if version == "rust" {
        let exe = env::current_exe()?;
        let build = exe.parent().unwrap().parent().unwrap();
        (build.join("Maccy.exe"), build.join("maccy-cli.exe"))
    } else {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("Maccy/bin/Release/net481");
        (base.join("Maccy.exe"), base.join("Maccy.Cli.exe"))
    };
    check(
        app.is_file() && client.is_file(),
        &format!("Build {version} and its CLI first"),
    )?;
    let dir = root.join(version);
    let (_, opts) = History::read_index(&dir)?;
    check(
        opts.paused
            && opts.hide_tray
            && opts.hotkey == 0
            && !opts.clear_clipboard
            && !opts.auto_update,
        "Unsafe benchmark profile",
    )?;
    let start = Instant::now();
    let subject = Trial(
        Command::new(app)
            .arg("--background")
            .env(PROFILE, &dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn()?,
    );
    let handle = subject.0.as_raw_handle();
    check(
        unsafe { WaitForInputIdle(handle, 15000) } == 0,
        "Application failed to become idle",
    )?;
    let startup_ms = ms(start);
    check(
        subject.ui_thread().is_some(),
        "No process window found on the isolated desktop",
    )?;
    let call = |args: &[&str], success| -> Result<Value> {
        check(
            unsafe { WaitForSingleObject(handle, 0) } == WAIT_TIMEOUT,
            "Application exited early",
        )?;
        let output = Command::new(&client)
            .env(PROFILE, &dir)
            .args(args)
            .output()?;
        check(
            output.status.success() == success,
            &format!(
                "CLI {version} {args:?} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ),
        )?;
        if success {
            Ok(serde_json::from_slice(&output.stdout)?)
        } else {
            Ok(Value::Null)
        }
    };
    check(
        call(&["capture"], true)?["paused"] == true,
        "Capture must remain paused",
    )?;
    let ready_ms = ms(start);
    let get = Instant::now();
    let pinned = call(&["get", "1"], true)?;
    let get_ms = ms(get);
    check(
        pinned["text"] == TITLE && pinned["formats"]["Text"].is_string(),
        "UTF-8 response failed",
    )?;
    let mut sample = json!({"wait_for_input_idle_ms":startup_ms, "first_capture_response_ms":ready_ms, "get_process_ms":get_ms});
    if trial == RUNS {
        thread::sleep(Duration::from_secs(1));
        let (_, _, before) = counters(handle)?;
        thread::sleep(IDLE);
        let (working_set, private, after) = counters(handle)?;
        sample["working_set_bytes"] = json!(working_set);
        sample["private_bytes"] = json!(private);
        sample["cpu_ms"] = json!((after - before) as f64 / 10000.);
        // No "select" or "resume": those would touch the system clipboard.
        check(
            call(&["get", pinned["id"].as_str().unwrap_or("")], true)?["text"] == TITLE,
            "Stable id lookup failed",
        )?;
        call(&["delete", "2"], true)?;
        call(&["clear"], true)?;
        check(
            call(&["get"], true)?["text"] == TITLE,
            "Pin was removed by ordinary clear",
        )?;
        call(&["get", "2"], false)?;
        call(&["clear", "--all"], true)?;
        call(&["get", "1"], false)?;
        check(History::read_index(&dir)?.0.is_empty(), "Clear all failed")?;
    }
    Ok(sample)
}

fn worker(root: &Path, which: &str) -> Result<Value> {
    let seed = root.join("seed");
    prepare(&seed)?;
    let mut results = json!({"entries": COUNT, "idle_seconds": IDLE.as_secs()});
    let mut versions = match which {
        "--reference-only" => vec!["csharp"],
        "--rust-only" => vec!["rust"],
        _ => vec!["csharp", "rust"],
    };
    for &version in &versions {
        results[version] = json!([]);
        let target = root.join(version);
        fs::create_dir(&target)?;
        for entry in fs::read_dir(&seed)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                fs::copy(entry.path(), target.join(entry.file_name()))?;
            }
        }
    }
    for trial in 1..=RUNS {
        for &version in &versions {
            let sample = benchmark(root, version, trial)?;
            results[version].as_array_mut().unwrap().push(sample);
        }
        versions.reverse();
    }
    Ok(results)
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() == 3 && args[0] == "--worker" {
        let name = format!(
            "{PREFIX}{}",
            Uuid::parse_str(&args[1]).map_err(io::Error::other)?
        );
        check(
            object_name(unsafe { GetThreadDesktop(GetCurrentThreadId()) })? == name,
            "Refusing to benchmark on a non-isolated desktop",
        )?;
        let root = env::temp_dir().join(name);
        fs::create_dir(&root)?;
        let report = worker(&root, &args[2]).unwrap_or_else(|e| json!({"error": e.to_string()}));
        return fs::write(
            root.join("result.json"),
            serde_json::to_string_pretty(&report)?,
        );
    }
    match args.first().map(String::as_str).unwrap_or("--both") {
        mode @ ("--both" | "--reference-only" | "--rust-only") => run_hidden(mode),
        _ => Err(io::Error::other(
            "Use --both, --reference-only or --rust-only",
        )),
    }
}
