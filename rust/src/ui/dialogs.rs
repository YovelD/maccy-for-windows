use super::*;
use std::cell::{Cell, RefCell};
use windows_sys::Win32::System::SystemServices::{SS_NOPREFIX, SS_OWNERDRAW, SS_TYPEMASK};

/// Owned modal window. Its nested pump continues to service clipboard
/// notifications, expiry and worker completions while the owner is disabled.
pub struct Form {
    pub h: HWND,
    pub dpi: i32,
    owner: HWND,
    style: Box<DialogStyle>,
}
pub fn checked(h: HWND) -> bool {
    unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) == BST_CHECKED as isize }
}
pub fn choice(h: HWND) -> usize {
    unsafe { SendMessageW(h, CB_GETCURSEL, 0, 0).max(0) as usize }
}
impl Form {
    pub fn preferences(owner: HWND, mut colors: Palette) -> Result<Self> {
        if colors.surface == 0xffffff {
            colors.ink = 0;
            colors.field = 0xffffff;
            colors.line = 0xacacac;
            colors.badge = 0xdddddd;
            colors.muted = 0x707070;
            colors.selection = 0xf6f6f6;
            colors.selected = 0;
        }
        let form = Self::new(owner, t("Maccy preferences"), 600, 536, colors)?;
        form.style.layout.set(Layout::Sheet);
        Ok(form)
    }

    /// Each page owns a scrollable viewport. Controls always remain native
    /// children, including when a field is outside the visible region.
    pub fn page(&self, id: usize, height: i32) -> Result<Self> {
        unsafe {
            let h = self.control(
                id,
                "STATIC",
                "",
                WS_GROUP | WS_CLIPCHILDREN | WS_VSCROLL | WS_BORDER,
                14,
                37,
                572,
                433,
            );
            if h.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            show(h, false);
            SetWindowLongW(
                h,
                GWL_EXSTYLE,
                GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_CONTROLPARENT as i32,
            );
            let style = Box::new(DialogStyle::new(
                self.style.colors,
                self.dpi,
                550,
                height,
                POINT::default(),
            ));
            style.layout.set(Layout::Page);
            if style.dark {
                SetWindowTheme(h, w!("DarkMode_Explorer"), null());
            }
            if SetWindowSubclass(h, Some(surface), 1, style.as_ref() as *const _ as usize) == 0 {
                DestroyWindow(h);
                return Err(io::Error::last_os_error().into());
            }
            Ok(Self {
                h,
                dpi: self.dpi,
                owner: self.h,
                style,
            })
        }
    }

    pub fn relayout(&self) {
        unsafe {
            self.style.resize(self.h);
        }
    }

    pub fn caption_width(&self, label: &str) -> i32 {
        unsafe {
            let dc = GetDC(self.h);
            let old = SelectObject(dc, self.style.normal);
            let mut size = SIZE::default();
            let s = wide(label);
            GetTextExtentPoint32W(dc, s.as_ptr(), s.len() as i32 - 1, &mut size);
            SelectObject(dc, old);
            ReleaseDC(self.h, dc);
            dip(size.cx, self.dpi)
        }
    }

    pub fn bold(&self, h: HWND) {
        unsafe {
            SendMessageW(h, WM_SETFONT, self.style.bold as usize, 0);
        }
    }

