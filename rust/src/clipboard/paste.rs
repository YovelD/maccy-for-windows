//! Foreground-safe paste and the short-lived Ctrl+V listener for paste stacks.
//! The hook never reads clipboard contents or forwards unrelated keystrokes
//! to the application. No hook is installed during ordinary clipboard use.
use super::{ClipError, Window, is_current};
use std::{cell::Cell, ptr, thread, time::Duration};
use windows::Win32::UI::WindowsAndMessaging as win;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const REPLAY_TAG: usize = 0x4D435956;
const TICK: Duration = Duration::from_millis(20);

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

fn other_modifiers() -> bool {
    [VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held)
}

pub fn foreground() -> HWND {
    let mut name = [0u16; 128];
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() || unsafe { IsWindow(window) } == 0 {
        return ptr::null_mut();
    }
    let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    match String::from_utf16_lossy(&name[..len as usize]).as_str() {
        "Shell_TrayWnd"
        | "Shell_SecondaryTrayWnd"
        | "NotifyIconOverflowWindow"
        | "TopLevelWindowForOverflowXamlIsland" => ptr::null_mut(),
        _ => window,
    }
}

pub fn focused_control(window: HWND) -> HWND {
    if window.is_null() {
        return ptr::null_mut();
    }
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let id = win::GetWindowThreadProcessId(Window(window), None);
        if id != 0 && GetGUIThreadInfo(id, &mut info) != 0 {
            info.hwndFocus
        } else {
            ptr::null_mut()
        }
    }
}

fn input(key: VIRTUAL_KEY, release: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: if release { KEYEVENTF_KEYUP } else { 0 },
                dwExtraInfo: REPLAY_TAG,
                ..Default::default()
            },
        },
    }
}

fn send_paste(control_held: bool) -> bool {
    let keys = [
        input(VK_CONTROL, false),
        input(VK_V, false),
        input(VK_V, true),
        input(VK_CONTROL, true),
    ];
    let strokes = if control_held { &keys[1..3] } else { &keys[..] };
    let sent = unsafe {
        SendInput(
            strokes.len() as u32,
            strokes.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    sent as usize == strokes.len()
}

/// Run on a worker thread. Never steal focus or send Ctrl+V after another
/// window took over, the clipboard changed, or modifiers remained pressed.
pub fn paste(target: HWND, previous_focus: HWND, generation: u32, allow_ctrl: bool) -> bool {
    if target.is_null() {
        return false;
    }
    thread::sleep(if previous_focus.is_null() {
        TICK
    } else {
        TICK * 6
    });
    for _ in 0..25 {
        if !unsafe { GetForegroundWindow() }.is_null() {
            break;
        }
        thread::sleep(TICK);
    }
    for _ in 0..60 {
        if unsafe { GetForegroundWindow() } != target || !is_current(generation) {
            return false;
        }
        let focus_ready = previous_focus.is_null()
            || !unsafe { win::IsWindow(Some(Window(previous_focus))) }.as_bool()
            || focused_control(target) == previous_focus;
        let ctrl = held(VK_CONTROL);
        if focus_ready && (allow_ctrl || !ctrl) && !other_modifiers() {
            return unsafe { GetForegroundWindow() } == target
                && is_current(generation)
                && send_paste(ctrl);
        }
        thread::sleep(TICK);
    }
    false
}

#[derive(Clone, Copy, Default)]
struct Pending {
    pressed: Option<(HWND, bool)>,
    outstanding: usize,
}

impl Pending {
    // Let the first physical press reach its destination. Suppress key
    // repeats and replay only an overlapping press once staging completes.
    fn key(&mut self, up: bool, ctrl_only: bool, target: HWND) -> (bool, Option<(HWND, bool)>) {
        if let Some((dest, deferred)) = self.pressed {
            if !up {
                return (true, None);
            }
            self.pressed = None;
            self.outstanding = self.outstanding.saturating_add(1);
            return (deferred, Some((dest, deferred)));
        }
        if !up && ctrl_only && !target.is_null() {
            let deferred = self.outstanding > 0;
            self.pressed = Some((target, deferred));
            return (deferred, None);
        }
        (false, None)
    }
}

#[derive(Clone, Copy)]
struct Listener {
    owner: HWND,
    message: u32,
    pending: Pending,
}

thread_local! {
    static LISTENER: Cell<Option<Listener>> = const { Cell::new(None) };
}

// WH_KEYBOARD_LL executes on the installing thread; no cross-thread access
// to UI state, waits or expensive operations are permitted in this callback.
unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && l != 0 {
        let event = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if event.vkCode == u32::from(VK_V)
            && event.dwExtraInfo != REPLAY_TAG
            && let Some(mut listener) = LISTENER.get()
        {
            let up = event.flags & LLKHF_UP != 0;
            let ctrl_only = !up && held(VK_CONTROL) && !other_modifiers();
            let target = if ctrl_only {
                unsafe { GetForegroundWindow() }
            } else {
                ptr::null_mut()
            };
            let (block, post) = listener.pending.key(up, ctrl_only, target);
            if let Some((dest, replay)) = post
                && unsafe {
                    PostMessageW(
                        listener.owner,
                        listener.message,
                        dest as usize,
                        replay as isize,
                    )
                } == 0
            {
                listener.pending.outstanding = listener.pending.outstanding.saturating_sub(1);
            }
            LISTENER.set(Some(listener));
            if block {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(ptr::null_mut(), code, w, l) }
}

pub struct PasteHook(HHOOK);

impl PasteHook {
    /// Posts (destination HWND, replay needed) in wParam/lParam. Process
    /// notifications in order, then call advanced once for each notification.
    pub fn install(owner: HWND, message: u32) -> Result<Self, ClipError> {
        if owner.is_null() || LISTENER.get().is_some() {
            return Err(ClipError::invalid());
        }
        let handle = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(on_key),
                GetModuleHandleW(ptr::null()),
                0,
            )
        };
        if handle.is_null() {
            return Err(ClipError::last());
        }
        LISTENER.set(Some(Listener {
            owner,
            message,
            pending: Pending::default(),
        }));
        Ok(Self(handle))
    }

    /// For an automatic first paste, reserve the staging slot before calling
    /// paste(). An overlapping physical Ctrl+V will then be replayed as well.
    pub fn advancing(&self) {
        if let Some(mut listener) = LISTENER.get() {
            listener.pending.outstanding = listener.pending.outstanding.saturating_add(1);
            LISTENER.set(Some(listener));
        }
    }

    pub fn advanced(&self) {
        if let Some(mut listener) = LISTENER.get() {
            listener.pending.outstanding = listener.pending.outstanding.saturating_sub(1);
            LISTENER.set(Some(listener));
        }
    }
}

impl Drop for PasteHook {
    fn drop(&mut self) {
        LISTENER.set(None);
        unsafe {
            UnhookWindowsHookEx(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_stack_presses_and_key_repeats() {
        let mut pending = Pending::default();
        let a = ptr::dangling_mut::<u8>().cast();
        let b = ptr::dangling_mut::<u16>().cast();
        assert_eq!(pending.key(false, false, a), (false, None));
        assert_eq!(pending.key(false, true, a), (false, None));
        assert_eq!(pending.key(false, true, a), (true, None));
        assert_eq!(pending.key(true, false, b), (false, Some((a, false))));
        assert_eq!(pending.key(false, true, b), (true, None));
        assert_eq!(pending.key(true, true, b), (true, Some((b, true))));
        assert_eq!(pending.outstanding, 2);
        assert_eq!(pending.key(true, true, a), (false, None));
    }
}
