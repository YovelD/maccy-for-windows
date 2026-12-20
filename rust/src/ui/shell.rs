use super::*;
use std::{cell::RefCell, rc::Rc};
use windows_sys::Win32::UI::Accessibility::{MSAA_MENU_SIG, MSAAMENUINFO};
pub const THEMES: [&str; 5] = ["System", "Light", "Dark", "Sage", "Plum"];
fn copy_text(buf: &mut [u16], s: &str) {
    let n = buf.len() - 1;
    for (c, v) in s.encode_utf16().zip(buf[..n].iter_mut()) {
        *v = c
    }
    if (0xd800..=0xdbff).contains(&buf[n - 1]) {
        buf[n - 1] = 0
    }
}
pub(super) fn tray_icon(name: &str) -> Icon {
    unsafe {
        macro_rules! source {
            ($id:literal) => {
                if light("SystemUsesLightTheme") {
                    include_bytes!(concat!("../../../Assets/Tray/", $id, ".light.png")).as_slice()
                } else {
                    include_bytes!(concat!("../../../Assets/Tray/", $id, ".dark.png")).as_slice()
                }
            };
        }
        let picture = match name {
            "Clipboard" => source!("Clipboard"),
            "Scissors" => source!("Scissors"),
            "Paperclip" => source!("Paperclip"),
            _ => &[],
        };
        if !picture.is_empty() {
            let h = CreateIconFromResourceEx(
                picture.as_ptr(),
                picture.len() as u32,
                1,
                0x30000,
                32,
                32,
                LR_DEFAULTCOLOR,
            );
            if !h.is_null() {
                return Icon(h);
            }
        }
        Icon(CopyIcon(LoadIconW(GetModuleHandleW(null()), APP_ICON)))
    }
}
struct Menu(HMENU);
impl Menu {
    fn new() -> Self {
        Self(unsafe { CreatePopupMenu() })
    }
    fn add(&self, id: usize, label: &str, checked: bool, enabled: bool) {
        unsafe {
            AppendMenuW(
                self.0,
                MF_STRING
                    | if checked { MF_CHECKED } else { 0 }
                    | if enabled { 0 } else { MF_GRAYED },
                id,
                wide(label).as_ptr(),
            );
        }
    }
    fn separator(&self) {
        unsafe {
            AppendMenuW(self.0, MF_SEPARATOR, 0, null());
        }
    }
    fn pick(&self, h: HWND, p: POINT) -> usize {
        unsafe {
            SetForegroundWindow(h);
            let id = TrackPopupMenu(
                self.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_RIGHTALIGN,
                p.x,
                p.y,
                0,
                h,
                null(),
            );
            post(h, WM_NULL, 0, 0);
            id as usize
        }
    }
}
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}

// Keep native menus for hit testing, focus, keyboard navigation and scrolling.
// Windows exposes the MSAAMENUINFO at dwItemData to assistive technology even
// though the picker draws the entire entry. The tray uses plain menu strings.
struct MenuRow {
    id: usize,
    title: Vec<u16>,
    accessible: MSAAMENUINFO,
    checked: bool,
    enabled: bool,
    accent: Option<u32>,
}
impl MenuRow {
    fn new(id: usize, label: &str, checked: bool, enabled: bool, accent: Option<u32>) -> Self {
        let mut title = wide(label);
        let accessible = MSAAMENUINFO {
            dwMSAASignature: MSAA_MENU_SIG as u32,
            cchWText: title.len() as u32 - 1,
            pszWText: title.as_mut_ptr(),
        };
        Self {
            id,
            title,
            accessible,
            checked,
            enabled,
            accent,
        }
    }

    fn parts(&self) -> (&[u16], &[u16]) {
        let mut parts = self.title[..self.title.len() - 1].splitn(2, |&c| c == 9);
        let label = parts.next().unwrap_or_default();
        let key = if self.checked {
            &[0x2713][..]
        } else {
            parts.next().unwrap_or_default()
        };
        (label, key)
    }

    fn data(&self) -> usize {
        std::ptr::from_ref(&self.accessible) as usize
    }
}