    pub fn new(owner: HWND, title: &str, width: i32, height: i32, colors: Palette) -> Result<Self> {
        unsafe {
            let work = area(owner);
            let rect = if visible(owner) {
                screen_rect(owner)
            } else {
                work
            };
            // Keep the footer accessible on high-DPI laptop displays.
            let dpi = (GetDpiForWindow(owner).max(96) as i32)
                .min((work.right - work.left - 20) * 96 / width)
                .min((work.bottom - work.top - 66) * 96 / height)
                .max(72);
            let style = WS_CAPTION
                | WS_SYSMENU
                | WS_POPUP
                | WS_CLIPCHILDREN
                | WS_THICKFRAME
                | WS_MAXIMIZEBOX;
            let mut bounds = RECT {
                left: 0,
                top: 0,
                right: px(width, dpi),
                bottom: px(height, dpi),
            };
            windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(
                &mut bounds,
                style,
                0,
                0,
                dpi as u32,
            );
            let w = bounds.right - bounds.left;
            let h = bounds.bottom - bounds.top;
            let x = ((rect.left + rect.right - w) / 2)
                .min(work.right - w)
                .max(work.left);
            let y = ((rect.top + rect.bottom - h) / 2)
                .min(work.bottom - h)
                .max(work.top);
            let form = CreateWindowExW(
                WS_EX_DLGMODALFRAME
                    | if localization::rtl() {
                        WS_EX_LAYOUTRTL
                    } else {
                        0
                    },
                wide(FORM).as_ptr(),
                wide(title).as_ptr(),
                style,
                x,
                y,
                w,
                h,
                owner,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if form.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            let style = Box::new(DialogStyle::new(
                colors,
                dpi,
                width,
                height,
                POINT { x: w, y: h },
            ));
            let dark = style.dark as i32;
            DwmSetWindowAttribute(
                form,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                4,
            );
            if SetWindowSubclass(form, Some(surface), 1, style.as_ref() as *const _ as usize) == 0 {
                DestroyWindow(form);
                return Err(io::Error::last_os_error().into());
            }
            EnableWindow(owner, 0);
            Ok(Self {
                h: form,
                dpi,
                owner,
                style,
            })
        }
    }
    /// Give extra height to the document/preview and keep its toolbar and
    /// footer at their original sizes. Other forms spread rows evenly.
    pub fn stretch(&self, top: i32, bottom: i32) {
        self.style.stretch.set(Some((top, bottom)));
    }
    pub fn preview(&self, h: HWND, image: Option<Pixels>) {
        self.style.preview.replace(image);
        unsafe {
            InvalidateRect(h, null(), 0);
        }
    }
    pub fn control(
        &self,
        id: usize,
        class: &str,
        label: &str,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    ) -> HWND {
        let style = if class == "LISTBOX" {
            style | (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32
        } else if self.style.layout.get() == Layout::Page && class == "BUTTON" {
            style | BS_NOTIFY as u32
        } else {
            style
        };
        let child = control(self.h, id, class, label, style, self.style.normal);
        position(child, self.dpi, x, y, w, h);
        if child.is_null() {
            return child;
        }
        self.style.controls.borrow_mut().push(Placement {
            child,
            x,
            y,
            w,
            h,
            fixed_height: class == "COMBOBOX"
                || (class == "EDIT" && style & ES_MULTILINE as u32 == 0)
                || (class == "BUTTON" && style & BS_TYPEMASK as u32 == 0),
            label: class == "STATIC"
                && style & SS_TYPEMASK != SS_OWNERDRAW
                && style & WS_CLIPCHILDREN == 0,
            tab: class == "BUTTON" && style & BS_TYPEMASK as u32 == BS_AUTORADIOBUTTON as u32,
        });
        unsafe {
            if class == "BUTTON" || class == "COMBOBOX" {
                SetWindowSubclass(
                    child,
                    Some(button),
                    if class == "BUTTON" { 1 } else { 2 },
                    self.style.as_ref() as *const _ as usize,
                );
            }
            if class == "EDIT" {
                if localization::rtl() {
                    // Mirroring places the control correctly. Editable content
                    // (paths, regexes, key combinations) remains left-to-right.
                    SetWindowLongW(
                        child,
                        GWL_EXSTYLE,
                        GetWindowLongW(child, GWL_EXSTYLE)
                            & !((WS_EX_LAYOUTRTL | WS_EX_RTLREADING) as i32),
                    );
                }
                SendMessageW(child, EM_SETMARGINS, 3, (px(6, self.dpi) * 65537) as isize);
            }
            if self.style.dark && matches!(class, "EDIT" | "LISTBOX" | "COMBOBOX") {
                SetWindowTheme(child, w!("DarkMode_Explorer"), null());
            }
            if class == "STATIC" && !label.is_empty() {
                let dc = GetDC(child);
                let r = client(child);
                let font = self.style.fit(dc, label, r);
                ReleaseDC(child, dc);
                SendMessageW(child, WM_SETFONT, font as usize, 0);
            }
        }
        child
    }
    pub fn heading(&self, label: &str, x: i32, y: i32, w: i32) -> HWND {
        let h = self.control(0, "STATIC", label, SS_NOPREFIX, x, y, w, 26);
        unsafe {
            SendMessageW(h, WM_SETFONT, self.style.heading as usize, 0);
        }
        h
    }
    pub fn button(&self, id: usize, label: &str, x: i32, y: i32, w: i32) -> HWND {
        self.control(
            id,
            "BUTTON",
            label,
            WS_TABSTOP | if id == 1 { BS_DEFPUSHBUTTON as u32 } else { 0 },
            x,
            y,
            w,
            29,
        )
    }
    pub fn label(&self, label: &str, x: i32, y: i32, w: i32) -> HWND {
        self.control(0, "STATIC", label, SS_NOPREFIX, x, y, w, 23)
    }
    pub fn check(&self, id: usize, label: &str, val: bool, x: i32, y: i32, w: i32) -> HWND {
        let h = self.control(
            id,
            "BUTTON",
            label,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            x,
            y,
            w,
            24,
        );
        unsafe {
            SendMessageW(h, BM_SETCHECK, val as usize, 0);
        }
        h
    }
    pub fn combo(&self, id: usize, labels: &[&str], index: usize, x: i32, y: i32, w: i32) -> HWND {
        unsafe {
            let h = self.control(
                id,
                "COMBOBOX",
                "",
                WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                x,
                y,
                w,
                300,
            );
            for label in labels {
                SendMessageW(h, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
            }
            SendMessageW(h, CB_SETCURSEL, index, 0);
            h
        }
    }
    pub fn input(&self, id: usize, s: &str, x: i32, y: i32, w: i32) -> HWND {
        self.control(
            id,
            "EDIT",
            s,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            x,
            y,
            w,
            25,
        )
    }
    pub fn open(&self, focus: HWND) {
        unsafe {
            self.relayout();
            ShowWindow(self.h, SW_SHOW);
            SetForegroundWindow(self.h);
            SetFocus(focus);
        }
    }
    pub fn next(&self, app: &mut App) -> Result<(usize, usize)> {
        unsafe {
            let mut m = MSG::default();
            loop {
                match GetMessageW(&mut m, null_mut(), 0, 0) {
                    -1 => return Err(io::Error::last_os_error().into()),
                    0 => {
                        PostQuitMessage(m.wParam as i32);
                        return Ok((2, 0));
                    }
                    _ => {}
                }
                let focus = GetFocus();
                let id = GetDlgCtrlID(focus);
                if self.style.layout.get() == Layout::Sheet
                    && m.message == WM_MOUSEWHEEL
                    && IsChild(self.h, m.hwnd) != 0
                {
                    let mut class = [0u16; 30];
                    GetClassNameW(m.hwnd, class.as_mut_ptr(), 30);
                    let class = from_wide(&class);
                    let nested = (class.eq_ignore_ascii_case("Edit")
                        || class.eq_ignore_ascii_case("ListBox"))
                        && GetWindowLongW(m.hwnd, GWL_STYLE) as u32 & WS_VSCROLL != 0;
                    let panel = GetParent(m.hwnd);
                    if !nested && panel != self.h && GetParent(panel) == self.h {
                        SendMessageW(panel, m.message, m.wParam, m.lParam);
                        continue;
                    }
                }
                if m.hwnd == self.h {
                    match m.message {
                        EVENT => return Ok((m.wParam & 65535, m.wParam >> 16)),
                        WM_TIMER => return Ok((0x10000, m.wParam)),
                        WM_APP..=0xbfff => {
                            return Ok((0x20000 + (m.message - WM_APP) as usize, m.wParam));
                        }
                        _ => {}
                    }
                }
                if m.message == WM_HOTKEY && (600..=620).contains(&id) {
                    let c = Chord::opening(&app.history.options);
                    return Ok((0x30000 + c.0 as usize, c.1 as usize));
                }
                if matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) && IsChild(self.h, m.hwnd) != 0 {
                    let c = Chord::current(m.wParam as u16);
                    if (600..=620).contains(&id) && !matches!(c.0, VK_TAB | VK_ESCAPE | VK_RETURN) {
                        if matches!(c.0, VK_MENU | VK_CONTROL | VK_SHIFT | VK_LWIN | VK_RWIN) {
                            continue;
                        }
                        return Ok((0x30000 + c.0 as usize, c.1 as usize));
                    }
                    if id == 550
                        && (c.0 == VK_DELETE || c == shortcut::gesture(1, &app.history.options))
                    {
                        return Ok((0x40000, VK_DELETE as usize));
                    }
                    if id == 550
                        && (c.0 == VK_RETURN || c == shortcut::gesture(4, &app.history.options))
                    {
                        return Ok((0x40000, VK_RETURN as usize));
                    }
                    let code = SendMessageW(focus, WM_GETDLGCODE, 0, 0) as u32;
                    let mut kind = [0u16; 30];
                    GetClassNameW(focus, kind.as_mut_ptr(), 30);
                    let class = from_wide(&kind);
                    let dropdown = class.eq_ignore_ascii_case("ComboBox")
                        && SendMessageW(focus, CB_GETDROPPEDSTATE, 0, 0) != 0;
                    if !dropdown {
                        if c.0 == VK_ESCAPE {
                            return Ok((2, 0));
                        }
                        if c.0 == VK_RETURN {
                            if c.1 == 1 {
                                return Ok((3, 0));
                            }
                            if c.1 == 2 {
                                return Ok((1, 0));
                            }
                            if class.eq_ignore_ascii_case("Button") {
                                SendMessageW(focus, BM_CLICK, 0, 0);
                                continue;
                            }
                            if code & DLGC_WANTALLKEYS == 0 {
                                return Ok((1, 0));
                            }
                        }
                    }
                }
                if m.hwnd == app.h {
                    match app.dispatch(&m, true) {
                        Ok(true) => continue,
                        Err(e) => {
                            app.error(e.as_ref());
                            continue;
                        }
                        _ => {}
                    }
                }
                if IsDialogMessageW(self.h, &m) == 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        }
    }
}
impl Drop for Form {
    fn drop(&mut self) {
        unsafe {
            if self.style.layout.get() == Layout::Page {
                DestroyWindow(self.h);
                return;
            }
            EnableWindow(self.owner, 1);
            DestroyWindow(self.h);
            if visible(self.owner) {
                SetForegroundWindow(self.owner);
            }
        }
    }
}
impl App {
    pub fn prompt(&mut self, names: &[String]) -> Result<Option<HashMap<String, String>>> {
        let mut values = HashMap::new();
        if names.is_empty() {
            return Ok(Some(values));
        }
        if names.len() > 12 {
            return Err(t("Use at most 12 fields at a time.").into());
        }
        let columns = if names.len() > 7 { 2 } else { 1 };
        let rows = names.len().div_ceil(columns);
        let width = if columns == 1 { 400 } else { 690 };
        let field_width = (width - 12) / columns as i32 - 20;
        let end = 20 + rows as i32 * 56;
        let form = Form::new(
            self.h,
            &format!("{} · Maccy", t("Fill in template")),
            width,
            end + 50,
            self.colors,
        )?;
        let mut fields = vec![];
        for (i, key) in names.iter().enumerate() {
            let x = 16 + (i / rows) as i32 * (field_width + 20);
            let y = 12 + (i % rows) as i32 * 56;
            form.label(key, x, y, field_width);
            let h = form.input(100 + i, "", x, y + 21, field_width);
            unsafe {
                SendMessageW(h, EM_LIMITTEXT, 1000, 0);
            }
            fields.push(h);
        }
        form.button(2, t("Cancel"), width - 254, end, 115);
        form.button(1, t("Continue"), width - 130, end, 114);
        form.open(fields[0]);
        loop {
            match form.next(self)?.0 {
                2 => return Ok(None),
                1 => {
                    for (name, field) in names.iter().zip(fields) {
                        values.insert(name.clone(), text(field));
                    }
                    return Ok(Some(values));
                }
                _ => {}
            }
        }
    }
    pub fn edit(&mut self, id: Uuid) -> Result<()> {
        self.edit_owned(self.h, id)
    }
    pub fn edit_owned(&mut self, owner: HWND, id: Uuid) -> Result<()> {
        unsafe {
            let Some(entry) = self
                .history
                .items
                .iter()
                .find(|e| e.id == id && e.can_edit())
                .cloned()
            else {
                return Ok(());
            };
            let clip = self.history.load(&entry)?;
            let pinned = entry.pin.is_some();
            let editable = matches!(clip.kind(), "Text" | "Rich text");
            let height = if pinned { 466 } else { 325 };
            let form = Form::new(
                owner,
                t(if pinned {
                    "Edit pin · Maccy"
                } else {
                    "Edit item"
                }),
                545,
                height,
                self.colors,
            )?;
            form.stretch(height - 230, height - 87);
            form.label(t("_Alias").trim_start_matches('_'), 16, 15, 350);
            let alias = form.input(100, &entry.title, 16, 36, if pinned { 363 } else { 510 });
            SendMessageW(alias, EM_LIMITTEXT, 1000, 0);
            let mut keys = vec![String::new()];
            keys.extend(self.history.available_keys(id));
            let mut key = null_mut();
            let mut apps = null_mut();
            let mut template = null_mut();
            if pinned {
                form.label(t("Shortcut"), 392, 15, 136);
                let labels: Vec<_> = keys
                    .iter()
                    .map(|k| shortcut::pin_label(k, &self.history.options))
                    .collect();
                let index = keys
                    .iter()
                    .position(|k| Some(k) == entry.pin.as_ref())
                    .unwrap_or_default();
                key = form.combo(
                    101,
                    &labels.iter().map(String::as_str).collect::<Vec<_>>(),
                    index,
                    392,
                    36,
                    136,
                );
                form.label(
                    t("Prioritize in these apps (e.g. outlook, chrome.exe)"),
                    16,
                    75,
                    510,
                );
                let app = &self.rows.app;
                apps = form.input(
                    102,
                    &entry.pin_apps,
                    16,
                    97,
                    if app.is_empty() { 510 } else { 356 },
                );
                SendMessageW(apps, EM_LIMITTEXT, 512, 0);
                if !app.is_empty() {
                    let add = form.button(103, &format!("+ {app}"), 379, 95, 148);
                    EnableWindow(add, (!clipboard::matches_app(app, &entry.pin_apps)) as i32);
                }
                if editable {
                    template = form.check(
                        104,
                        t("Use as a dynamic template (plain text)"),
                        entry.is_template,
                        16,
                        132,
                        506,
                    );
                    form.control(0,"STATIC",t("Insert {date} or {time} automatically. Use {name} for a field to fill in."),SS_NOPREFIX,17,159,507,38);
                }
            }
            let y = height - 251;
            form.label(t("_Content").trim_start_matches('_'), 16, y, 502);
            let content = if clip.has_image() {
                entry
                    .recognized_text
                    .as_deref()
                    .unwrap_or(t("Image"))
                    .to_string()
            } else {
                clip.preview_text()
            };
            let body = form.control(
                105,
                "EDIT",
                "",
                WS_BORDER
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32
                    | if editable { 0 } else { ES_READONLY as u32 },
                16,
                y + 21,
                510,
                143,
            );
            SendMessageW(body, EM_LIMITTEXT, 128 * 1024 * 1024, 0);
            set(body, &content);
            let original = text(body);
            let status = form.control(0, "STATIC", "", SS_NOPREFIX, 16, height - 84, 510, 37);
            form.button(2, t("Cancel"), 306, height - 45, 106);
            form.button(1, t("Save"), 419, height - 45, 107);
            form.open(alias);
            SendMessageW(alias, EM_SETSEL, 0, -1);
            loop {
                let (event, code) = form.next(self)?;
                match event {
                    2 => return Ok(()),
                    102 if code == EN_CHANGE as usize && !self.rows.app.is_empty() => {
                        EnableWindow(
                            GetDlgItem(form.h, 103),
                            (!clipboard::matches_app(&self.rows.app, &text(apps))) as i32,
                        );
                    }
                    105 if code == EN_CHANGE as usize && clip.kind() == "Rich text" => {
                        set(
                            status,
                            if text(body) != original {
                                t("Saving edited content converts this item to plain text.")
                            } else {
                                ""
                            },
                        );
                    }
                    103 => {
                        let old = text(apps);
                        let app = &self.rows.app;
                        if !clipboard::matches_app(app, &old) {
                            set(
                                apps,
                                &if old.is_empty() {
                                    app.clone()
                                } else {
                                    format!("{old}, {app}")
                                },
                            )
                        }
                    }
                    1 => {
                        if !self
                            .history
                            .items
                            .iter()
                            .any(|e| e.id == id && e.stored_id() == entry.stored_id())
                        {
                            return Err(t("This item is no longer editable.").into());
                        }
                        let replacement = text(body);
                        let pin = pinned.then(|| keys[choice(key)].as_str());
                        let new_apps = pinned.then(|| text(apps));
                        match self.history.edit_item(
                            id,
                            &text(alias),
                            pin,
                            (editable && replacement != original).then_some(replacement.as_str()),
                            new_apps.as_deref(),
                            Some(!template.is_null() && checked(template)),
                        ) {
                            Ok(()) => return Ok(()),
                            Err(e) => set(status, t(&e.to_string())),
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

// Always recalculate from the original DIPs, so repeated drag-resize and
// maximize/restore cycles never accumulate rounding or mirror coordinates.
struct Placement {
    child: HWND,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    fixed_height: bool,
    label: bool,
    tab: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Dialog,
    Sheet,
    Page,
}

// The native controls keep keyboard, mouse and accessibility behavior. Only
// painting is customized. The owning Form destroys the windows before it frees
// this boxed state, so nested modal loops always see the right palette.
struct DialogStyle {
    colors: Palette,
    dpi: i32,
    width: i32,
    height: i32,
    minimum: POINT,
    stretch: Cell<Option<(i32, i32)>>,
    controls: RefCell<Vec<Placement>>,
    layout: Cell<Layout>,
    scroll: Cell<i32>,
    preview: RefCell<Option<Pixels>>,
    dark: bool,
    normal: HFONT,
    small: HFONT,
    compact: HFONT,
    bold: HFONT,
    heading: HFONT,
}

impl Drop for DialogStyle {
    fn drop(&mut self) {
        for font in [
            self.normal,
            self.small,
            self.compact,
            self.bold,
            self.heading,
        ] {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}

impl DialogStyle {
    fn new(colors: Palette, dpi: i32, width: i32, height: i32, minimum: POINT) -> Self {
        let font = |h, weight| make_font(px(h, dpi), weight, false, "");
        Self {
            colors,
            dpi,
            width,
            height,
            minimum,
            stretch: Cell::new(None),
            controls: RefCell::new(Vec::new()),
            layout: Cell::new(Layout::Dialog),
            scroll: Cell::new(0),
            preview: RefCell::new(None),
            dark: (colors.surface & 255) < 128,
            normal: font(13, 400),
            small: font(12, 400),
            compact: font(11, 400),
            bold: font(13, 600),
            heading: font(15, 600),
        }
    }

    fn minimum(&self) -> POINT {
        let mut size = self.minimum;
        if self.layout.get() == Layout::Sheet {
            size.x -= px(196, self.dpi);
            size.y -= px(215, self.dpi);
        } else if let Some((top, bottom)) = self.stretch.get() {
            // Text and image panes can shrink. Keep space for labels, buttons
            // and at least three lines of content.
            size.y -= px((bottom - top - 75).clamp(0, 68), self.dpi);
            size.x -= px(95, self.dpi);
        }
        size
    }

    unsafe fn resize(&self, h: HWND) {
        let layout = self.layout.get();
        let d = |v| px(v, self.dpi);
        if layout == Layout::Page {
            let page = client(h).bottom.max(1);
            let height = d(self.height);
            let pos = self.scroll.get().clamp(0, (height - page).max(0));
            self.scroll.set(pos);
            let info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_PAGE | SIF_RANGE | SIF_POS,
                nMin: 0,
                nMax: height - 1,
                nPage: page as u32,
                nPos: pos,
                nTrackPos: 0,
            };
            SetScrollInfo(h, SB_VERT, &info, 1);
        }
        let r = client(h);
        let dx = r.right - px(self.width, self.dpi);
        let dy = r.bottom - px(self.height, self.dpi);
        let x = |v| px(v, self.dpi) + dx * v / self.width;
        let y = |v: i32| {
            let (top, bottom) = self.stretch.get().unwrap_or((0, self.height - 50));
            px(v, self.dpi) + dy * (v - top).clamp(0, bottom - top) / (bottom - top)
        };
        let controls = self.controls.borrow();
        if controls.is_empty() {
            return;
        }
        let mut batch = BeginDeferWindowPos(controls.len() as i32);
        let mut tab_x = d(15);
        let mut row = 0;
        for p in controls.iter() {
            if batch.is_null() {
                return;
            }
            let (left, top, width, height) = match layout {
                Layout::Sheet if p.tab => {
                    if tab_x + d(p.w) > r.right - d(14) && tab_x > d(15) {
                        tab_x = d(15);
                        row += d(23);
                    }
                    let left = tab_x;
                    tab_x += d(p.w);
                    (left, d(14) + row, d(p.w), d(p.h))
                }
                Layout::Sheet if p.y == 37 => {
                    (d(p.x), d(p.y) + row, d(p.w) + dx, d(p.h) + dy - row)
                }
                Layout::Sheet if p.label => (d(p.x), d(p.y) + dy, d(p.w) + dx, d(p.h)),
                Layout::Sheet => (d(p.x) + dx, d(p.y) + dy, d(p.w), d(p.h)),
                Layout::Page => {
                    let mut top = d(p.y) - self.scroll.get();
                    let mut height = d(p.h);
                    // Grow the list of pins when the window gets taller.
                    if self.stretch.get().is_some() && dy > 0 {
                        if p.y >= 350 {
                            top += dy;
                        } else if p.h > 250 {
                            height += dy;
                        }
                    }
                    let (left, width) = if self.stretch.get().is_some() && (350..400).contains(&p.y)
                    {
                        (x(p.x), x(p.x + p.w) - x(p.x))
                    } else if p.x >= 250 {
                        (d(p.x) + dx, d(p.w))
                    } else if p.x + p.w >= 535 || (p.label && p.w == 350) {
                        (d(p.x), d(p.w) + dx)
                    } else {
                        (d(p.x), d(p.w).min(r.right - d(p.x + 8)))
                    };
                    (left, top, width, height)
                }
                Layout::Dialog => {
                    let (left, top) = (x(p.x), y(p.y));
                    let height = if p.fixed_height {
                        px(p.h, self.dpi)
                    } else {
                        y(p.y + p.h) - top
                    };
                    (left, top, x(p.x + p.w) - left, height)
                }
            };
            batch = DeferWindowPos(
                batch,
                p.child,
                null_mut(),
                left,
                top,
                width.max(1),
                height.max(1),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        if !batch.is_null() {
            EndDeferWindowPos(batch);
        }
        let dc = GetDC(h);
        for p in controls.iter().filter(|p| p.label) {
            let current = SendMessageW(p.child, WM_GETFONT, 0, 0) as HFONT;
            if current != self.heading && current != self.bold {
                let fit = self.fit(dc, &text(p.child), client(p.child));
                if fit != current {
                    SendMessageW(p.child, WM_SETFONT, fit as usize, 1);
                }
            }
        }
        ReleaseDC(h, dc);
        InvalidateRect(h, null(), 1);
    }

    fn fit(&self, dc: HDC, label: &str, r: RECT) -> HFONT {
        unsafe {
            let old = SelectObject(dc, self.normal);
            let mut s = wide(label);
            for font in [self.normal, self.small, self.compact] {
                SelectObject(dc, font);
                let mut bounds = r;
                DrawTextW(
                    dc,
                    s.as_mut_ptr(),
                    -1,
                    &mut bounds,
                    DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
                );
                if bounds.bottom <= r.bottom && bounds.right <= r.right {
                    SelectObject(dc, old);
                    return font;
                }
            }
            SelectObject(dc, old);
            self.compact
        }
    }

    unsafe fn draw_label(&self, dc: HDC, s: &str, mut r: RECT, ink: u32, font: HFONT, flags: u32) {
        if s.is_empty() || r.right <= r.left {
            return;
        }
        let mut v = wide(s);
        let mut flags = flags | DT_NOPREFIX | DT_END_ELLIPSIS;
        if localization::rtl() {
            flags |= DT_RTLREADING;
        }
        SetTextColor(dc, ink);
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, font);
        if flags & DT_SINGLELINE == 0 {
            let mut bounds = r;
            DrawTextW(dc, v.as_mut_ptr(), -1, &mut bounds, flags | DT_CALCRECT);
            r.top += ((r.bottom - bounds.bottom) / 2).max(0);
        }
        DrawTextW(dc, v.as_mut_ptr(), -1, &mut r, flags);
    }

    unsafe fn button(&self, h: HWND, dc: HDC) {
        let styles = GetWindowLongW(h, GWL_STYLE);
        let check = styles & BS_TYPEMASK == BS_AUTOCHECKBOX;
        let radio = styles & BS_TYPEMASK == BS_AUTORADIOBUTTON;
        let default = styles & BS_TYPEMASK == BS_DEFPUSHBUTTON;
        let active = checked(h);
        let focus = GetFocus() == h;
        let down = (SendMessageW(h, BM_GETSTATE, 0, 0) as u32 & BST_PUSHED) != 0;
        let c = self.colors;
        let d = |n| px(n, self.dpi);
        let mut r = client(h);
        let old = SaveDC(dc);
        fill(dc, r, c.surface, 0);
        let label = text(h);
        let mut ink = c.ink;
        let mut flags = DT_WORDBREAK;
        let available = IsWindowEnabled(h) != 0;
        let mut bold = false;
        if self.layout.get() != Layout::Dialog && !self.dark {
            if check {
                let top = (r.bottom - d(14)) / 2;
                let box_rect = RECT {
                    left: d(2),
                    right: d(16),
                    top,
                    bottom: top + d(14),
                };
                fill(dc, box_rect, if focus { c.accent } else { c.muted }, 0);
                fill(dc, inset(box_rect, d(1)), c.surface, 0);
                if active {
                    self.draw_label(
                        dc,
                        "✓",
                        box_rect,
                        c.ink,
                        self.bold,
                        DT_SINGLELINE | DT_CENTER | DT_VCENTER,
                    );
                }
                r.left = d(21);
            } else {
                if radio && !active {
                    r.top += d(2);
                }
                let border = if default || focus {
                    c.accent
                } else if radio {
                    c.line
                } else {
                    c.muted
                };
                fill(dc, r, border, 0);
                let bg = if down {
                    c.selection
                } else if radio && active {
                    c.surface
                } else if radio {
                    0xe7e7e7
                } else {
                    c.badge
                };
                fill(dc, inset(r, d(1)), bg, 0);
                r.left += d(2);
                r.right -= d(2);
                flags |= DT_CENTER;
            }
        } else if check {
            let side = d(15);
            let top = (r.bottom - side) / 2;
            let box_rect = RECT {
                left: d(2),
                top,
                right: d(2) + side,
                bottom: top + side,
            };
            fill(
                dc,
                box_rect,
                if active || focus { c.accent } else { c.muted },
                d(3),
            );
            if active {
                self.draw_label(
                    dc,
                    "✓",
                    box_rect,
                    c.on,
                    self.bold,
                    DT_SINGLELINE | DT_CENTER | DT_VCENTER,
                );
            } else {
                fill(dc, inset(box_rect, d(1)), c.field, d(2));
            }
            r.left = d(24);
        } else {
            let bg = if !available {
                c.field
            } else if down || default {
                bold = true;
                ink = c.on;
                c.accent
            } else if radio {
                if active {
                    bold = true;
                    ink = c.selected;
                    c.selection
                } else {
                    ink = c.muted;
                    c.surface
                }
            } else {
                c.badge
            };
            fill(dc, inset(r, d(1)), bg, d(6));
            if radio && active {
                let mut line = inset(r, d(10));
                line.top = r.bottom - d(3);
                line.bottom = r.bottom;
                fill(dc, line, c.accent, d(1));
            }
            r.left += d(5);
            r.right -= d(5);
            flags |= DT_CENTER;
        }
        if !available {
            ink = c.muted;
        }
        let f = self.fit(dc, &label, r);
        self.draw_label(
            dc,
            &label,
            r,
            ink,
            if bold && f == self.normal {
                self.bold
            } else {
                f
            },
            flags,
        );
        if focus {
            DrawFocusRect(dc, &inset(client(h), d(2)));
        }
        RestoreDC(dc, old);
    }

    unsafe fn combo(&self, h: HWND, dc: HDC) {
        let c = self.colors;
        let d = |n| px(n, self.dpi);
        let old = SaveDC(dc);
        let r = client(h);
        fill(dc, r, c.surface, 0);
        if self.layout.get() == Layout::Page && !self.dark {
            fill(dc, r, if GetFocus() == h { c.accent } else { c.line }, 0);
            fill(dc, inset(r, d(1)), 0xeaeaea, 0);
        } else {
            fill(dc, r, if GetFocus() == h { c.accent } else { c.line }, d(5));
            fill(dc, inset(r, d(1)), c.field, d(4));
        }
        let ink = if IsWindowEnabled(h) != 0 {
            c.ink
        } else {
            c.muted
        };
        let line = DT_SINGLELINE | DT_VCENTER;
        self.draw_label(
            dc,
            &text(h),
            RECT {
                left: d(7),
                right: r.right - d(24),
                ..r
            },
            ink,
            self.normal,
            line,
        );
        self.draw_label(
            dc,
            "▾",
            RECT {
                left: r.right - d(24),
                ..r
            },
            ink,
            self.bold,
            line | DT_CENTER,
        );
        RestoreDC(dc, old);
    }

    unsafe fn item(&self, item: &DRAWITEMSTRUCT) {
        if item.itemID == u32::MAX {
            return;
        }
        let (dc, h, r) = (item.hDC, item.hwndItem, item.rcItem);
        let old = SaveDC(dc);
        let c = self.colors;
        let d = |v| px(v, self.dpi);
        let selected = item.itemState & ODS_SELECTED != 0;
        let (ink, bg) = if selected {
            (c.selected, c.selection)
        } else {
            (c.ink, c.surface)
        };
        fill(dc, r, c.surface, 0);
        fill(dc, inset(r, d(1)), bg, d(5));
        let n = SendMessageW(h, LB_GETTEXTLEN, item.itemID as usize, 0);
        if n > 0 {
            let mut value = vec![0u16; n as usize + 1];
            SendMessageW(
                h,
                LB_GETTEXT,
                item.itemID as usize,
                value.as_mut_ptr() as isize,
            );
            let value = from_wide(&value);
            let mut area = RECT {
                left: r.left + d(10),
                right: r.right - d(10),
                ..r
            };
            if item.CtlID == 550 {
                let mut fields = value.splitn(3, '\t');
                let key = fields.next().unwrap_or_default();
                let title = fields.next().unwrap_or_default();
                let apps = fields.next().unwrap_or_default();
                let key_box = RECT {
                    left: area.right - d(84),
                    top: r.top + d(13),
                    bottom: r.bottom - d(13),
                    ..area
                };
                let line = DT_SINGLELINE | DT_VCENTER;
                self.draw_label(dc, key, key_box, ink, self.normal, line | DT_RIGHT);
                area.right = key_box.left - d(12);
                self.draw_label(
                    dc,
                    title,
                    RECT {
                        top: r.top + d(3),
                        bottom: r.top + d(26),
                        ..area
                    },
                    ink,
                    self.bold,
                    line,
                );
                self.draw_label(
                    dc,
                    apps,
                    RECT {
                        top: r.top + d(25),
                        bottom: r.bottom - d(3),
                        ..area
                    },
                    ink,
                    self.small,
                    line,
                );
            } else {
                let font = self.fit(dc, &value, area);
                self.draw_label(dc, &value, area, ink, font, DT_WORDBREAK);
            }
        }
        RestoreDC(dc, old);
    }
}

fn inset(mut r: RECT, n: i32) -> RECT {
    r.left += n;
    r.top += n;
    r.right -= n;
    r.bottom -= n;
    r
}

unsafe fn fill(dc: HDC, r: RECT, color: u32, radius: i32) {
    SetDCBrushColor(dc, color);
    if radius > 0 {
        SelectObject(dc, GetStockObject(NULL_PEN));
        SelectObject(dc, GetStockObject(DC_BRUSH));
        RoundRect(
            dc,
            r.left,
            r.top,
            r.right + 1,
            r.bottom + 1,
            radius * 2,
            radius * 2,
        );
    } else {
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
    }
}

unsafe extern "system" fn surface(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    let style = &*(data as *const DialogStyle);
    let c = style.colors;
    let dc = w as HDC;
    if style.layout.get() == Layout::Page {
        match msg {
            WM_PRINT if !dc.is_null() => {
                // DefWindowProc prints descendants into the caller's DC.
                // Reproduce the WS_CHILD clipping Windows applies on screen.
                let r = screen_rect(h);
                let (width, height) = (r.right - r.left, r.bottom - r.top);
                // Native scroll bars can reset the clipping region when
                // printing their non-client area, so bound the DC itself.
                if let Some(buffer) = Buffer::create(h, width, height) {
                    fill(
                        buffer.dc,
                        RECT {
                            left: 0,
                            top: 0,
                            right: width,
                            bottom: height,
                        },
                        c.surface,
                        0,
                    );
                    let result = DefSubclassProc(h, msg, buffer.dc as usize, l);
                    BitBlt(dc, 0, 0, width, height, buffer.dc, 0, 0, SRCCOPY);
                    return result;
                }
            }
            WM_MOUSEWHEEL | WM_VSCROLL if msg == WM_MOUSEWHEEL || l == 0 => {
                let mut info = SCROLLINFO {
                    cbSize: size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_ALL,
                    ..Default::default()
                };
                GetScrollInfo(h, SB_VERT, &mut info);
                let line = px(30, style.dpi);
                let pos = if msg == WM_MOUSEWHEEL {
                    info.nPos - ((w >> 16) as i16 as i32) * line / 40
                } else {
                    match (w & 65535) as i32 {
                        SB_LINEUP => info.nPos - line,
                        SB_LINEDOWN => info.nPos + line,
                        SB_PAGEUP => info.nPos - info.nPage as i32,
                        SB_PAGEDOWN => info.nPos + info.nPage as i32,
                        SB_TOP => 0,
                        SB_BOTTOM => info.nMax,
                        SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
                        _ => return 0,
                    }
                };
                style.scroll.set(pos);
                style.resize(h);
                return 0;
            }
            WM_COMMAND if l != 0 => {
                let child = l as HWND;
                let code = (w >> 16) as i32;
                let mut kind = [0u16; 30];
                GetClassNameW(child, kind.as_mut_ptr(), 30);
                let class = from_wide(&kind);
                if child == GetFocus()
                    && (code == EN_SETFOCUS as i32
                        || (class.eq_ignore_ascii_case("ComboBox") && code == CBN_SETFOCUS as i32)
                        || (class.eq_ignore_ascii_case("ListBox") && code == LBN_SETFOCUS as i32)
                        || (class.eq_ignore_ascii_case("Button") && code == BN_SETFOCUS as i32))
                    && let Some(p) = style.controls.borrow().iter().find(|p| p.child == child)
                {
                    let top = px(p.y, style.dpi);
                    let bottom = top + px(p.h.min(65), style.dpi);
                    let pos = style.scroll.get();
                    let page = client(h).bottom;
                    if top < pos || bottom > pos + page {
                        style.scroll.set(if top < pos {
                            top - px(24, style.dpi)
                        } else {
                            bottom - page + px(6, style.dpi)
                        });
                        style.resize(h);
                    }
                }
                if class.eq_ignore_ascii_case("Button") && code != BN_CLICKED as i32 {
                    return 0;
                }
                if code == CBN_SELCHANGE as i32 {
                    InvalidateRect(child, null(), 0);
                }
                return SendMessageW(GetParent(h), msg, w, l);
            }
            _ => {}
        }
    }
    match msg {
        WM_GETMINMAXINFO if l != 0 => {
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = style.minimum();
            0
        }
        WM_SIZE if w != SIZE_MINIMIZED as usize => {
            style.resize(h);
            0
        }
        WM_ERASEBKGND => {
            fill(dc, client(h), c.surface, 0);
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            let child = l as HWND;
            let mut kind = [0u16; 30];
            GetClassNameW(child, kind.as_mut_ptr(), 30);
            let class = from_wide(&kind);
            let bg = if class.eq_ignore_ascii_case("EDIT") {
                c.field
            } else {
                c.surface
            };
            SetTextColor(
                dc,
                if IsWindowEnabled(child) == 0 {
                    c.muted
                } else {
                    c.ink
                },
            );
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            GetStockObject(DC_BRUSH) as isize
        }
        WM_DRAWITEM if l != 0 && (*(l as *const DRAWITEMSTRUCT)).CtlType == ODT_LISTBOX => {
            style.item(&*(l as *const DRAWITEMSTRUCT));
            1
        }
        WM_DRAWITEM if l != 0 && (*(l as *const DRAWITEMSTRUCT)).CtlType == ODT_STATIC => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            let dc = item.hDC;
            let old = SaveDC(dc);
            fill(dc, item.rcItem, c.field, 0);
            if let Some(image) = style.preview.borrow().as_ref() {
                let r = inset(item.rcItem, px(8, style.dpi));
                image.draw(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, true);
            }
            RestoreDC(dc, old);
            1
        }
        WM_COMMAND if l != 0 && w >> 16 == CBN_SELCHANGE as usize => {
            InvalidateRect(l as HWND, null(), 0);
            DefSubclassProc(h, msg, w, l)
        }
        _ => DefSubclassProc(h, msg, w, l),
    }
}

unsafe extern "system" fn button(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let style = &*(data as *const DialogStyle);
    let paint = |dc| {
        if id == 1 {
            style.button(h, dc)
        } else {
            style.combo(h, dc)
        }
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            paint(dc);
            EndPaint(h, &p);
            0
        }
        WM_PRINTCLIENT | WM_PRINT => {
            paint(w as HDC);
            0
        }
        _ => {
            let result = DefSubclassProc(h, msg, w, l);
            if matches!(
                msg,
                WM_CHANGEUISTATE
                    | WM_ENABLE
                    | WM_SETFOCUS
                    | WM_KILLFOCUS
                    | BM_SETCHECK
                    | BM_SETSTATE
                    | BM_SETSTYLE
                    | WM_SETTEXT
                    | CB_SETCURSEL
                    | CB_SHOWDROPDOWN
                    | WM_LBUTTONUP
                    | WM_KEYUP
            ) {
                InvalidateRect(h, null(), 0);
            }
            result
        }
    }
}

#[cfg(test)]
mod visuals {
    use super::*;
    use std::cell::Cell;

    thread_local! {
        static PAGE: Cell<usize> = const { Cell::new(0) };
        static CAPTURE: Cell<Option<image::RgbaImage>> = const { Cell::new(None) };
    }

    /// Print the application's dialog client area directly into a DIB.
    /// No screen DC, desktop pixels, or unrelated window is sampled.
    fn snapshot(h: HWND) -> Option<image::RgbaImage> {
        let r = client(h);
        if r.right <= 0 || r.bottom <= 0 {
            return None;
        }
        let mut pixels = image::RgbaImage::new(r.right as u32, r.bottom as u32);
        unsafe {
            let buffer = Buffer::create(h, r.right, r.bottom)?;
            // WM_PRINT coordinates include the dialog's non-client frame.
            let mut bounds = WINDOWINFO {
                cbSize: size_of::<WINDOWINFO>() as u32,
                ..Default::default()
            };
            if GetWindowInfo(h, &mut bounds) == 0 {
                return None;
            }
            // Erase in client coordinates before translating the origin.
            SendMessageW(h, WM_ERASEBKGND, buffer.dc as usize, 0);
            SetViewportOrgEx(
                buffer.dc,
                bounds.rcWindow.left - bounds.rcClient.left,
                bounds.rcWindow.top - bounds.rcClient.top,
                null_mut(),
            );
            SendMessageW(
                h,
                WM_PRINT,
                buffer.dc as usize,
                (PRF_CLIENT | PRF_CHILDREN) as isize,
            );
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: r.right,
                    biHeight: -r.bottom,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let original = SelectObject(buffer.dc, buffer.old);
            let n = GetDIBits(
                buffer.dc,
                original,
                0,
                r.bottom as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            SelectObject(buffer.dc, original);
            if n != r.bottom {
                return None;
            }
        }
        for p in pixels.pixels_mut() {
            p.0.swap(0, 2);
            p[3] = 255;
        }
        Some(pixels)
    }

    unsafe extern "system" fn capture(_: HWND, _: u32, id: usize, _: u32) {
        let h = GetActiveWindow();
        let mut class = [0u16; 80];
        if h.is_null() || GetClassNameW(h, class.as_mut_ptr(), 80) == 0 || from_wide(&class) != FORM
        {
            return;
        }
        match PAGE.replace(0) {
            page @ 1..=5 => {
                SendMessageW(GetDlgItem(h, 20 + page as i32), BM_CLICK, 0, 0);
                return;
            }
            6 => {
                PAGE.set(7);
                SendMessageW(GetDlgItem(h, 25), BM_CLICK, 0, 0);
                return;
            }
            7 => {
                SendMessageW(GetDlgItem(GetDlgItem(h, 705), 552), BM_CLICK, 0, 0);
                return;
            }
            8 => {
                let r = screen_rect(h);
                SetWindowPos(
                    h,
                    null_mut(),
                    0,
                    0,
                    r.right - r.left + 140,
                    r.bottom - r.top + 72,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return;
            }
            9 => {
                SendMessageW(GetDlgItem(h, 700), WM_VSCROLL, SB_BOTTOM as usize, 0);
                return;
            }
            _ => {}
        }
        let copy = GetDlgItem(h, 406);
        if !copy.is_null() && IsWindowEnabled(copy) == 0 {
            return;
        }
        KillTimer(null_mut(), id);
        CAPTURE.set(snapshot(h));
        let pins = GetDlgItem(h, 705);
        if !pins.is_null() && visible(GetDlgItem(pins, 554)) {
            post(h, EVENT, 554, 0);
        }
        post(h, EVENT, 2, 0);
    }

    unsafe extern "system" fn timeout(_: HWND, _: u32, id: usize, _: u32) {
        KillTimer(null_mut(), id);
        PostQuitMessage(1);
    }

    fn check(name: &str, page: usize, open: impl FnOnce() -> Result<()>) {
        PAGE.set(page);
        let watchdog = unsafe { SetTimer(null_mut(), 0, 8000, Some(timeout)) };
        unsafe {
            SetTimer(null_mut(), 0, 75, Some(capture));
        }
        open().unwrap();
        unsafe {
            KillTimer(null_mut(), watchdog);
        }
        let image = CAPTURE.take().expect("dialog did not paint");
        let bg = image.get_pixel(0, 0);
        assert!(
            image.pixels().filter(|p| *p != bg).count() > 2000,
            "{name} appears blank"
        );
        image.save(format!("target/{name}.png")).unwrap();
    }

    #[test]
    #[ignore = "Captures native dialog controls on an isolated Windows desktop"]
    fn dialog_screenshots() {
        thread::spawn(|| {
            let _desktop = crate::ui::bench::Desktop::create();
            let root = std::env::temp_dir().join(format!("MaccyDialogs-{}", Uuid::new_v4()));
            let mut history = History::open(&root).unwrap();
            history.options.theme = "Light".into();
            history.options.language = "fr".into();
            history.options.paused = true;
            history.options.auto_preview = false;
            history.options.auto_update = false;
            history.options.hotkey = 0;
            history.options.limit = 1000;
            history.options.hide_tray = true;
            // Same synthetic profile as tests/visual/Visual.cs.
            for value in [
                "https://example.org/notes",
                "Rendez-vous à 14 h 30",
                "#245BD6",
                "Café, thé et chocolat",
                "Projet Maccy · Windows",
                "Ligne 1\r\nLigne 2",
                "Données de démonstration",
            ] {
                history.add(&Clip::from_text(value), "Fixture", "").unwrap();
            }
            let id = history.items[0].id;
            history.toggle_pin(id).unwrap();
            history.items[0].pin = Some("h".to_owned());
            let mut app = App::new(window().unwrap(), history, None, false).unwrap();
            check("preferences-light", 0, || app.settings());
            check("preferences-privacy", 1, || app.settings());
            check("preferences-shortcuts", 2, || app.settings());
            check("preferences-appearance", 3, || app.settings());
            check("preferences-updates", 4, || app.settings());
            check("preferences-light-pins", 5, || app.settings());
            check("preferences-resized", 8, || app.settings());
            check("preferences-scrolled", 9, || app.settings());
            check("smart-light", 0, || {
                app.smart_dialog(
                    &Clip::from_text(
                        "https://example.org/actualites?utm_medium=newsletter&lang=fr",
                    ),
                    "",
                )
                .map(|_| ())
            });
            app.colors = Palette::load("Dark");
            app.history.options.theme = "Dark".to_owned();
            check("preferences-dark", 3, || app.settings());
            check("preferences-pins", 5, || app.settings());
            check("preferences-delete", 6, || app.settings());
            assert_eq!(app.history.items[0].id, id);
            app.history
                .edit_item(
                    id,
                    "Confirmation de rendez-vous",
                    Some("h"),
                    Some("Bonjour {nom}, votre rendez-vous est prévu le {date} à {time}."),
                    Some("outlook, thunderbird"),
                    Some(true),
                )
                .unwrap();
            check("editor-dark", 0, || app.edit(id));
            check("template-dark", 0, || {
                app.prompt(&["nom".into(), "adresse".into()]).map(|_| ())
            });
            localization::set_language(Some("ar"));
            check("preferences-rtl", 2, || app.settings());
            drop(app);
            std::fs::remove_dir_all(&root).unwrap();
        })
        .join()
        .unwrap();
    }
}
