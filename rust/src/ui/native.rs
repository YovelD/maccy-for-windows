//! Only the UI thread owns windows and GDI resources. The window procedure
//! never borrows the controller, even during synchronous re-entry from Win32.
use super::*;

pub const EVENT: u32 = WM_APP + 10;
pub const CHANGE: u32 = WM_APP + 11;
pub const RESIZE: u32 = WM_APP + 12;
pub const DEACTIVATE: u32 = WM_APP + 13;
pub const SAVE_SIZE: u32 = WM_APP + 14;
pub const ACTIVATE: u32 = WM_APP + 15;
pub const TRAY: u32 = WM_APP + 16;
pub const PIPE: u32 = WM_APP + 17;
pub const STACK: u32 = WM_APP + 18;
pub const WORK: u32 = WM_APP + 19;
pub const CLOSE: u32 = WM_APP + 20;
pub const THEME: u32 = WM_APP + 21;
pub const TRAY_CALLBACK: u32 = WM_APP + 22;
// MAKEINTRESOURCEW(1) matches winresource::WindowsResource::set_icon.
pub const APP_ICON: *const u16 = std::ptr::without_provenance(1);
pub const SEARCH: usize = 101;
pub const BODY: usize = 102;
pub const CLASS: &str = "Maccy.Rust.Picker";
pub const FORM: &str = "Maccy.Rust.Dialog";
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn from_wide(v: &[u16]) -> String {
    String::from_utf16_lossy(v.split(|x| *x == 0).next().unwrap())
}
pub fn xy(l: isize) -> (i32, i32) {
    (l as i16 as i32, (l >> 16) as i16 as i32)
}
pub fn px(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}
pub fn dip(v: i32, dpi: i32) -> i32 {
    (v * 96 + dpi / 2) / dpi
}
pub fn screen_rect(hwnd: HWND) -> RECT {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r);
        r
    }
}
pub fn client(hwnd: HWND) -> RECT {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        r
    }
}
pub fn visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}
pub fn show(hwnd: HWND, on: bool) {
    unsafe {
        ShowWindow(hwnd, if on { SW_SHOWNA } else { SW_HIDE });
    }
}
pub fn position(h: HWND, dpi: i32, x: i32, y: i32, w: i32, height: i32) {
    unsafe {
        SetWindowPos(
            h,
            null_mut(),
            px(x, dpi),
            px(y, dpi),
            px(w, dpi),
            px(height, dpi),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
pub fn text(h: HWND) -> String {
    unsafe {
        let mut v = vec![0; GetWindowTextLengthW(h) as usize + 1];
        let n = GetWindowTextW(h, v.as_mut_ptr(), v.len() as i32);
        String::from_utf16_lossy(&v[..n.max(0) as usize])
    }
}
pub fn set(h: HWND, s: &str) {
    unsafe {
        SetWindowTextW(h, wide(s).as_ptr());
    }
}
pub fn alert(owner: HWND, message: &str) {
    unsafe {
        MessageBoxW(
            owner,
            wide(t(message)).as_ptr(),
            w!("Maccy"),
            MB_ICONWARNING | MB_OK,
        );
    }
}
pub fn confirm(owner: HWND, message: &str) -> bool {
    unsafe {
        MessageBoxW(
            owner,
            wide(t(message)).as_ptr(),
            w!("Maccy"),
            MB_ICONQUESTION | MB_OKCANCEL | MB_DEFBUTTON2,
        ) == IDOK
    }
}
pub fn launch(owner: HWND, url: &str) {
    unsafe {
        ShellExecuteW(
            owner,
            w!("open"),
            wide(url).as_ptr(),
            null(),
            null(),
            SW_SHOW,
        );
    }
}

pub fn monitors() -> Vec<(String, RECT)> {
    unsafe extern "system" fn visit(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut info.monitorInfo) != 0 {
            (*(data as *mut Vec<(String, RECT)>))
                .push((from_wide(&info.szDevice), info.monitorInfo.rcWork));
        }
        1
    }
    let mut v = vec![];
    unsafe {
        EnumDisplayMonitors(null_mut(), null(), Some(visit), &mut v as *mut _ as isize);
    }
    v
}
pub fn workarea(m: HMONITOR) -> RECT {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(m, &mut info);
        info.rcWork
    }
}
pub fn area(h: HWND) -> RECT {
    unsafe { workarea(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) }
}
pub fn cursor() -> POINT {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        p
    }
}