// Rasterize at the menu's physical DPI. Only boundary pixels need
// subpixel coverage. Blend against the actual (possibly hovered) row,
// so the edge stays smooth on dark and high-contrast backgrounds too.
fn rounded_fill(dc: HDC, area: RECT, radius: f32, ink: u32, surface: u32) {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let (half_w, half_h) = (w as f32 * 0.5, h as f32 * 0.5);
    let r = radius.min(half_w).min(half_h);
    let fg = ink.to_le_bytes();
    let bg = surface.to_le_bytes();
    let mut bytes = vec![0u8; w as usize * h as usize * 4];
    for (i, pixel) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % w as usize) as f32 + 0.5;
        let y = (i / w as usize) as f32 + 0.5;
        let dx = ((x - half_w).abs() - (half_w - r)).max(0.);
        let dy = ((y - half_h).abs() - (half_h - r)).max(0.);
        let coverage = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
        for c in 0..3 {
            pixel[2 - c] = (bg[c] as f32 + coverage * (fg[c] as f32 - bg[c] as f32)).round() as u8;
        }
        pixel[3] = 255;
    }
    Pixels { w, h, bytes }.draw(dc, area.left, area.top, w, h, false);
}

struct MenuPaint {
    owner: HWND,
    handle: HMENU,
    rows: Vec<MenuRow>,
    colors: Palette,
    dpi: i32,
    label: HFONT,
    key: HFONT,
    background: HBRUSH,
    rtl: bool,
}

impl Drop for MenuPaint {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.label);
            DeleteObject(self.key);
            DeleteObject(self.background);
        }
    }
}

// TrackPopupMenu runs a nested message loop. Share only this immutable
// snapshot with the window procedure, never a borrow of the App.
thread_local! {
    static ACTIVE_MENU: RefCell<Option<Rc<MenuPaint>>> = const { RefCell::new(None) };
}

impl MenuPaint {
    fn pick(owner: HWND, point: POINT, rows: Vec<MenuRow>, colors: Palette, dpi: i32) -> usize {
        let menu = Menu::new();
        let paint = Self::install(&menu, owner, rows, colors, dpi);
        let previous = ACTIVE_MENU.replace(Some(paint.clone()));
        let choice = menu.pick(owner, point);
        drop(menu); // Windows no longer holds the brush or the accessible names.
        ACTIVE_MENU.replace(previous);
        choice
    }

