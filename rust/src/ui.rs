//! Win32 presentation layer. The main message loop is the only owner of
//! mutable history. Worker results arrive through channels, never LPARAM pointers.
#![allow(unsafe_op_in_unsafe_fn, clippy::too_many_arguments)]
use crate::{
    actions, clipboard, integration, ipc,
    localization::{self, t},
    model::*,
    search,
    shortcut::{self, ACTIONS, Chord},
    storage::History,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    mem::size_of,
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
    time::Duration,
};
use uuid::Uuid;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW},
        UI::{
            Controls::*, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
    w,
};
mod accessibility;
#[cfg(test)]
mod bench;
mod controller;
mod dialogs;
mod glyphs;
mod native;
mod paint;
mod picker;
mod preview;
mod rows;
mod settings;
mod shell;
mod smart;
mod source_icons;
mod tips;
mod vector;
use dialogs::Form;
use native::*;
use paint::*;
use preview::Preview;
use rows::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CAPTURE: usize = 1;
const UPKEEP: usize = 2;
const PREVIEW: usize = 3;
const UPDATE: usize = 4;
const STAGE: usize = 5;
const HOVER: usize = 6;
const RELEASE_FRAME: usize = 7;
const ENLARGE: usize = 8;
const DETAIL: usize = 9;

#[derive(PartialEq, Eq)]
struct Opening {
    revision: u64,
    destination: String,
    dpi: i32,
    width: i32,
    height: i32,
    keep: bool,
    options: Preferences,
}

