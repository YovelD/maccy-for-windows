//! A single local named pipe per Windows user, logon session and profile.
//! FILE_FLAG_FIRST_PIPE_INSTANCE arbitrates concurrent launches. The app
//! additionally holds the storage lock for the lifetime of the history.
//! Each request and reply is length-prefixed UTF-8. The window receives only
//! a wakeup, never a pointer or user-controlled window-message payload.
use sha2::{Digest, Sha256};
use std::{
    env,
    ffi::{CStr, OsString},
    io::{self, Result},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    process::{Command, Stdio},
    ptr::{null, null_mut},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::{FileSystem::*, Packaging::Appx::GetCurrentPackageFamilyName},
    System::{IO::*, Pipes::*, RemoteDesktop::ProcessIdToSessionId, Threading::*},
    UI::WindowsAndMessaging::PostMessageW,
};

const STARTUP: Duration = Duration::from_secs(8);
const TIMEOUT: Duration = Duration::from_secs(30);
const REQUEST_LIMIT: usize = 128;
const RESPONSE_LIMIT: usize = 1 << 30;
type Request = (String, Sender<String>);

pub struct Profile {
    pub path: PathBuf,
    pub legacy: Option<PathBuf>,
    pub packaged: bool,
    sid: String,
    session: u32,
    name: Vec<u16>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn timed_out() -> io::Error {
    io::ErrorKind::TimedOut.into()
}

fn succeeded(ok: i32) -> Result<()> {
    if ok != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

// All calls pass freshly created handles whose destructor is CloseHandle.
fn owned(handle: HANDLE) -> Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn sid(process: HANDLE) -> Result<String> {
    unsafe {
        let mut token = null_mut();
        succeeded(OpenProcessToken(process, TOKEN_QUERY, &mut token))?;
        let token = owned(token)?;
        // TOKEN_USER followed by a variable-length SID. Keep natural pointer
        // alignment and allow the largest documented Windows SID.
        let mut user = [0usize; 32];
        let mut len = 0;
        succeeded(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of_val(&user) as u32,
            &mut len,
        ))?;
        let mut value = null_mut();
        let info = &*user.as_ptr().cast::<TOKEN_USER>();
        succeeded(ConvertSidToStringSidA(info.User.Sid, &mut value))?;
        let id = CStr::from_ptr(value.cast()).to_string_lossy().into_owned();
        LocalFree(value.cast());
        Ok(id)
    }
}

fn package_family() -> Result<Option<String>> {
    let mut name = [0u16; 128];
    let mut count = name.len() as u32;
    match unsafe { GetCurrentPackageFamilyName(&mut count, name.as_mut_ptr()) } {
        APPMODEL_ERROR_NO_PACKAGE => Ok(None),
        ERROR_SUCCESS if count > 0 => {
            Ok(Some(String::from_utf16_lossy(&name[..count as usize - 1])))
        }
        error => Err(io::Error::from_raw_os_error(error as i32)),
    }
}

fn default_folder(packaged: bool) -> Result<PathBuf> {
    if packaged {
        use windows::{Storage::ApplicationData, Win32::System::WinRT::*};
        let init = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) };
        let path = ApplicationData::Current()
            .and_then(|app| app.LocalFolder())
            .and_then(|folder| folder.Path());
        if init.is_ok() {
            unsafe { RoUninitialize() };
        }
        return Ok(OsString::from_wide(&path.map_err(io::Error::other)?).into());
    }
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None)
            .map_err(io::Error::other)?;
        let directory = PathBuf::from(OsString::from_wide(path.as_wide()));
        CoTaskMemFree(Some(path.0.cast()));
        Ok(directory.join("Maccy"))
    }
}

impl Profile {
    pub fn current() -> Result<Self> {
        let custom = env::var_os("MACCY_HISTORY_DIRECTORY")
            .filter(|p| !p.to_string_lossy().trim().is_empty());
        Self::new(custom, package_family()?)
    }