    fn install(
        menu: &Menu,
        owner: HWND,
        rows: Vec<MenuRow>,
        colors: Palette,
        dpi: i32,
    ) -> Rc<Self> {
        let paint = Rc::new(Self {
            owner,
            handle: menu.0,
            rows,
            colors,
            dpi,
            label: make_font(px(13, dpi), 400, false, ""),
            key: make_font(px(12, dpi), 400, false, ""),
            background: unsafe { CreateSolidBrush(colors.surface) },
            rtl: localization::rtl(),
        });
        unsafe {
            let info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as u32,
                fMask: MIM_STYLE | MIM_BACKGROUND,
                dwStyle: MNS_NOCHECK,
                hbrBack: paint.background,
                ..Default::default()
            };
            SetMenuInfo(menu.0, &info);
            for row in &paint.rows {
                let flags = MF_OWNERDRAW
                    | if row.id == 0 { MF_SEPARATOR } else { 0 }
                    | if row.checked { MF_CHECKED } else { 0 }
                    | if row.enabled { 0 } else { MF_GRAYED };
                AppendMenuW(
                    menu.0,
                    flags,
                    row.id,
                    std::ptr::from_ref(&row.accessible).cast(),
                );
            }
        }
        paint
    }

    fn edge(&self, index: usize) -> (i32, i32) {
        let n = px(5, self.dpi);
        (
            if index == 0 { n } else { 0 },
            if index + 1 == self.rows.len() { n } else { 0 },
        )
    }

    unsafe fn extent(dc: HDC, font: HFONT, value: &[u16]) -> SIZE {
        let mut size = SIZE::default();
        if !value.is_empty() {
            SelectObject(dc, font);
            GetTextExtentPoint32W(dc, value.as_ptr(), value.len() as i32, &mut size);
        }
        size
    }

    unsafe fn measure(&self, index: usize, item: &mut MEASUREITEMSTRUCT) {
        let d = |n| px(n, self.dpi);
        let row = &self.rows[index];
        if row.id == 0 {
            item.itemWidth = 1;
            item.itemHeight = d(9) as u32;
            return;
        }
        let dc = GetDC(self.owner);
        let old = SaveDC(dc);
        let (title, key) = row.parts();
        let a = Self::extent(dc, self.label, title);
        let b = Self::extent(dc, self.key, key);
        RestoreDC(dc, old);
        ReleaseDC(self.owner, dc);
        let (top, bottom) = self.edge(index);
        // HistoryMenu: 1 border + 4 padding. HistoryAction: 10 horizontal
        // padding, 20 before the gesture and 14 + 9 for a theme swatch.
        item.itemWidth =
            (d(50) + a.cx + b.cx + if row.accent.is_some() { d(23) } else { 0 }) as u32;
        item.itemHeight = (a.cy.max(b.cy).max(d(16)) + d(12) + top + bottom) as u32;
    }

    unsafe fn draw(&self, index: usize, item: &DRAWITEMSTRUCT) {
        let (dc, r) = (item.hDC, item.rcItem);
        let old = SaveDC(dc);
        if old == 0 {
            return;
        }
        SelectObject(dc, GetStockObject(NULL_PEN));
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SetBkMode(dc, TRANSPARENT as i32);
        let d = |n| px(n, self.dpi);
        let row = &self.rows[index];
        let c = self.colors;
        let (top, bottom) = self.edge(index);
        let rect = |x, y| RECT {
            left: r.left + x,
            right: r.right - x,
            top: r.top + top.min(y),
            bottom: r.bottom - bottom.min(y),
        };
        let fill = |area: RECT, color| {
            SetDCBrushColor(dc, color);
            FillRect(dc, &area, GetStockObject(DC_BRUSH));
        };
        fill(r, c.line);
        fill(rect(d(1), d(1)), c.surface);
        let mut area = rect(d(5), d(5));
        let mid = (area.top + area.bottom) / 2;
        if row.id == 0 {
            fill(
                RECT {
                    top: mid,
                    bottom: mid + d(1),
                    ..area
                },
                c.line,
            );
            RestoreDC(dc, old);
            return;
        }
        let selected = item.itemState & ODS_SELECTED != 0;
        if selected {
            rounded_fill(dc, area, d(5) as f32, c.selection, c.surface);
        }
        let mut ink = if selected { c.selected } else { c.ink };
        if item.itemState & (ODS_DISABLED | ODS_GRAYED) != 0 {
            ink = if c.line == c.ink {
                GetSysColor(COLOR_GRAYTEXT)
            } else {
                disabled_ink(ink, if selected { c.selection } else { c.surface })
            };
        }
        SetTextColor(dc, ink);
        area.left += d(10);
        area.right -= d(10);
        if let Some(color) = row.accent {
            let x = if self.rtl {
                area.right - d(14)
            } else {
                area.left
            };
            let size = d(14);
            let y = (area.top + area.bottom - size) / 2;
            rounded_fill(
                dc,
                RECT {
                    left: x,
                    top: y,
                    right: x + size,
                    bottom: y + size,
                },
                size as f32 * 0.5,
                color,
                if selected { c.selection } else { c.surface },
            );
            if self.rtl {
                area.right -= d(23);
            } else {
                area.left += d(23);
            }
        }
        let (label, key) = row.parts();
        let flags = DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
        if !key.is_empty() {
            let width = Self::extent(dc, self.key, key).cx;
            // DrawTextW only modifies the text with DT_MODIFYSTRING.
            DrawTextW(
                dc,
                key.as_ptr().cast_mut(),
                key.len() as i32,
                &mut area,
                flags | if self.rtl { DT_LEFT } else { DT_RIGHT },
            );
            if self.rtl {
                area.left += width + d(20);
            } else {
                area.right -= width + d(20);
            }
        }
        SelectObject(dc, self.label);
        DrawTextW(
            dc,
            label.as_ptr().cast_mut(),
            label.len() as i32,
            &mut area,
            flags
                | if self.rtl {
                    DT_RIGHT | DT_RTLREADING
                } else {
                    DT_LEFT
                },
        );
        RestoreDC(dc, old);
    }

    fn initial(&self, key: u16) -> Option<LRESULT> {
        let key = char::from_u32(key.into())?.to_lowercase().next()?;
        let mut matches = self.rows.iter().enumerate().filter_map(|(i, row)| {
            if !row.enabled {
                return None;
            }
            let ch = char::from_u32((*row.title.first()?).into())?;
            (ch.to_lowercase().next()? == key).then_some(i)
        });
        let first = matches.next()?;
        let Some(second) = matches.next() else {
            return Some(((MNC_EXECUTE << 16) | first as u32) as LRESULT);
        };
        let current = (0..self.rows.len()).find(|&i| unsafe {
            GetMenuState(self.handle, i as u32, MF_BYPOSITION) & MF_HILITE != 0
        });
        let next = [first, second]
            .into_iter()
            .chain(matches)
            .find(|&i| current.is_none_or(|selected| i > selected))
            .unwrap_or(first);
        Some(((MNC_SELECT << 16) | next as u32) as LRESULT)
    }
}

