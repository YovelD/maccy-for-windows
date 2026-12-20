use super::*;
pub(super) fn when(ticks: i64) -> String {
    use chrono::{Datelike, Timelike};
    use windows::Win32::{Foundation::SYSTEMTIME, Globalization::*};
    let Some(utc) = chrono::DateTime::from_timestamp(ticks / 10_000_000 - 62_135_596_800, 0) else {
        return String::new();
    };
    let d = utc.with_timezone(&chrono::Local);
    let st = SYSTEMTIME {
        wYear: d.year() as u16,
        wMonth: d.month() as u16,
        wDay: d.day() as u16,
        wHour: d.hour() as u16,
        wMinute: d.minute() as u16,
        ..Default::default()
    };
    let (mut date, mut time) = ([0u16; 128], [0u16; 128]);
    unsafe {
        if GetDateFormatEx(None, DATE_SHORTDATE, Some(&st), None, Some(&mut date), None) > 0
            && GetTimeFormatEx(None, TIME_NOSECONDS, Some(&st), None, Some(&mut time)) > 0
        {
            return format!("{} {}", from_wide(&date), from_wide(&time));
        }
    }
    d.format("%x %H:%M").to_string()
}
impl App {
    pub fn invalidate_opening(&mut self) {
        self.opening = None;
        if !visible(self.h) {
            stop(self.h, RELEASE_FRAME);
            FRAME.with_borrow_mut(|f| f.buffer = None);
        }
    }
    pub fn destination(&mut self, window: HWND) {
        if window == self.h {
            return;
        }
        self.target = window;
        self.target_control = clipboard::focused_control(window);
        self.rows.app = clipboard::window_app(window).0;
    }
    pub fn return_focus(&self) {
        unsafe {
            if !self.target.is_null()
                && IsWindow(self.target) != 0
                && (GetForegroundWindow() == self.h || GetForegroundWindow().is_null())
            {
                SetForegroundWindow(self.target);
            }
        }
    }
    pub fn dismiss(&mut self, restore: bool) {
        accessibility::clear();
        self.cache.vector = None; // Never keep a second surface while hidden.
        self.reset_tip();
        if restore {
            self.return_focus()
        }
        show(self.h, false);
        stop(self.h, PREVIEW);
        stop(self.h, ENLARGE);
        self.release_preview();
        self.manual = None;
        self.rows.marks.clear();
        self.rows.hovered = None;
        self.pressed = None;
        self.focus = 0;
        if unsafe { GetWindowTextLengthW(self.body) } != 0 {
            set(self.body, "");
        }
        show(self.body, false);
        if !self.rows.query.is_empty() {
            set(self.query, "");
        }
        self.rows.query.clear();
        if self.opening.is_some() {
            timer(self.h, RELEASE_FRAME, 5000);
        } else {
            self.invalidate_opening();
        }
    }
    pub fn open(&mut self) -> Result<()> {
        unsafe {
            if visible(self.h) && self.keep {
                SetForegroundWindow(self.h);
                SetFocus(self.query);
                return Ok(());
            }
            self.cancel_stack();
            stop(self.h, RELEASE_FRAME);
            self.expire()?;
            self.destination(clipboard::foreground());
            self.manual = None;
            self.hide_preview();
            self.rows.marks.clear();
            self.rows.query.clear();
            if GetWindowTextLengthW(self.query) != 0 {
                set(self.query, "");
            }
            self.focus = 0;
            let p = &self.history.options;
            // A valid first frame also owns the pristine row order, scroll
            // position and selection. Avoid filtering and sorting them twice.
            let reuse_rows = self.opening.as_ref().is_some_and(|key| {
                key.revision == self.history.revision
                    && key.options == *p
                    && key.destination == self.rows.app
                    && key.keep == self.keep
            });
            if !reuse_rows {
                self.rows.refresh(&self.history.items, p, None);
                self.current = self.selected_id();
            }
            let icon = (p.position == 3).then(|| self.tray_rect()).flatten();
            let mut point = cursor();
            if let Some(r) = icon {
                point = POINT {
                    x: r.left,
                    y: r.top,
                }
            }
            let mut work = workarea(if p.position == 2 && !self.target.is_null() {
                MonitorFromWindow(self.target, MONITOR_DEFAULTTONEAREST)
            } else {
                MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST)
            });
            if !p.screen.is_empty()
                && let Some((_, r)) = monitors().into_iter().find(|(name, _)| name == &p.screen)
            {
                work = r
            }
            // Windows applies WM_GETMINMAXINFO even to programmatic moves.
            // A previous preview or presentation must not clamp this opening.
            FRAME.with_borrow_mut(|f| {
                f.preview = false;
                f.min_height = if p.presentation_mode { 255 } else { 176 };
            });
            let current = area(self.h);
            if current.left != work.left || current.top != work.top {
                SetWindowPos(
                    self.h,
                    null_mut(),
                    work.left,
                    work.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            let dpi = GetDpiForWindow(self.h).max(96) as i32;
            FRAME.with_borrow_mut(|f| f.dpi = dpi);
            let w = p.picker_width.unwrap_or(450).clamp(250, 16000);
            let l = Layout::new(w, 300, dpi, "", p, false);
            let h = (l.top + self.rows.total() + if p.hide_footer { 11 } else { 55 })
                .max(if p.presentation_mode { 255 } else { 205 })
                .min(p.picker_height.unwrap_or(800).clamp(176, 16000));
            let w = px(w, dpi).min(work.right - work.left);
            let h = px(h, dpi).min(work.bottom - work.top);
            let center = |r: RECT| POINT {
                x: (r.left + r.right - w) / 2,
                y: (r.top + r.bottom - h) / 2,
            };
            match p.position {
                1 => point = center(work),
                2 => {
                    point = center(if self.target.is_null() {
                        work
                    } else {
                        screen_rect(self.target)
                    })
                }
                3 => {
                    point = if let Some(r) = icon {
                        POINT {
                            x: (r.left + r.right - w) / 2,
                            y: if r.bottom + h <= work.bottom {
                                r.bottom
                            } else {
                                r.top - h
                            },
                        }
                    } else {
                        POINT {
                            x: work.right - w,
                            y: work.bottom - h,
                        }
                    }
                }
                4 => {
                    point = if let (Some(x), Some(y)) = (p.last_x, p.last_y) {
                        POINT {
                            x: work.left.saturating_add(x),
                            y: work.top.saturating_add(y),
                        }
                    } else {
                        center(work)
                    }
                }
                _ => {}
            }
            let (x, y) = (
                point.x.clamp(work.left, work.right - w),
                point.y.clamp(work.top, work.bottom - h),
            );
            let prev = screen_rect(self.h);
            if (
                prev.left,
                prev.top,
                prev.right - prev.left,
                prev.bottom - prev.top,
            ) != (x, y, w, h)
            {
                SetWindowPos(self.h, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            }
            if reuse_rows
                && self
                    .opening
                    .as_ref()
                    .is_some_and(|key| (key.width, key.height, key.dpi) == (w, h, dpi))
                && FRAME.with_borrow(|f| f.buffer.as_ref().is_some_and(|b| (b.w, b.h) == (w, h)))
            {
                InvalidateRect(self.h, null(), 0);
                if self.cache.thumbnails.len() > self.cache.complete.len() {
                    timer(self.h, ENLARGE, 100);
                }
            } else {
                self.relayout();
                self.draw();
                // Retain a single, small first frame only during rapid reopen.
                // Never reuse a presentation frame, even when unrevealed.
                if !self.history.options.presentation_mode
                    && i64::from(w) * i64::from(h) <= 1_048_576
                {
                    self.opening = Some(Opening {
                        revision: self.history.revision,
                        destination: self.rows.app.clone(),
                        width: w,
                        height: h,
                        dpi,
                        keep: self.keep,
                        options: self.history.options.clone(),
                    });
                }
            }
            ShowWindow(self.h, SW_SHOW);
            accessibility::sync(self);
            SetForegroundWindow(self.h);
            SetFocus(self.query);
            let mut point = cursor();
            ScreenToClient(self.h, &mut point);
            self.pointer = (point.x, point.y);
            self.schedule()?;
            UpdateWindow(self.h);
            Ok(())
        }
    }
    pub fn relayout(&mut self) {
        unsafe {
            let r = client(self.h);
            let dpi = GetDpiForWindow(self.h).max(96) as i32;
            if dpi != self.layout.dpi {
                self.cache.complete.clear();
                let font = make_font(px(13, dpi), 400, false, "");
                for h in [self.query, self.body] {
                    SendMessageW(h, WM_SETFONT, font as usize, 1);
                }
                DeleteObject(self.font);
                self.font = font;
            }
            let mut l = Layout::new(
                dip(r.right, dpi),
                dip(r.bottom, dpi),
                dpi,
                &self.rows.query,
                &self.history.options,
                self.preview.is_some(),
            );
            if self.preview.is_some() {
                l.list = self.original_width.min(l.w - 200).max(150)
            }
            self.layout = l;
            self.rows.ensure(l.height());
            if l.search {
                position(
                    self.query,
                    dpi,
                    48,
                    l.search_y + 8,
                    (l.list - 98).max(1),
                    21,
                )
            } else {
                position(self.query, dpi, -20, -20, 1, 1)
            }
            if let Some(preview) = &mut self.preview {
                preview.arrange(self.h, self.font, l);
                position(
                    self.body,
                    dpi,
                    l.list + 19,
                    preview.pane.body_y + 12,
                    (l.w - l.list - 55).max(1),
                    (preview.pane.info_y - preview.pane.body_y - 29).max(1),
                );
                show(self.body, !preview.is_image() || preview.show_ocr);
            } else {
                show(self.body, false)
            }
        }
    }
    pub fn save_size(&mut self, changed: usize) -> Result<()> {
        if !visible(self.h) {
            return Ok(());
        }
        self.relayout();
        let l = self.layout;
        let mut p = self.history.options.clone();
        let r = screen_rect(self.h);
        let a = area(self.h);
        if p.position == 4 {
            p.last_x = Some(r.left - a.left);
            p.last_y = Some(r.top - a.top);
        }
        if changed & 1 != 0 {
            if self.preview.is_some() {
                p.preview_width = Some((l.w - l.list).max(200))
            } else {
                p.picker_width = Some(l.list.max(250))
            }
        }
        if changed & 2 != 0 {
            p.picker_height = Some(l.h.max(176));
        }
        if p != self.history.options {
            self.history.configure(p)?
        }
        self.draw();
        Ok(())
    }
    pub fn refresh(&mut self, keep: Option<Uuid>) -> Result<()> {
        self.reset_tip();
        let before = self.current;
        self.rows
            .refresh(&self.history.items, &self.history.options, keep);
        self.current = self.selected_id();
        if self.history.options.presentation_mode && before != self.current {
            self.manual = None
        }
        self.relayout();
        self.schedule()?;
        self.draw();
        Ok(())
    }
    pub fn reset_query(&mut self, keep: Option<Uuid>) -> Result<()> {
        self.rows.query.clear();
        set(self.query, "");
        unsafe {
            SetFocus(self.query);
        }
        self.refresh(keep)
    }
    pub(super) fn select(&mut self, row: usize, mouse: bool) -> Result<()> {
        if row >= self.rows.indices.len() {
            return Ok(());
        }
        let was_focused = self.focus == 0;
        self.focus = 0;
        let changed = row != self.rows.selected;
        self.rows.selected = row;
        self.rows.hovered = mouse.then_some(row);
        self.current = self.selected_id();
        if mouse && !changed && was_focused && !self.history.options.presentation_mode {
            return Ok(());
        }
        if !mouse {
            self.rows.ensure(self.layout.height())
        }
        if changed {
            if self.history.options.presentation_mode {
                self.manual = None;
            }
            self.schedule()?;
            if let Some(e) = self.selected()
                && unsafe { windows_sys::Win32::UI::Accessibility::UiaClientsAreListening() != 0 }
            {
                let name = if self.history.options.presentation_mode {
                    t(&e.kind)
                } else {
                    &e.title
                };
                let label = t("{0}, {1} of {2}")
                    .replace("{1}", &(row + 1).to_string())
                    .replace("{2}", &self.rows.indices.len().to_string())
                    .replace("{0}", name);
                // Announce only to assistive technology. An ordinary window title
                // would also show the clip in unrelated tools that list windows.
                unsafe {
                    use windows::core::{BSTR, IUnknown, Interface};
                    use windows_sys::Win32::UI::Accessibility::*;
                    let mut raw = null_mut();
                    if UiaHostProviderFromHwnd(self.h, &mut raw) >= 0 && !raw.is_null() {
                        let provider = IUnknown::from_raw(raw);
                        let label = BSTR::from(label.as_str());
                        let activity = BSTR::from("HistorySelection");
                        UiaRaiseNotificationEvent(
                            provider.as_raw(),
                            NotificationKind_Other,
                            NotificationProcessing_MostRecent,
                            label.as_ptr(),
                            activity.as_ptr(),
                        );
                    }
                }
            }
        }
        self.draw();
        Ok(())
    }
    pub fn schedule(&mut self) -> Result<()> {
        stop(self.h, PREVIEW);
        let p = &self.history.options;
        if !visible(self.h)
            || self.selected().is_none()
            || self.manual == Some(false)
            || self.manual.is_none() && (!p.auto_preview || p.presentation_mode)
        {
            self.hide_preview()
        } else if self.manual == Some(true) || self.preview.is_some() {
            self.show_preview()?
        } else {
            timer(
                self.h,
                PREVIEW,
                p.delay.unwrap_or(1500).clamp(200, 100000) as u32,
            )
        }
        Ok(())
    }
    pub fn hide_preview(&mut self) {
        unsafe {
            if !self.release_preview() {
                return;
            }
            set(self.body, "");
            show(self.body, false);
            FRAME.with_borrow_mut(|f| f.preview = false);
            let r = screen_rect(self.h);
            SetWindowPos(
                self.h,
                null_mut(),
                0,
                0,
                px(self.original_width, self.layout.dpi),
                r.bottom - r.top,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            self.relayout();
        }
    }
    pub fn key(&mut self, chord: Chord) -> Result<bool> {
        unsafe {
            let Chord(v, m) = chord;
            if m & 3 == 3 && GetKeyState(VK_RMENU as i32) < 0 {
                return Ok(false);
            }
            if let Some(index) =
                (0..ACTIONS.len()).find(|&i| shortcut::gesture(i, &self.history.options) == chord)
            {
                self.action(index)?;
                return Ok(true);
            }
            if v == VK_ESCAPE {
                self.dismiss(true);
                return Ok(true);
            }
            if v == VK_TAB {
                if visible(self.body) {
                    SetFocus(if GetFocus() == self.body {
                        self.query
                    } else {
                        self.body
                    });
                } else {
                    self.focus = (self.focus + 1) % 3;
                    self.draw();
                }
                return Ok(true);
            }
            if GetFocus() == self.body {
                return Ok(false);
            }
            match v {
                VK_RETURN if self.focus == 2 => self.popup(false, None)?,
                VK_RETURN => self.use_selection(m)?,
                VK_PRIOR | VK_NEXT => self.select(
                    if v == VK_PRIOR {
                        0
                    } else {
                        self.rows.indices.len().saturating_sub(1)
                    },
                    false,
                )?,
                _ if matches!(v, VK_UP | VK_DOWN) || m == 2 && matches!(v, VK_N | VK_P) => {
                    let len = self.rows.indices.len();
                    let prev = v == VK_UP || v == VK_P;
                    let footer = !self.history.options.hide_footer;
                    let total = len + 1 + footer as usize;
                    let current = match self.focus {
                        1 => len,
                        2 => total - 1,
                        _ => self.rows.selected,
                    };
                    let next = if prev {
                        (current + total - 1) % total
                    } else {
                        (current + 1) % total
                    };
                    if next < len {
                        self.select(next, false)?
                    } else {
                        self.focus = if next == len && footer { 1 } else { 2 };
                        self.draw()
                    }
                }
                _ if m & 3 != 0 => {
                    let hit = self.rows.indices.iter().enumerate().find_map(|(r, &i)| {
                        let e = &self.history.items[i];
                        chord.matches_key(&self.rows.key(r, e)).then_some(e.id)
                    });
                    if let Some(id) = hit {
                        self.choose(vec![id], m, false)?
                    } else {
                        return Ok(false);
                    }
                }
                _ => return Ok(false),
            }
            Ok(true)
        }
    }
    pub fn mouse(&mut self, msg: u32, w: usize, l: isize) -> Result<()> {
        unsafe {
            let layout = self.layout;
            let point = xy(l);
            let (x, y) = (dip(point.0, layout.dpi), dip(point.1, layout.dpi));
            let hit = self.hit(x, y);
            let mut mods = if self.keep && GetForegroundWindow() != self.h {
                let held = |v: u16| u32::from(GetAsyncKeyState(v as i32) < 0);
                held(VK_MENU)
                    | (held(VK_CONTROL) << 1)
                    | (held(VK_SHIFT) << 2)
                    | ((held(VK_LWIN) | held(VK_RWIN)) << 3)
            } else {
                Chord::current(0).1
            };
            if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP) {
                // Use the state at the time Windows queued this click. The
                // keyboard may belong to another window in keep-on-top mode.
                use windows_sys::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT};
                mods = (mods & !6)
                    | (u32::from(w & MK_CONTROL as usize != 0) << 1)
                    | (u32::from(w & MK_SHIFT as usize != 0) << 2);
            }
            if msg != WM_MOUSEMOVE || point != self.pointer {
                self.reset_tip()
            }
            match msg {
                WM_MOUSEWHEEL => {
                    if let Some(preview) = &mut self.preview {
                        let mut screen_point = POINT {
                            x: point.0,
                            y: point.1,
                        };
                        ScreenToClient(self.h, &mut screen_point);
                        if dip(screen_point.x, layout.dpi) >= layout.list
                            && preview.pane.overflow > 0
                        {
                            preview.pane.scroll -= ((w >> 16) as i16 as i32) * 54 / 120;
                            self.relayout();
                            self.draw();
                            return Ok(());
                        }
                    }
                    let hovered = self.rows.hovered.take();
                    let next = (self.rows.scroll - ((w >> 16) as i16 as i32) * 108 / 120)
                        .clamp(0, (self.rows.total() - layout.height()).max(0));
                    if next != self.rows.scroll
                        || (hovered.is_some() && self.history.options.presentation_mode)
                    {
                        self.rows.scroll = next;
                        self.draw_list();
                    }
                }
                WM_MOUSELEAVE => {
                    if self.rows.hovered.take().is_some() && self.history.options.presentation_mode
                    {
                        self.draw_list()
                    }
                }
                WM_RBUTTONUP => {
                    if let Hit::Row(i) = hit {
                        self.select(i, true)?
                    }
                    self.popup(false, Some(cursor()))?
                }
                WM_LBUTTONDOWN => {
                    self.pressed = Some((hit, x, y));
                    SetCapture(self.h);
                    if let Hit::Row(i) = hit {
                        self.select(i, true)?
                    }
                }
                WM_CAPTURECHANGED => self.pressed = None,
                WM_MOUSEMOVE => {
                    if self.pointer == point {
                        return Ok(());
                    }
                    self.pointer = point;
                    if self.pressed.is_none() {
                        timer(self.h, HOVER, 660)
                    }
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                    if let Some((origin, x0, y0)) = self.pressed {
                        if origin == Hit::Scroll {
                            let range = (self.rows.total() - layout.height()).max(0);
                            self.rows.scroll = (y - layout.top).clamp(0, layout.height()) * range
                                / layout.height();
                            self.draw_list();
                            return Ok(());
                        }
                        if ((x - x0).abs() > 5 || (y - y0).abs() > 5)
                            && matches!(origin, Hit::Row(_) | Hit::Image)
                        {
                            let i = if let Hit::Row(i) = origin {
                                i
                            } else {
                                self.rows.selected
                            };
                            if let Some(e) =
                                self.rows.indices.get(i).map(|&i| &self.history.items[i])
                                && !e.thumbnail.is_empty()
                                && (e.pin.is_none()
                                    || x < 0
                                    || y < 0
                                    || x >= layout.w
                                    || y >= layout.h)
                            {
                                let id = e.id;
                                self.pressed = None;
                                ReleaseCapture();
                                self.drag(id)?;
                            }
                        }
                        return Ok(());
                    }
                    if let Hit::Row(i) = hit {
                        if self.rows.hovered != Some(i) {
                            self.select(i, true)?
                        }
                    } else if self.rows.hovered.take().is_some()
                        && self.history.options.presentation_mode
                    {
                        self.draw()
                    }
                }
                WM_LBUTTONUP => {
                    let pressed = self.pressed.take();
                    ReleaseCapture();
                    let Some((origin, _, _)) = pressed else {
                        return Ok(());
                    };
                    if origin != hit {
                        if let (Hit::Row(a), Hit::Row(b)) = (origin, hit)
                            && self.rows.query.is_empty()
                            && a < self.rows.indices.len()
                        {
                            let (first, next) = (
                                &self.history.items[self.rows.indices[a]],
                                &self.history.items[self.rows.indices[b]],
                            );
                            if first.pin.is_some()
                                && next.pin.is_some()
                                && self.rows.priority(first) == self.rows.priority(next)
                            {
                                let id = first.id;
                                self.history.move_pin_to(id, next.id)?;
                                self.refresh(Some(id))?;
                            }
                        }
                        return Ok(());
                    }
                    match hit {
                        Hit::Row(_) | Hit::Use => {
                            if mods == 2 && hit != Hit::Use {
                                self.action(5)?
                            } else {
                                self.use_selection(mods)?
                            }
                        }
                        Hit::Menu => self.popup(false, None)?,
                        Hit::Theme => self.popup(true, None)?,
                        Hit::Keep => {
                            self.keep = !self.keep;
                            self.draw();
                            SetFocus(self.query);
                        }
                        Hit::Search => {
                            SetFocus(self.query);
                        }
                        Hit::Command(i) => self.action(i)?,
                        Hit::Ocr => self.copy_ocr()?,
                        Hit::OcrTab | Hit::ImageTab => {
                            if let Some(preview) = &mut self.preview
                                && !preview.ocr.is_empty()
                            {
                                preview.show_ocr = hit == Hit::OcrTab;
                                set(self.body, &preview.ocr);
                                self.relayout();
                                self.draw();
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            Ok(())
        }
    }
}