    fn new(custom: Option<OsString>, family: Option<String>) -> Result<Self> {
        let packaged = family.is_some();
        let (path, legacy) = if let Some(dir) = custom {
            (std::path::absolute(dir)?, None)
        } else {
            let folder = default_folder(packaged)?;
            (folder.join("History-Rust"), Some(folder.join("History")))
        };
        let mut session = 0;
        unsafe {
            succeeded(ProcessIdToSessionId(GetCurrentProcessId(), &mut session))?;
        }
        let sid = sid(unsafe { GetCurrentProcess() })?;
        let mut hash = Sha256::new();
        hash.update(sid.as_bytes());
        hash.update([0]);
        hash.update(family.unwrap_or_default().as_bytes());
        hash.update([0]);
        for unit in path.as_os_str().encode_wide() {
            let normalized = if unit <= 127 {
                (unit as u8).to_ascii_uppercase() as u16
            } else {
                unit
            };
            hash.update(normalized.to_le_bytes());
        }
        let name = wide(&format!(
            r"\\.\pipe\Maccy.Windows.Rust.{session}.{:x}",
            hash.finalize()
        ));
        Ok(Self {
            path,
            legacy,
            packaged,
            sid,
            session,
            name,
        })
    }

    fn server_pipe(&self) -> Result<OwnedHandle> {
        // Protected DACL, no inherited grants. Reject network identities
        // independently of the pipe's PIPE_REJECT_REMOTE_CLIENTS flag.
        let sddl = wide(&format!("D:P(D;;GA;;;NU)(A;;GA;;;{})", self.sid));
        unsafe {
            let mut descriptor = null_mut();
            succeeded(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            ))?;
            let sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            let pipe = owned(CreateNamedPipeW(
                self.name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                4096,
                250,
                &sa,
            ));
            LocalFree(descriptor);
            pipe
        }
    }

    pub fn listen(&self, hwnd: HWND, message: u32, background: bool) -> Result<Option<Server>> {
        let pipe = match self.server_pipe() {
            Ok(pipe) => pipe,
            Err(error)
                if matches!(
                    error.raw_os_error().map(|n| n as u32),
                    Some(ERROR_ACCESS_DENIED | ERROR_PIPE_BUSY)
                ) =>
            {
                if !background {
                    self.request("open", false)?;
                }
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let stop = Arc::new(event()?);
        let connection = Connection {
            pipe,
            ready: event()?,
            stop: stop.clone(),
        };
        let session = self.session;
        let (tx, rx) = mpsc::channel();
        let window = hwnd as usize;
        let worker = thread::Builder::new()
            .name("Maccy IPC".into())
            .spawn(move || {
                while !connection.stopped() {
                    if connection.connect().is_ok() {
                        let _ = connection.serve(session, &tx, window as HWND, message);
                    }
                    unsafe {
                        DisconnectNamedPipe(connection.pipe.as_raw_handle());
                    }
                }
            })?;
        Ok(Some(Server {
            rx,
            stop,
            worker: Some(worker),
        }))
    }

    fn client_pipe(&self, start_app: bool) -> Result<OwnedHandle> {
        let deadline = Instant::now() + STARTUP;
        let mut launched = !start_app;
        loop {
            let opened = unsafe {
                owned(CreateFileW(
                    self.name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION | FILE_FLAG_OVERLAPPED,
                    null_mut(),
                ))
            };
            match opened {
                Ok(pipe) => {
                    // A client should never accept forged replies from a
                    // different account pre-creating the same pipe name.
                    let mut pid = 0;
                    let mut session = 0;
                    unsafe {
                        succeeded(GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid))?;
                        succeeded(GetNamedPipeServerSessionId(
                            pipe.as_raw_handle(),
                            &mut session,
                        ))?;
                    }
                    let process =
                        unsafe { owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))? };
                    if session != self.session || sid(process.as_raw_handle())? != self.sid {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                    return Ok(pipe);
                }
                Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => {
                    if !launched {
                        let executable = env::current_exe()?.with_file_name("Maccy.exe");
                        Command::new(executable)
                            .arg("--background")
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()?;
                        launched = true;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => unsafe {
                    WaitNamedPipeW(self.name.as_ptr(), 250);
                },
                Err(e) => return Err(e),
            }
            if Instant::now() >= deadline {
                return Err(timed_out());
            }
        }
    }

    pub fn request(&self, command: &str, start_app: bool) -> Result<String> {
        if !valid_request(command) {
            return Err(invalid());
        }
        let connection = Connection {
            pipe: self.client_pipe(start_app)?,
            ready: event()?,
            stop: Arc::new(event()?),
        };
        let deadline = Instant::now() + TIMEOUT;
        connection.write(command, deadline)?;
        let response = connection.read(RESPONSE_LIMIT, deadline)?;
        // The server waits for this acknowledgement before disconnecting.
        // DisconnectNamedPipe would otherwise discard unread buffered bytes.
        connection.write("ack", deadline)?;
        Ok(response)
    }
}

fn valid_request(command: &str) -> bool {
    !command.is_empty() && command.len() <= REQUEST_LIMIT && !command.contains(['\r', '\n', '\0'])
}

pub struct Server {
    rx: Receiver<Request>,
    stop: Arc<OwnedHandle>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Server {
    pub fn try_recv(&self) -> Option<Request> {
        self.rx.try_recv().ok()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        unsafe {
            SetEvent(self.stop.as_raw_handle());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn event() -> Result<OwnedHandle> {
    unsafe { owned(CreateEventW(null(), 1, 0, null())) }
}

struct Connection {
    pipe: OwnedHandle,
    ready: OwnedHandle,
    stop: Arc<OwnedHandle>,
}

impl Connection {
    fn stopped(&self) -> bool {
        unsafe { WaitForSingleObject(self.stop.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    }

    /// There is exactly one outstanding operation per connection. On a
    /// timeout or shutdown, reap the canceled operation before releasing
    /// the stack OVERLAPPED and caller's buffers.
    fn run(
        &self,
        deadline: Option<Instant>,
        op: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
    ) -> Result<usize> {
        let pipe = self.pipe.as_raw_handle();
        let event = self.ready.as_raw_handle();
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut done = 0;
        unsafe {
            succeeded(ResetEvent(event))?;
            if op(pipe, &mut overlapped) == 0 {
                let error = GetLastError();
                if error != ERROR_IO_PENDING {
                    return Err(io::Error::from_raw_os_error(error as i32));
                }
                let wait = deadline.map_or(INFINITE, |when| {
                    when.saturating_duration_since(Instant::now()).as_millis() as u32
                });
                let handles = [self.stop.as_raw_handle(), event];
                if WaitForMultipleObjects(2, handles.as_ptr(), 0, wait) != WAIT_OBJECT_0 + 1 {
                    CancelIoEx(pipe, &overlapped);
                    GetOverlappedResult(pipe, &overlapped, &mut done, 1);
                    return Err(timed_out());
                }
            }
            succeeded(GetOverlappedResult(pipe, &overlapped, &mut done, 0))?;
        }
        Ok(done as usize)
    }

    fn connect(&self) -> Result<()> {
        match self.run(None, |pipe, state| unsafe { ConnectNamedPipe(pipe, state) }) {
            Ok(_) => Ok(()),
            // The client may connect between CreateNamedPipe and ConnectNamedPipe.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn read_exact(&self, mut bytes: &mut [u8], deadline: Instant) -> Result<()> {
        while !bytes.is_empty() {
            let done = self.run(Some(deadline), |pipe, state| unsafe {
                ReadFile(
                    pipe,
                    bytes.as_mut_ptr(),
                    bytes.len().min(65536) as u32,
                    null_mut(),
                    state,
                )
            })?;
            if done == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            bytes = &mut bytes[done..];
        }
        Ok(())
    }

    fn read(&self, limit: usize, deadline: Instant) -> Result<String> {
        let mut header = [0u8; 4];
        self.read_exact(&mut header, deadline)?;
        let length = u32::from_le_bytes(header) as usize;
        if length == 0 || length > limit {
            return Err(invalid());
        }
        let mut bytes = vec![0u8; length];
        self.read_exact(&mut bytes, deadline)?;
        String::from_utf8(bytes).map_err(|_| invalid())
    }

    fn write(&self, text: &str, deadline: Instant) -> Result<()> {
        let length = u32::try_from(text.len())
            .map_err(|_| invalid())?
            .to_le_bytes();
        for mut bytes in [&length[..], text.as_bytes()] {
            while !bytes.is_empty() {
                let done = self.run(Some(deadline), |pipe, state| unsafe {
                    WriteFile(
                        pipe,
                        bytes.as_ptr(),
                        bytes.len().min(65536) as u32,
                        null_mut(),
                        state,
                    )
                })?;
                if done == 0 {
                    return Err(io::ErrorKind::WriteZero.into());
                }
                bytes = &bytes[done..];
            }
        }
        Ok(())
    }

    fn serve(&self, session: u32, tx: &Sender<Request>, hwnd: HWND, message: u32) -> Result<()> {
        let mut client = 0;
        unsafe {
            succeeded(GetNamedPipeClientSessionId(
                self.pipe.as_raw_handle(),
                &mut client,
            ))?;
        }
        if client != session {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let deadline = Instant::now() + TIMEOUT;
        let command = self.read(REQUEST_LIMIT, deadline)?;
        if !valid_request(&command) {
            return Err(invalid());
        }
        let (reply, result) = mpsc::channel();
        tx.send((command, reply)).map_err(|_| invalid())?;
        unsafe {
            succeeded(PostMessageW(hwnd, message, 0, 0))?;
        }
        while Instant::now() < deadline && !self.stopped() {
            match result.recv_timeout(Duration::from_millis(100)) {
                Ok(text) => {
                    self.write(&text, deadline)?;
                    self.read(3, deadline)?;
                    return Ok(());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(invalid()),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
            }
        }
        Err(timed_out())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    fn profile() -> Profile {
        let dir = env::temp_dir().join(format!("MaccyIPC-{}", uuid::Uuid::new_v4()));
        Profile::new(Some(dir.into_os_string()), None).unwrap()
    }

    #[test]
    fn isolated_server_enforces_dacl_and_supports_large_unicode_responses() {
        // A message-only window has no visible controls, hotkeys or listener.
        let hwnd = unsafe {
            CreateWindowExW(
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
            )
        };
        assert!(!hwnd.is_null());
        let profile = Arc::new(profile());
        assert!(profile.legacy.is_none());
        let server = profile.listen(hwnd, WM_APP, true).unwrap().unwrap();
        assert!(profile.listen(hwnd, WM_APP, true).unwrap().is_none());
        assert!(profile.request("get\nclear", false).is_err());
        assert!(profile.request(&"X".repeat(129), false).is_err());
        // An AppContainer sandbox has no grant in the protected DACL. Test
        // the denial explicitly. Maccy's desktop and MSIX executables run
        // with a normal user token, so they exercise the successful path.
        let app_container = unsafe {
            let mut handle = null_mut();
            succeeded(OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY,
                &mut handle,
            ))
            .unwrap();
            let token = owned(handle).unwrap();
            let mut value = 0u32;
            let mut n = 0;
            succeeded(GetTokenInformation(
                token.as_raw_handle(),
                TokenIsAppContainer,
                (&mut value as *mut u32).cast(),
                4,
                &mut n,
            ))
            .unwrap();
            value != 0
        };
        if app_container {
            let error = profile.client_pipe(false).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32));
            eprintln!("AppContainer denied. Run as the normal user for an authorized round trip.");
            drop(server);
            unsafe {
                DestroyWindow(hwnd);
            }
            return;
        }
        let response = format!("OK\n{}", "Épingle 📋".repeat(25000));
        for expected in ["OK\ntrue", &response, "ERROR\nmissing"] {
            let client = profile.clone();
            let call = thread::spawn(move || client.request("get 1", false));
            let (request, reply) = server.rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(request, "get 1");
            reply.send(expected.to_string()).unwrap();
            assert_eq!(call.join().unwrap().unwrap(), expected);
        }
        let stalled = profile.client_pipe(false).unwrap();
        let start = Instant::now();
        drop(server);
        assert!(start.elapsed() < Duration::from_secs(2));
        drop(stalled);
        unsafe {
            DestroyWindow(hwnd);
        }
    }
}