fn disabled_ink(ink: u32, surface: u32) -> u32 {
    let blend = |n: u32| ((((ink >> n) & 255) * 55 + ((surface >> n) & 255) * 45 + 50) / 100) << n;
    blend(0) | blend(8) | blend(16)
}

pub(super) fn menu_message(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_MEASUREITEM | WM_DRAWITEM | WM_MENUCHAR) || l == 0 {
        return None;
    }
    let paint = ACTIVE_MENU.with_borrow(Clone::clone)?;
    if h != paint.owner {
        return None;
    }
    if msg == WM_MENUCHAR {
        return if l as HMENU == paint.handle {
            paint.initial(w as u16)
        } else {
            None
        };
    }
    if w != 0 {
        return None;
    }
    // Only the OS message structure is dereferenced. Treat its itemData as
    // an opaque token and validate it against our live immutable snapshot.
    let index = |data| paint.rows.iter().position(|row| row.data() == data);
    unsafe {
        if msg == WM_MEASUREITEM {
            let item = &mut *(l as *mut MEASUREITEMSTRUCT);
            if item.CtlType != ODT_MENU {
                return None;
            }
            paint.measure(index(item.itemData)?, item);
        } else {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlType != ODT_MENU || item.hwndItem != paint.handle {
                return None;
            }
            paint.draw(index(item.itemData)?, item);
        }
    }
    Some(1)
}