struct Stack {
    hook: clipboard::PasteHook,
    items: VecDeque<Uuid>,
    templates: HashMap<Uuid, Clip>,
    plain: bool,
    generation: u32,
    staging: bool,
    pending: VecDeque<(usize, bool)>,
}
enum Job {
    Preview(preview::Completion),
    Thumbnail(Uuid, i32, Option<Pixels>),
    Ocr(Box<Entry>, Option<String>),
    Update(String, Option<(String, String)>),
    Pasted {
        generation: u32,
        stack: bool,
        delivered: bool,
    },
}
struct App {
    tip: Option<tips::Tip>,
    current: Option<Uuid>,
    h: HWND,
    query: HWND,
    body: HWND,
    font: HFONT,
    history: History,
    server: Option<ipc::Server>,
    packaged: bool,
    rows: Rows,
    colors: Palette,
    layout: Layout,
    cache: PaintCache,
    opening: Option<Opening>,
    enlarging: bool,
    keep: bool,
    focus: i32,
    pressed: Option<(Hit, i32, i32)>,
    pointer: (i32, i32),
    target: HWND,
    target_control: HWND,
    hotkey: i32,
    tray: Option<Icon>,
    tray_visible: bool,
    seen: u32,
    skip: bool,
    attempts: u8,
    stack: Option<Stack>,
    preview: Option<Preview>,
    details: preview::Pipeline,
    manual: Option<bool>,
    original_width: i32,
    sender: mpsc::Sender<Job>,
    receiver: mpsc::Receiver<Job>,
    indexing: bool,
    attempted: HashSet<Uuid>,
    checking: bool,
    testing: bool,
}
impl App {
    fn new(h: HWND, history: History, server: Option<ipc::Server>, packaged: bool) -> Result<Self> {
        unsafe {
            let p = &history.options;
            localization::set_language(Some(&p.language));
            let dpi = GetDpiForWindow(h).max(96) as i32;
            let font = make_font(px(13, dpi), 400, false, "");
            let query = control(
                h,
                SEARCH,
                "EDIT",
                "",
                ES_AUTOHSCROLL as u32 | WS_TABSTOP,
                font,
            );
            let body = control(
                h,
                BODY,
                "EDIT",
                "",
                (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32 | WS_VSCROLL | WS_TABSTOP,
                font,
            );
            if query.is_null() || body.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            show(body, false);
            SendMessageW(query, EM_LIMITTEXT, 4096, 0);
            SetWindowSubclass(query, Some(native::search_placeholder), 1, 0);
            let colors = Palette::load(&p.theme);
            let (sender, receiver) = mpsc::channel();
            let testing = server.is_none();
            Ok(Self {
                h,
                query,
                body,
                font,
                history,
                server,
                packaged,
                rows: Rows::default(),
                colors,
                layout: Layout {
                    dpi,
                    ..Default::default()
                },
                cache: PaintCache::default(),
                opening: None,
                enlarging: false,
                keep: false,
                focus: 0,
                pressed: None,
                pointer: (-1, -1),
                target: null_mut(),
                target_control: null_mut(),
                hotkey: 0,
                tray: None,
                tray_visible: false,
                seen: if testing { 0 } else { clipboard::sequence() },
                skip: false,
                attempts: 0,
                stack: None,
                preview: None,
                details: preview::Pipeline::default(),
                manual: None,
                original_width: 0,
                sender,
                receiver,
                indexing: false,
                attempted: HashSet::new(),
                checking: false,
                testing,
                current: None,
                tip: None,
            })
        }
    }
    fn initialize(&mut self) -> Result<()> {
        unsafe {
            if AddClipboardFormatListener(self.h) == 0 {
                return Err(io::Error::last_os_error().into());
            }
            self.history.transfers.clean(false);
            timer(self.h, UPKEEP, 30000);
            let chord = Chord::opening(&self.history.options);
            if chord.0 != 0
                && RegisterHotKey(self.h, 1, chord.1 | MOD_NOREPEAT, chord.0.into()) != 0
            {
                self.hotkey = 1
            }
            self.sync_tray(true);
            if chord.0 != 0 && self.hotkey == 0 {
                self.notice("The opening shortcut is in use. Choose another in Preferences.");
            }
            // Legacy .NET filters may use expressions unsupported by regex.
            // The capture policy fails closed until the user updates them.
            if !clipboard::valid_patterns(&self.history.options.patterns) {
                self.error(&io::Error::other(t("Invalid regular expression.")));
            }
            self.auto_update();
            self.index_next();
            Ok(())
        }
    }
    fn error(&self, e: &dyn std::error::Error) {
        let message = e.to_string();
        if self.testing {
            eprintln!("{message}")
        } else if self.tray_visible {
            self.notice(&message)
        } else {
            alert(self.h, &message)
        }
    }
    fn dispatch(&mut self, m: &MSG, modal: bool) -> Result<bool> {
        unsafe {
            let (msg, w, l) = (m.message, m.wParam, m.lParam);
            if !modal
                && matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN)
                && visible(self.h)
                && (m.hwnd == self.h || IsChild(self.h, m.hwnd) != 0)
            {
                self.reset_tip();
                let chord = Chord::current(w as u16);
                // Holding the mark shortcut must not toggle the row repeatedly.
                if l & (1 << 30) != 0 && chord == shortcut::gesture(5, &self.history.options) {
                    return Ok(true);
                }
                return self.key(chord);
            }
            if m.hwnd == self.h {
                match msg {
                    WM_TIMER => match w {
                        RELEASE_FRAME => {
                            stop(self.h, RELEASE_FRAME);
                            if !visible(self.h) {
                                self.invalidate_opening();
                            }
                        }
                        ENLARGE => {
                            stop(self.h, ENLARGE);
                            self.enlarge_next();
                        }
                        HOVER => {
                            if !modal {
                                self.hover()
                            } else {
                                self.reset_tip()
                            }
                        }
                        CAPTURE => {
                            stop(self.h, CAPTURE);
                            self.capture()?;
                        }
                        UPKEEP => {
                            self.history.transfers.clean(false);
                            self.expire()?;
                        }
                        PREVIEW => {
                            stop(self.h, PREVIEW);
                            if !modal
                                && visible(self.h)
                                && self.manual.is_none()
                                && self.preview.is_none()
                                && self.history.options.auto_preview
                                && !self.history.options.presentation_mode
                            {
                                self.show_preview()?;
                                self.draw();
                            }
                        }
                        DETAIL => {
                            stop(self.h, DETAIL);
                            self.request_detail()?;
                        }
                        UPDATE => self.auto_update(),
                        STAGE => {
                            stop(self.h, STAGE);
                            if let Err(err) = self.stage() {
                                self.cancel_stack();
                                return Err(err);
                            }
                        }
                        _ => {}
                    },
                    WM_CLIPBOARDUPDATE => {
                        self.attempts = 0;
                        timer(self.h, CAPTURE, 35);
                    }
                    WORK => self.finish_jobs()?,
                    PIPE => {
                        while let Some((command, return_to)) =
                            self.server.as_ref().and_then(ipc::Server::try_recv)
                        {
                            let answer = if modal {
                                "ERROR\nMaccy is busy.".into()
                            } else {
                                match self.command(&command) {
                                    Ok(v) => format!("OK\n{v}"),
                                    Err(e) => format!("ERROR\n{e}"),
                                }
                            };
                            let _ = return_to.send(answer);
                        }
                    }
                    STACK => self.advance(w as HWND, l != 0, null_mut())?,
                    THEME => {
                        self.invalidate_opening();
                        self.colors = Palette::load(&self.history.options.theme);
                        if w == 1 {
                            self.tray_visible = false
                        }
                        self.sync_tray(true);
                        if visible(self.h) {
                            self.draw()
                        }
                    }
                    _ if modal => return Ok(false),
                    accessibility::SELECT => {
                        if let Some(index) = accessibility::selection(self, w) {
                            self.select(index, false)?;
                        }
                    }
                    WM_HOTKEY if w as i32 == self.hotkey && self.hotkey != 0 => {
                        if visible(self.h) {
                            self.dismiss(true)
                        } else {
                            self.open()?
                        }
                    }
                    TRAY => self.tray_click(l as u32)?,
                    CLOSE => self.dismiss(true),
                    RESIZE => {
                        if visible(self.h) {
                            let r = client(self.h);
                            let dpi = GetDpiForWindow(self.h).max(96) as i32;
                            if self.layout.dpi != dpi
                                || self.layout.w != dip(r.right, dpi)
                                || self.layout.h != dip(r.bottom, dpi)
                                || FRAME.with_borrow(|f| {
                                    f.buffer
                                        .as_ref()
                                        .is_none_or(|b| (b.w, b.h) != (r.right, r.bottom))
                                })
                            {
                                self.relayout();
                                self.draw()
                            }
                        }
                    }
                    SAVE_SIZE => self.save_size(w)?,
                    ACTIVATE => {
                        if self.keep
                            && visible(self.h)
                            && l != 0
                            && l as HWND != self.h
                            && IsWindow(l as HWND) != 0
                            && (GetForegroundWindow() == self.h
                                || GetForegroundWindow() == l as HWND)
                        {
                            self.destination(l as HWND);
                            self.refresh(self.selected_id())?;
                        }
                    }
                    DEACTIVATE => {
                        if visible(self.h) && GetForegroundWindow() != self.h {
                            self.reset_tip();
                            if !self.keep {
                                self.dismiss(false)
                            } else if self.history.options.presentation_mode {
                                self.rows.hovered = None;
                                self.manual = None;
                                self.hide_preview();
                                self.draw();
                            }
                        }
                    }
                    CHANGE => {
                        if visible(self.h) {
                            let query = text(self.query);
                            if self.rows.query != query {
                                self.rows.query = query;
                                self.focus = 0;
                                self.refresh(None)?;
                            }
                        }
                    }
                    WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEWHEEL
                    | WM_MOUSELEAVE | WM_CAPTURECHANGED
                        if visible(self.h) =>
                    {
                        self.mouse(msg, w, l)?
                    }
                    _ => return Ok(false),
                }
                return Ok(true);
            }
            if !modal && msg == WM_MOUSEWHEEL && m.hwnd == self.query {
                self.mouse(msg, w, l)?;
                return Ok(true);
            }
            Ok(false)
        }
    }
    fn run(&mut self) -> Result<()> {
        unsafe {
            self.initialize()?;
            let mut m = MSG::default();
            loop {
                match GetMessageW(&mut m, null_mut(), 0, 0) {
                    0 => break,
                    -1 => return Err(io::Error::last_os_error().into()),
                    _ => {}
                }
                match self.dispatch(&m, false) {
                    Ok(false) => {
                        TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    Err(e) => self.error(e.as_ref()),
                    _ => {}
                }
            }
            if self.history.options.clear_on_quit {
                self.clear(false)?
            }
            Ok(())
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        accessibility::clear();
        unsafe {
            self.reset_tip();
            self.cancel_stack();
            self.remove_tray();
            if self.hotkey != 0 {
                UnregisterHotKey(self.h, self.hotkey);
            }
            if !self.testing {
                RemoveClipboardFormatListener(self.h);
            }
            self.history.transfers.clean(true);
            DestroyWindow(self.h);
            DeleteObject(self.font);
            FRAME.with_borrow_mut(|f| f.buffer = None);
        }
    }
}
pub fn start() -> Result<()> {
    unsafe {
        let profile = ipc::Profile::current()?;
        let h = window()?;
        let background = std::env::args_os().any(|a| a == "--background");
        let Some(server) = profile.listen(h, PIPE, background)? else {
            DestroyWindow(h);
            return Ok(());
        };
        let history = if let Some(source) = &profile.legacy {
            History::open_or_import(&profile.path, source)?
        } else {
            History::open(&profile.path)?
        };
        App::new(h, history, Some(server), profile.packaged)?.run()
    }
}