pub fn make_font(height: i32, weight: i32, icon: bool, style: &str) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            (style == "Italic") as u32,
            (style == "Underline") as u32,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            ANTIALIASED_QUALITY as u32,
            0,
            if icon {
                w!("Segoe MDL2 Assets")
            } else if weight == 600 {
                w!("Segoe UI Semibold")
            } else {
                w!("Segoe UI")
            },
        )
    }
}
pub fn control(h: HWND, id: usize, class: &str, label: &str, style: u32, font: HFONT) -> HWND {
    unsafe {
        let child = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(label).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            h,
            id as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        SendMessageW(child, WM_SETFONT, font as usize, 0);
        child
    }
}
pub fn post(h: HWND, msg: u32, w: usize, l: isize) {
    unsafe {
        PostMessageW(h, msg, w, l);
    }
}
pub fn timer(h: HWND, id: usize, ms: u32) {
    unsafe {
        SetTimer(h, id, ms, None);
    }
}
pub fn stop(h: HWND, id: usize) {
    unsafe {
        KillTimer(h, id);
    }
}

#[derive(Default)]
pub struct Frame {
    pub buffer: Option<Buffer>,
    pub colors: Palette,
    pub dpi: i32,
    pub list: i32,
    pub keep: bool,
    pub min_height: i32,
    pub taskbar: u32,
    pub initial_size: Option<(i32, i32)>,
    pub content: (i32, i32, RECT),
    pub preview: bool,
}
thread_local! {pub static FRAME:std::cell::RefCell<Frame>=Default::default();}
pub struct Buffer {
    pub dc: HDC,
    bitmap: HBITMAP,
    pub old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
}
impl Buffer {
    pub fn create(h: HWND, width: i32, height: i32) -> Option<Self> {
        unsafe {
            let screen = GetDC(h);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            ReleaseDC(h, screen);
            if dc.is_null() || bitmap.is_null() {
                DeleteDC(dc);
                DeleteObject(bitmap);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                old,
                w: width,
                h: height,
            })
        }
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
/// Native EDIT owns input, selection, caret and IME. Draw the empty search
/// hint in the theme's muted foreground, including in high contrast.
pub unsafe extern "system" fn search_placeholder(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    let result = DefSubclassProc(h, msg, w, l);
    if matches!(msg, WM_PAINT | WM_PRINTCLIENT) && GetWindowTextLengthW(h) == 0 {
        let dc = if msg == WM_PAINT { GetDC(h) } else { w as HDC };
        if !dc.is_null() {
            let r = client(h);
            let mut origin = POINT::default();
            MapWindowPoints(h, GetParent(h), &mut origin, 1);
            FRAME.with_borrow(|f| {
                if let Some(b) = &f.buffer {
                    // Preserve the EDIT's native caret at its left margin.
                    let pad = px(2, f.dpi);
                    if r.right > pad
                        && origin.x >= 0
                        && origin.y >= 0
                        && origin.x + r.right <= b.w
                        && origin.y + r.bottom <= b.h
                    {
                        BitBlt(
                            dc,
                            pad,
                            0,
                            r.right - pad,
                            r.bottom,
                            b.dc,
                            origin.x + pad,
                            origin.y,
                            SRCCOPY,
                        );
                    }
                }
            });
            if msg == WM_PAINT {
                ReleaseDC(h, dc);
            }
        }
    }
    result
}
unsafe extern "system" fn picker(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(msg, WM_MEASUREITEM | WM_DRAWITEM | WM_MENUCHAR)
        && let Some(result) = shell::menu_message(h, msg, w, l)
    {
        return result;
    }
    match msg {
        WM_GETOBJECT => {
            if let Some(result) = accessibility::get_object(h, w, l) {
                return result;
            }
        }
        WM_NCCALCSIZE => return 0,
        WM_NCHITTEST => {
            let r = screen_rect(h);
            let (x, y) = xy(l);
            let (dpi, list) = FRAME.with_borrow(|f| (f.dpi.max(96), f.list));
            let x = dip(x - r.left, dpi);
            let y = dip(y - r.top, dpi);
            let right = x
                >= dip(r.right - r.left, dpi)
                    - if FRAME.with_borrow(|f| f.preview) {
                        10
                    } else {
                        5
                    };
            let bottom = y >= dip(r.bottom - r.top, dpi) - 5;
            return match (x < 5, right, y < 5, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT,
                (_, true, ..) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ if y < 41 && x < list - 108 => HTCAPTION,
                _ => HTCLIENT,
            } as isize;
        }
        WM_GETMINMAXINFO => {
            let (dpi, height) = FRAME.with_borrow(|f| (f.dpi.max(96), f.min_height.max(176)));
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: px(
                    FRAME.with_borrow(|f| if f.preview { f.list + 200 } else { 250 }),
                    dpi,
                ),
                y: px(height, dpi),
            };
            return 0;
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut paint);
            FRAME.with_borrow(|f| {
                if let Some(b) = &f.buffer {
                    BitBlt(dc, 0, 0, b.w, b.h, b.dc, 0, 0, SRCCOPY);
                }
            });
            EndPaint(h, &paint);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let (ink, bg) = FRAME.with_borrow(|f| {
                (
                    f.colors.ink,
                    if matches!(GetDlgCtrlID(l as HWND), 101 | 102) {
                        f.colors.field
                    } else {
                        f.colors.surface
                    },
                )
            });
            SetTextColor(w as HDC, ink);
            SetBkColor(w as HDC, bg);
            SetDCBrushColor(w as HDC, bg);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_COMMAND if w & 65535 == SEARCH && w >> 16 == EN_CHANGE as usize => {
            if l != 0 && GetDlgItem(h, SEARCH as i32) == l as HWND {
                InvalidateRect(l as HWND, null(), 1);
            }
            post(h, CHANGE, 0, 0);
        }
        WM_CLIPBOARDUPDATE => timer(h, CAPTURE, 35),
        TRAY_CALLBACK => {
            // The shell can enter this procedure synchronously. Defer controller
            // work to the message loop, using a distinct message to avoid reentry.
            post(h, TRAY, w, l);
            return 0;
        }
        WM_CLOSE => {
            post(h, CLOSE, 0, 0);
            return 0;
        }
        WM_SIZE if visible(h) => post(h, RESIZE, 0, 0),
        WM_ENTERSIZEMOVE => {
            let r = client(h);
            FRAME.with_borrow_mut(|f| f.initial_size = Some((r.right, r.bottom)));
        }
        WM_EXITSIZEMOVE => {
            let r = client(h);
            let (width, height) = FRAME
                .with_borrow_mut(|f| f.initial_size.take())
                .unwrap_or_default();
            post(
                h,
                SAVE_SIZE,
                (width != r.right) as usize | (((height != r.bottom) as usize) << 1),
                0,
            )
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => post(h, THEME, 0, 0),
        WM_DPICHANGED => {
            // SetWindowPos queries the minimum size synchronously.
            FRAME.with_borrow_mut(|f| f.dpi = (w & 0xffff) as i32);
            let r = *(l as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            post(h, RESIZE, 0, 0);
            return 0;
        }
        WM_ACTIVATE if w & 65535 == 0 => post(h, DEACTIVATE, 0, 0),
        WM_ACTIVATE if l != 0 => post(h, ACTIVATE, 0, l),
        WM_MOUSEACTIVATE if FRAME.with_borrow(|f| f.keep) => {
            let target = clipboard::foreground();
            if target != h && !target.is_null() {
                post(h, ACTIVATE, 0, target as isize);
                let mut pt = cursor();
                ScreenToClient(h, &mut pt);
                if l == ((WM_LBUTTONDOWN << 16) | HTCLIENT) as isize
                    && FRAME.with_borrow(|f| {
                        let (x, y) = (dip(pt.x, f.dpi.max(96)), dip(pt.y, f.dpi.max(96)));
                        let (top, bottom, button) = f.content;
                        x < f.list && ((top..bottom).contains(&y) || contains(button, x, y))
                    })
                {
                    return MA_NOACTIVATE as isize;
                }
            }
        }
        WM_ENDSESSION if w != 0 => PostQuitMessage(0),
        _ if msg >= 0xc000 && msg == FRAME.with_borrow(|f| f.taskbar) => post(h, THEME, 1, 0),
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_CLOSE => {
            post(h, EVENT, IDCANCEL as usize, 0);
            0
        }
        WM_COMMAND => {
            post(h, EVENT, w, l);
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
pub fn window() -> Result<HWND> {
    unsafe {
        InitCommonControls();
        let module = GetModuleHandleW(null());
        for (name, main) in [(CLASS, true), (FORM, false)] {
            let class = wide(name);
            let info = WNDCLASSW {
                lpfnWndProc: if main { Some(picker) } else { Some(dialog) },
                hInstance: module,
                style: if main { CS_DROPSHADOW } else { 0 },
                lpszClassName: class.as_ptr(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hIcon: LoadIconW(module, APP_ICON),
                hbrBackground: if main {
                    null_mut()
                } else {
                    GetSysColorBrush(COLOR_BTNFACE)
                },
                ..Default::default()
            };
            if RegisterClassW(&info) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(io::Error::last_os_error().into());
            }
        }
        FRAME.with_borrow_mut(|f| f.taskbar = RegisterWindowMessageW(w!("TaskbarCreated")));
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            wide(CLASS).as_ptr(),
            w!("Maccy"),
            WS_POPUP | WS_THICKFRAME | WS_CLIPCHILDREN,
            0,
            0,
            450,
            360,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let corner = 2u32;
        DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const _ as _,
            4,
        );
        Ok(h)
    }
}