impl App {
    fn icon_data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.h,
            uID: 1,
            ..Default::default()
        }
    }
    pub fn tray_rect(&self) -> Option<RECT> {
        unsafe {
            let info = NOTIFYICONIDENTIFIER {
                cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: self.h,
                uID: 1,
                ..Default::default()
            };
            let mut r = RECT::default();
            (self.tray_visible && Shell_NotifyIconGetRect(&info, &mut r) == 0).then_some(r)
        }
    }
    pub fn remove_tray(&mut self) {
        unsafe {
            if self.tray_visible {
                Shell_NotifyIconW(NIM_DELETE, &self.icon_data());
                self.tray_visible = false;
            }
            self.tray = None;
        }
    }
    pub fn sync_tray(&mut self, icon: bool) {
        unsafe {
            let p = &self.history.options;
            if self.testing || p.hide_tray && (self.hotkey != 0 || p.hotkey == 0) {
                self.remove_tray();
                return;
            }
            if icon || self.tray.is_none() {
                self.tray = Some(tray_icon(&p.tray_icon))
            }
            let mut data = self.icon_data();
            data.uFlags = NIF_TIP | NIF_MESSAGE | NIF_ICON;
            data.uCallbackMessage = TRAY_CALLBACK;
            data.hIcon = self.tray.as_ref().unwrap().0;
            let mut tip = "Maccy".to_string();
            if p.recent_in_tray
                && !p.presentation_mode
                && let Some(e) = self
                    .history
                    .items
                    .iter()
                    .filter(|e| e.pin.is_none())
                    .max_by_key(|e| e.last)
            {
                tip.push_str(" · ");
                tip.push_str(&e.title.replace(['\r', '\n'], " "));
            }
            copy_text(&mut data.szTip, &tip);
            self.tray_visible = Shell_NotifyIconW(
                if self.tray_visible {
                    NIM_MODIFY
                } else {
                    NIM_ADD
                },
                &data,
            ) != 0;
        }
    }
    pub fn notice(&self, s: &str) {
        unsafe {
            if !self.tray_visible {
                return;
            }
            let mut data = self.icon_data();
            data.uFlags = NIF_INFO;
            data.dwInfoFlags = NIIF_INFO;
            copy_text(&mut data.szInfoTitle, "Maccy");
            copy_text(&mut data.szInfo, t(s));
            Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
    pub fn feedback(&self, capture: bool, missed: bool) {
        let p = &self.history.options;
        if if capture {
            p.notify_on_capture
        } else {
            p.notify_on_selection
        } {
            self.notice(if missed {
                "Item copied. Press Ctrl+V in the destination app to paste."
            } else if capture {
                "Added to clipboard history"
            } else {
                "Copied from history"
            });
        }
        if p.play_feedback_sound {
            unsafe {
                windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
            }
        }
    }
    pub fn tray_click(&mut self, message: u32) -> Result<()> {
        if message == WM_LBUTTONUP {
            match Chord::current(0).1 {
                5 => self.skip = !self.skip && !self.history.options.paused,
                1 => self.pause(!self.history.options.paused)?,
                _ => self.open()?,
            }
        } else if message == WM_RBUTTONUP {
            let menu = Menu::new();
            let p = &self.history.options;
            menu.add(1, t("Open history"), false, true);
            if let Some(stack) = &self.stack {
                menu.add(
                    2,
                    &t("Cancel paste stack ({0} remaining)")
                        .replace("{0}", &stack.items.len().to_string()),
                    false,
                    true,
                )
            }
            menu.add(3, t("Pause capture"), p.paused, true);
            menu.add(4, t("Ignore next copy"), self.skip, !p.paused);
            menu.add(5, t("Presentation mode"), p.presentation_mode, true);
            menu.separator();
            menu.add(6, t("Preferences…"), false, true);
            menu.add(7, t("Quit Maccy"), false, true);
            match menu.pick(self.h, cursor()) {
                1 => self.open()?,
                2 => self.cancel_stack(),
                3 => self.pause(!self.history.options.paused)?,
                4 => self.skip = !self.skip,
                5 => self.action(11)?,
                6 => self.action(12)?,
                7 => unsafe { PostQuitMessage(0) },
                _ => {}
            }
        }
        Ok(())
    }
    pub fn popup(&mut self, themes: bool, point: Option<POINT>) -> Result<()> {
        let mut rows = Vec::new();
        let p = &self.history.options;
        let selected = self.selected();
        if themes {
            for (i, key) in THEMES.iter().enumerate() {
                rows.push(MenuRow::new(
                    i + 1,
                    t(key),
                    p.theme == *key,
                    true,
                    Some(Palette::load(key).accent),
                ));
            }
        } else {
            for i in [3, 0, 4, 6, 7, 5, 2, 1, 9, 10, 11, 12] {
                if i == 9 {
                    rows.push(MenuRow::new(0, "", false, false, None));
                }
                let label = match i {
                    2 => "Preview…",
                    4 if selected.is_some_and(|e| e.pin.is_some()) => "Edit pin…",
                    4 => "Edit item…",
                    _ => ACTIONS[i].1,
                };
                let enabled = match i {
                    4 => selected.is_some_and(Entry::can_edit),
                    6 | 7 => selected.is_some_and(|e| e.pin.is_some()),
                    0..=7 => selected.is_some(),
                    _ => true,
                };
                rows.push(MenuRow::new(
                    i + 1,
                    &format!("{}\t{}", t(label), shortcut::gesture(i, p)),
                    i == 11 && p.presentation_mode,
                    enabled,
                    None,
                ));
            }
            rows.push(MenuRow::new(14, t("Quit Maccy"), false, true, None));
        }
        let r = screen_rect(self.h);
        let pos = point.unwrap_or(POINT {
            x: r.left
                + px(
                    self.layout.list - if themes { 40 } else { 10 },
                    self.layout.dpi,
                ),
            y: r.top + px(38, self.layout.dpi),
        });
        let id = MenuPaint::pick(self.h, pos, rows, self.colors, self.layout.dpi);
        self.focus = 0;
        unsafe {
            SetFocus(self.query);
        }
        if id == 14 {
            unsafe { PostQuitMessage(0) }
        } else if id > 0 && themes {
            let mut options = self.history.options.clone();
            options.theme = THEMES[id - 1].into();
            self.apply(options)?;
        } else if id > 0 {
            self.action(id - 1)?
        }
        if visible(self.h) {
            self.draw();
        }
        Ok(())
    }
    pub fn apply(&mut self, p: Preferences) -> Result<()> {
        unsafe {
            let old = &self.history.options;
            let changed = p.paused != old.paused;
            let privacy = p.presentation_mode != old.presentation_mode;
            let check =
                old.auto_update != p.auto_update || old.update_repository != p.update_repository;
            let chord = Chord::opening(&p);
            let register = chord != Chord::opening(old) || self.hotkey == 0;
            let new = if chord.0 == 0 {
                0
            } else if self.hotkey == 1 {
                2
            } else {
                1
            };
            if register
                && new != 0
                && RegisterHotKey(self.h, new, chord.1 | MOD_NOREPEAT, chord.0.into()) == 0
            {
                return Err(t("That shortcut is already in use.").into());
            }
            if let Err(e) = self.history.configure(p) {
                if register && new != 0 {
                    UnregisterHotKey(self.h, new);
                }
                return Err(e.into());
            }
            if register {
                if self.hotkey != 0 {
                    UnregisterHotKey(self.h, self.hotkey);
                }
                self.hotkey = new;
            }
            if changed {
                self.skip = false;
                self.seen = clipboard::sequence();
            }
            if privacy {
                accessibility::clear();
                self.manual = None;
                self.hide_preview();
                set(self.h, "Maccy")
            }
            let p = &self.history.options;
            localization::set_language(Some(&p.language));
            InvalidateRect(self.query, null(), 1);
            self.colors = Palette::load(&p.theme);
            self.sync_tray(true);
            if check {
                self.auto_update()
            }
            self.changed()
        }
    }
    pub fn auto_update(&mut self) {
        stop(self.h, UPDATE);
        if self.testing || self.packaged || !self.history.options.auto_update {
            return;
        }
        timer(self.h, UPDATE, 86_400_000);
        if self.checking {
            return;
        }
        self.checking = true;
        let repo = self.history.options.update_repository.clone();
        let tx = self.sender.clone();
        let h = self.h as usize;
        thread::spawn(move || {
            let result = integration::latest(&repo).ok().flatten();
            if tx.send(Job::Update(repo, result)).is_ok() {
                post(h as HWND, WORK, 0, 0)
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_menu_antialiasing() {
        for dpi in [96, 120, 144, 168, 192, 240] {
            let d = |n| px(n, dpi);
            for name in ["Light", "Dark"] {
                let colors = Palette::load(name);
                let menu = Menu::new();
                let rows = THEMES
                    .iter()
                    .enumerate()
                    .map(|(i, theme)| {
                        MenuRow::new(
                            i + 1,
                            theme,
                            *theme == name,
                            true,
                            Some(Palette::load(theme).accent),
                        )
                    })
                    .collect();
                let paint = MenuPaint::install(&menu, null_mut(), rows, colors, dpi);
                let width = d(154);
                let mut top = 0;
                let areas: Vec<_> = (0..THEMES.len())
                    .map(|i| {
                        let mut size = MEASUREITEMSTRUCT::default();
                        unsafe { paint.measure(i, &mut size) };
                        let area = RECT {
                            top,
                            bottom: top + size.itemHeight as i32,
                            left: 0,
                            right: width,
                        };
                        top = area.bottom;
                        area
                    })
                    .collect();
                let buffer = Buffer::create(null_mut(), width, top).unwrap();
                for (i, &area) in areas.iter().enumerate() {
                    let mut item = DRAWITEMSTRUCT {
                        hDC: buffer.dc,
                        rcItem: area,
                        itemState: if i == 3 { ODS_SELECTED } else { 0 },
                        ..Default::default()
                    };
                    // Cover both redraw directions on the very same menu DC.
                    unsafe {
                        item.itemState ^= ODS_SELECTED;
                        paint.draw(i, &item);
                        item.itemState ^= ODS_SELECTED;
                        paint.draw(i, &item);
                    }
                }
                let image = bench::capture_buffer(&buffer, &format!("themes-{dpi}-{name}"));
                for (i, area) in areas.iter().enumerate() {
                    let bg = if i == 3 {
                        colors.selection
                    } else {
                        colors.surface
                    };
                    let ink = paint.rows[i].accent.unwrap();
                    let (above, below) = paint.edge(i);
                    let size = d(14);
                    let left = if paint.rtl {
                        width - d(5) - d(10) - size
                    } else {
                        d(5) + d(10)
                    };
                    let top = (area.top + above + area.bottom - below - size) / 2;
                    let rect = RECT {
                        left,
                        top,
                        right: left + size,
                        bottom: top + size,
                    };
                    let sample = |x, y| {
                        let [r, g, b, _] = image.get_pixel((left + x) as u32, (top + y) as u32).0;
                        u32::from_le_bytes([r, g, b, 0])
                    };
                    assert_eq!(sample(size / 2, size / 2), ink);
                    assert_eq!(sample(0, 0), bg);
                    let (count, shades) = bench::intermediate_pixels(&image, rect, bg, ink);
                    let contrast = (0..3)
                        .map(|k| ink.to_le_bytes()[k].abs_diff(bg.to_le_bytes()[k]))
                        .max()
                        .unwrap();
                    if contrast > 32 {
                        assert!(
                            count >= size as usize && shades >= 4,
                            "{name} {} at {dpi} dpi: {count} pixels, {shades} shades",
                            THEMES[i]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn accessible_menu_draws_checked_theme_into_memory_without_opening_a_window() {
        let menu = Menu::new();
        let rows = vec![
            MenuRow::new(1, "Plum", true, true, Some(0xcc00aa)),
            MenuRow::new(0, "", false, false, None),
            MenuRow::new(2, "Éditer…\tCtrl+F2", false, false, None),
        ];
        let colors = Palette {
            surface: 0xabcdef,
            line: 0x112233,
            selection: 0x123456,
            ..Default::default()
        };
        let paint = MenuPaint::install(&menu, null_mut(), rows, colors, 96);
        assert_eq!(paint.rows[0].parts().1, [0x2713]);
        let (label, key) = paint.rows[2].parts();
        assert_eq!(from_wide(label), "Éditer…");
        assert_eq!(from_wide(key), "Ctrl+F2");
        assert_eq!(
            paint.initial('p' as u16),
            Some((MNC_EXECUTE << 16) as isize)
        );
        assert_eq!(paint.initial('é' as u16), None);
        assert_eq!(disabled_ink(0xffffff, 0), 0x8c8c8c);
        unsafe {
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_DATA | MIIM_FTYPE | MIIM_STATE,
                ..Default::default()
            };
            assert_ne!(GetMenuItemInfoW(menu.0, 0, 1, &mut info), 0);
            assert_eq!(info.dwItemData, paint.rows[0].data());
            assert_ne!(info.fType & MFT_OWNERDRAW, 0);
            assert_ne!(info.fState & MFS_CHECKED, 0);
            let dc = CreateCompatibleDC(null_mut());
            let bitmap = CreateBitmap(220, 48, 1, 32, null());
            assert!(!dc.is_null() && !bitmap.is_null());
            let original = SelectObject(dc, bitmap);
            let mut item = DRAWITEMSTRUCT {
                CtlType: ODT_MENU,
                hwndItem: menu.0,
                itemState: ODS_SELECTED | ODS_CHECKED,
                itemData: info.dwItemData,
                hDC: dc,
                rcItem: RECT {
                    right: 220,
                    bottom: 40,
                    ..Default::default()
                },
                ..Default::default()
            };
            let old = ACTIVE_MENU.replace(Some(paint.clone()));
            let result = menu_message(
                null_mut(),
                WM_DRAWITEM,
                0,
                std::ptr::from_mut(&mut item) as isize,
            );
            ACTIVE_MENU.replace(old);
            let x = if paint.rtl { 198 } else { 22 };
            let samples = [0, 2, 110, x].map(|x| GetPixel(dc, x, 22));
            SelectObject(dc, original);
            DeleteObject(bitmap);
            DeleteDC(dc);
            drop(menu);
            assert_eq!(result, Some(1));
            assert_eq!(
                samples,
                [colors.line, colors.surface, colors.selection, 0xcc00aa]
            );
        }
    }
}
