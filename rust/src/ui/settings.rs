//! Six native preferences pages. Changes are staged until Save, except for
//! editing, unpinning and deleting pins, which commit immediately.
use super::*;
use dialogs::{checked, choice};
use shell::THEMES;
impl App {
    pub(super) fn settings(&mut self) -> Result<()> {
        let f = Form::preferences(self.h, self.colors)?;
        let languages = localization::languages();
        let mut screens = vec![String::new()];
        screens.extend(monitors().into_iter().map(|(name, _)| name));
        let pages = Page::build(&f, self, &languages, &screens)?;
        let pins = &pages[5].1;
        let warning = pins.control(
            0,
            "STATIC",
            t("Delete this pin from clipboard history?"),
            SS_NOPREFIX,
            12,
            354,
            255,
            44,
        );
        let keep = pins.button(KEEP, t("Cancel"), 275, 362, 112);
        let remove = pins.button(REMOVE, t("Delete item"), 395, 362, 141);
        pins.relayout();
        let prompt = |asking: bool| {
            for h in [warning, keep, remove] {
                show(h, asking);
            }
            for id in [UNPIN, DELETE, EDIT] {
                show(field(&f, id), !asking);
            }
        };
        let mut requested = None;
        prompt(false);
        let cancel_width = (f.caption_width(t("Cancel")) + 12).clamp(76, 125);
        let save_width = (f.caption_width(t("Save")) + 12).clamp(76, 125);
        let cancel_x = 579 - save_width - cancel_width;
        let error = f.control(0, "STATIC", "", SS_NOPREFIX, 14, 475, cancel_x - 20, 57);
        f.button(2, t("Cancel"), cancel_x, 494, cancel_width);
        f.button(1, t("Save"), 586 - save_width, 494, save_width);
        let activate = |selected: usize| {
            for (i, page) in pages.iter().enumerate() {
                page.show(i == selected);
                message(field(&f, TAB + i), BM_SETCHECK, (i == selected) as usize, 0);
            }
        };
        let mut ids = Vec::new();
        let mut reset_position = false;
        let mut release: Option<String> = None;
        let (sender, receiver) = mpsc::channel();
        let h = |id| field(&f, id);
        let mut active = 0;
        dependencies(&f);
        refresh_pins(&f, &self.history, &mut ids);
        activate(active);
        f.open(field(&f, LANG));
        loop {
            let (mut id, notification) = f.next(self)?;
            if id == LIST_EVENT {
                id = if notification == VK_DELETE as usize {
                    DELETE
                } else {
                    EDIT
                };
            } else if (id == PIN_LIST && notification == LBN_DBLCLK as usize)
                || (id == 1 && unsafe { GetFocus() } == h(PIN_LIST))
            {
                id = EDIT;
            }
            if requested.is_some()
                && (matches!(id, 2 | KEEP | EDIT)
                    || (TAB..TAB + 6).contains(&id)
                    || (id == PIN_LIST && notification == LBN_SELCHANGE as usize))
            {
                requested = None;
                prompt(false);
                if matches!(id, 2 | KEEP) {
                    unsafe {
                        SetFocus(h(DELETE));
                    }
                    continue;
                }
            }
            match id {
                2 => return Ok(()),
                1 => {
                    let options =
                        match read_preferences(&f, self, &languages, &screens, reset_position) {
                            Ok(options) => options,
                            Err((field_id, msg)) => {
                                let focus = h(field_id);
                                active = pages
                                    .iter()
                                    .position(|page| page.0.contains(&focus))
                                    .unwrap_or(active);
                                activate(active);
                                unsafe {
                                    SetFocus(focus);
                                }
                                set(error, t(msg));
                                continue;
                            }
                        };
                    let change_startup = !self.packaged
                        && !self.testing
                        && checked(h(LOGIN)) != integration::startup_enabled();
                    let startup = if change_startup {
                        let before = integration::StartupValue::read()?;
                        if let Err(e) = integration::set_startup(checked(h(LOGIN))) {
                            set(error, &e.to_string());
                            continue;
                        }
                        Some(before)
                    } else {
                        None
                    };
                    if let Err(e) = self.apply(options) {
                        if let Some(before) = startup {
                            before.write()?;
                        }
                        set(error, t(&e.to_string()));
                        continue;
                    }
                    return Ok(());
                }
                n if (TAB..TAB + 6).contains(&n) => {
                    active = n - TAB;
                    activate(active);
                    if !self.packaged {
                        show(h(RELEASE), active == 4 && release.is_some());
                    }
                    if active == 5 {
                        refresh_pins(&f, &self.history, &mut ids);
                    }
                    set(error, "");
                }
                STARTUP => launch(f.h, "ms-settings:startupapps"),
                NOTIFICATIONS => launch(f.h, "ms-settings:notifications"),
                STORE => launch(f.h, "ms-windows-store://downloadsandupdates"),
                POLICY => read_only(
                    self,
                    f.h,
                    "Privacy policy (English)",
                    include_str!("../../../Store/Listing/Privacy.txt"),
                )?,
                REFERENCE => read_only(self, f.h, "Other keyboard controls", &references())?,
                RESET_POSITION => {
                    reset_position = true;
                    enabled(h(RESET_POSITION), false);
                }
                RESET_FORMATS => set(h(FORMATS), DEFAULT_IGNORED_FORMATS),
                ADD_APP => add_process(&f),
                EXPIRE | TRAY_VISIBLE => dependencies(&f),
                PRESENTATION => refresh_pins(&f, &self.history, &mut ids),
                RESTORE | RESET_KEYS => {
                    set(
                        h(OPENING),
                        &Chord::opening(&Preferences::default()).to_string(),
                    );
                    if id == RESET_KEYS {
                        for (i, (_, _, default)) in ACTIONS.iter().enumerate() {
                            set(h(OPENING + i + 1), default);
                        }
                    }
                }
                HOTKEY_EVENT..=0x3ffff => {
                    let chord = Chord((id - HOTKEY_EVENT) as u16, notification as u32);
                    let focus = unsafe { GetFocus() };
                    if chord == Chord(VK_BACK, 0) {
                        set(focus, "");
                    } else if chord.valid() {
                        set(focus, &chord.to_string());
                    }
                }
                EDIT | DELETE | UNPIN | REMOVE if active == 5 => {
                    let index = message(h(PIN_LIST), LB_GETCURSEL, 0, 0) as usize;
                    let Some(&key) = ids.get(index) else { continue };
                    if !self
                        .history
                        .items
                        .iter()
                        .any(|e| e.id == key && e.pin.is_some())
                    {
                        continue;
                    }
                    let result: Result<()> = match id {
                        EDIT => self.edit_owned(f.h, key),
                        UNPIN => self.history.toggle_pin(key).map_err(Into::into),
                        DELETE => {
                            requested = Some(key);
                            prompt(true);
                            unsafe {
                                SetFocus(keep);
                            }
                            continue;
                        }
                        REMOVE if requested == Some(key) => {
                            requested = None;
                            prompt(false);
                            self.history.delete(key).map_err(Into::into)
                        }
                        _ => continue,
                    };
                    match result {
                        Ok(()) => self.changed()?,
                        Err(e) => set(error, t(&e.to_string())),
                    }
                    refresh_pins(&f, &self.history, &mut ids);
                    unsafe {
                        SetFocus(h(PIN_LIST));
                    }
                }
                REPO if notification == EN_CHANGE as usize && !self.packaged => {
                    set(h(STATUS), "");
                    show(h(RELEASE), false);
                    release = None;
                }
                CHECK if !self.packaged && !self.testing => {
                    let repo = text(h(REPO));
                    release = None;
                    enabled(h(CHECK), false);
                    set(h(STATUS), t("Checking…"));
                    show(h(RELEASE), false);
                    let target = f.h as usize;
                    let tx = sender.clone();
                    thread::Builder::new()
                        .name("Update check".into())
                        .spawn(move || {
                            let result = integration::latest(&repo);
                            if tx.send((repo, result)).is_ok() {
                                post(target as HWND, WM_APP + 91, 0, 0);
                            }
                        })?;
                }
                RELEASE_EVENT if !self.packaged => {
                    let Ok((repo, result)) = receiver.try_recv() else {
                        continue;
                    };
                    enabled(h(CHECK), true);
                    if repo != text(h(REPO)) {
                        continue;
                    }
                    match result {
                        Err(key) => set(h(STATUS), t(&key)),
                        Ok(None) => set(h(STATUS), t("Maccy is up to date.")),
                        Ok(Some((version, url))) => {
                            set(
                                h(STATUS),
                                &t("Version {0} is available.").replace("{0}", &version),
                            );
                            release = Some(url);
                            show(h(RELEASE), active == 4);
                        }
                    }
                }
                RELEASE => {
                    if let Some(url) = &release {
                        launch(f.h, url);
                    }
                }
                _ => {}
            }
        }
    }
}
use windows_sys::Win32::{System::SystemServices::SS_NOPREFIX, UI::Controls::Dialogs::*};

const PAGES: [&str; 6] = [
    "General",
    "Privacy",
    "Shortcuts",
    "Appearance",
    "Updates",
    "Pins",
];
const SORTS: [&str; 3] = ["LastCopied", "FirstCopied", "MostCopied"];
const SEARCHES: [&str; 4] = ["Exact", "Fuzzy", "Regex", "Mixed"];
const UNITS: [&str; 4] = ["Hours", "Days", "Weeks", "Months"];
const HIGHLIGHTS: [&str; 4] = ["Bold", "Italic", "Underline", "Color"];
const SEARCH_FIELDS: [&str; 3] = ["Always", "DuringSearch", "Hidden"];
const TRAYS: [&str; 4] = ["Maccy", "Clipboard", "Scissors", "Paperclip"];
const POSITIONS: [&str; 5] = [
    "Pointer",
    "Screen center",
    "Active window",
    "Notification area",
    "Last position",
];

const TAB: usize = 20;
const PANEL: usize = 700;
const LANG: usize = 30;
const LIMIT: usize = 31;
const DISK: usize = 32;
const SORT: usize = 33;
const MODE: usize = 34;
const PASTE: usize = 35;
const PLAIN: usize = 36;
const BOTTOM: usize = 37;
const LOGIN: usize = 38;
const STARTUP: usize = 39;
const NOTIFY_CAPTURE: usize = 40;
const NOTIFY_COPY: usize = 41;
const SOUND: usize = 42;
const NOTIFICATIONS: usize = 43;
const PRESENTATION: usize = 50;
const EXPIRE: usize = 51;
const AMOUNT: usize = 52;
const UNIT: usize = 53;
const CAP_TEXT: usize = 54;
const CAP_IMAGE: usize = 55;
const CAP_FILE: usize = 56;
const ALLOW: usize = 57;
const APPS: usize = 58;
const ADD_APP: usize = 59;
const PATTERNS: usize = 60;
const FORMATS: usize = 61;
const RESET_FORMATS: usize = 62;
const CLEAR_QUIT: usize = 63;
const PAUSED: usize = 64;
const CONFIRM_CLEAR: usize = 65;
const CLEAR_SYSTEM: usize = 66;
const POLICY: usize = 67;
const RESTORE: usize = 70;
const RESET_KEYS: usize = 71;
const REFERENCE: usize = 72;
const THEME: usize = 80;
const POSITION: usize = 81;
const SCREEN: usize = 82;
const RESET_POSITION: usize = 83;
const IMAGE_HEIGHT: usize = 84;
const PREVIEW_WIDTH: usize = 85;
const AUTO_PREVIEW: usize = 86;
const DELAY: usize = 87;
const HIGHLIGHT: usize = 88;
const SEARCH_FIELD: usize = 89;
const SYMBOLS: usize = 90;
const TITLE: usize = 91;
const TYPES: usize = 92;
const APP_ICONS: usize = 93;
const SWATCHES: usize = 94;
const FOOTER: usize = 95;
const TRAY_VISIBLE: usize = 96;
const TRAY_ICON: usize = 97;
const TOOLTIP: usize = 98;
const REPO: usize = 110;
const AUTOMATIC: usize = 111;
const CHECK: usize = 112;
const STATUS: usize = 113;
const RELEASE: usize = 114;
const STORE: usize = 115;
const PIN_LIST: usize = 550;
const UNPIN: usize = 551;
const DELETE: usize = 552;
const EDIT: usize = 553;
const KEEP: usize = 554;
const REMOVE: usize = 555;
const OPENING: usize = 600;
const HOTKEY_EVENT: usize = 0x30000;
const LIST_EVENT: usize = 0x40000;
const RELEASE_EVENT: usize = 0x20000 + 91;

fn index(values: &[&str], value: &str) -> usize {
    values.iter().position(|v| *v == value).unwrap_or_default()
}

fn label(value: &str) -> &str {
    t(match value {
        "LastCopied" => "Last copied",
        "FirstCopied" => "First copied",
        "MostCopied" => "Most copied",
        "DuringSearch" => "During search",
        _ => value,
    })
}

fn enabled(h: HWND, on: bool) {
    unsafe {
        EnableWindow(h, on as i32);
    }
}

fn field(f: &Form, id: usize) -> HWND {
    unsafe {
        let direct = GetDlgItem(f.h, id as i32);
        if !direct.is_null() {
            return direct;
        }
        for n in 0..PAGES.len() {
            let page = GetDlgItem(f.h, (PANEL + n) as i32);
            if !page.is_null() {
                let child = GetDlgItem(page, id as i32);
                if !child.is_null() {
                    return child;
                }
            }
        }
        null_mut()
    }
}

fn message(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, msg, w, l) }
}

// Logical dimensions of the WPF ScrollViewer's content at 96 DPI.
// The viewport takes care of clipping and extending controls on resize.
const LEFT: i32 = 12;
const WIDTH: i32 = 528;
struct Page(Vec<HWND>, Form);

impl Page {
    fn build(
        f: &Form,
        app: &App,
        languages: &[(&str, String)],
        screens: &[String],
    ) -> Result<[Self; 6]> {
        for (i, key) in PAGES.iter().enumerate() {
            let caption = t(key);
            let extra = if app.colors.surface & 255 < 128 {
                24
            } else {
                12
            };
            let width = (f.caption_width(caption) + extra).clamp(54, 184);
            f.control(
                TAB + i,
                "BUTTON",
                caption,
                WS_TABSTOP
                    | (BS_AUTORADIOBUTTON | BS_PUSHLIKE | BS_MULTILINE) as u32
                    | if i == 0 { WS_GROUP } else { 0 },
                15,
                14,
                width,
                23,
            );
        }
        let page = |index, height| -> Result<Self> {
            Ok(Self(Vec::new(), f.page(PANEL + index, height)?))
        };
        let mut pages = [
            page(0, 492)?,
            page(1, if app.packaged { 732 } else { 700 })?,
            page(2, 635)?,
            page(3, 793)?,
            page(4, 240)?,
            page(5, 430)?,
        ];
        let p = &app.history.options;
        pages[0].general(app, languages);
        pages[1].privacy(p, app.packaged);
        pages[2].shortcuts(p);
        pages[3].appearance(p, screens);
        pages[4].updates(p, app.packaged);
        pages[5].pins(p);
        for page in &pages {
            if page.0.iter().any(|h| h.is_null()) {
                return Err(io::Error::last_os_error().into());
            }
            page.1.relayout();
        }
        Ok(pages)
    }

    fn show(&self, active: bool) {
        show(self.1.h, active);
    }

    fn label(&mut self, key: &str, y: i32, height: i32) {
        self.0.push(
            self.1
                .control(0, "STATIC", t(key), SS_NOPREFIX, LEFT, y, WIDTH, height),
        );
    }
    fn bold(&mut self, key: &str, y: i32, width: i32) {
        let h = self
            .1
            .control(0, "STATIC", t(key), SS_NOPREFIX, LEFT, y, width, 24);
        self.1.bold(h);
        self.0.push(h);
    }
    fn button(&mut self, id: usize, key: &str, y: i32) {
        let caption = t(key);
        let width = (self.1.caption_width(caption) + 18).clamp(76, WIDTH);
        let x = if matches!(id, RESTORE | RESET_KEYS) {
            LEFT + WIDTH - width.min(230)
        } else {
            LEFT
        };
        self.0.push(self.1.control(
            id,
            "BUTTON",
            caption,
            WS_TABSTOP,
            x,
            y,
            width.min(LEFT + WIDTH - x),
            26,
        ));
    }
    fn check(&mut self, id: usize, key: &str, val: bool, y: i32) {
        let h = self.1.control(
            id,
            "BUTTON",
            t(key),
            WS_TABSTOP | (BS_AUTOCHECKBOX | BS_MULTILINE) as u32,
            LEFT,
            y,
            WIDTH,
            28,
        );
        message(h, BM_SETCHECK, val as usize, 0);
        self.0.push(h);
    }
    fn combo(&mut self, id: usize, key: &str, values: &[&str], value: &str, y: i32) {
        self.label(key, y, 21);
        let names: Vec<_> = values.iter().map(|s| label(s)).collect();
        self.0.push(
            self.1
                .combo(id, &names, index(values, value), LEFT, y + 22, WIDTH),
        );
    }
    fn input(&mut self, id: usize, value: &str, x: i32, y: i32, width: i32, height: i32) {
        let style = if height > 30 {
            WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32
        } else {
            ES_AUTOHSCROLL as u32
        };
        let h = self.1.control(
            id,
            "EDIT",
            value,
            WS_TABSTOP | WS_BORDER | style,
            x,
            y,
            width,
            height,
        );
        let margins = px(5, self.1.dpi);
        message(h, EM_SETMARGINS, 3, (margins * 65537) as isize);
        if (OPENING..=OPENING + ACTIONS.len()).contains(&id) {
            message(h, EM_SETREADONLY, 1, 0);
        }
        self.0.push(h);
    }
    fn number(&mut self, id: usize, key: &str, n: i32, y: i32) {
        self.label(key, y, 21);
        self.input(id, &n.to_string(), LEFT, y + 22, WIDTH, 25);
    }
    fn general(&mut self, app: &App, languages: &[(&str, String)]) {
        let p = &app.history.options;
        let names: Vec<_> = std::iter::once(t("System language"))
            .chain(languages.iter().map(|(_, n)| n.as_str()))
            .collect();
        let selection = languages
            .iter()
            .position(|(code, _)| *code == p.language)
            .map_or(0, |i| i + 1);
        self.label("Interface language", 17, 20);
        self.0
            .push(self.1.combo(LANG, &names, selection, LEFT, 39, WIDTH));
        self.number(LIMIT, "Unpinned history limit", p.limit, 68);
        self.0.push(
            self.1
                .control(DISK, "STATIC", "", SS_NOPREFIX, LEFT, 117, WIDTH, 22),
        );
        self.combo(SORT, "Sort history by", &SORTS, &p.sort, 143);
        self.combo(MODE, "Search mode", &SEARCHES, &p.search, 194);
        self.check(
            PASTE,
            "Paste automatically on selection",
            p.paste_by_default,
            241,
        );
        self.check(
            PLAIN,
            "Remove formatting by default",
            p.plain_by_default,
            271,
        );
        self.check(
            BOTTOM,
            "Show pinned items at the bottom",
            p.pins_at_bottom,
            301,
        );
        if app.packaged {
            self.button(STARTUP, "Manage startup in Windows", 332);
        } else {
            self.check(
                LOGIN,
                "Start Maccy when I sign in",
                !app.testing && integration::startup_enabled(),
                331,
            );
        }
        self.check(
            NOTIFY_CAPTURE,
            "Notify when a copy is captured",
            p.notify_on_capture,
            361,
        );
        self.check(
            NOTIFY_COPY,
            "Notify when an item is copied from history",
            p.notify_on_selection,
            391,
        );
        self.check(
            SOUND,
            "Play a sound on capture and selection",
            p.play_feedback_sound,
            421,
        );
        self.button(NOTIFICATIONS, "Windows notification settings", 454);
    }
    fn privacy(&mut self, p: &Preferences, packaged: bool) {
        self.check(PRESENTATION, "Presentation mode", p.presentation_mode, 13);
        self.0.push(self.1.control(
            0,
            "STATIC",
            t("Hover over an item to remove the blur."),
            SS_NOPREFIX,
            32,
            41,
            WIDTH - 20,
            21,
        ));
        self.check(
            EXPIRE,
            "Delete unpinned items after their last copy",
            p.retention_amount > 0,
            66,
        );
        self.input(
            AMOUNT,
            &p.retention_amount.max(1).to_string(),
            32,
            95,
            94,
            25,
        );
        let units: Vec<_> = UNITS.iter().copied().map(t).collect();
        self.0.push(
            self.1
                .combo(UNIT, &units, index(&UNITS, &p.retention_unit), 134, 95, 135),
        );
        self.label(
            "Applies to existing history when you save. The Windows clipboard stays unchanged.",
            124,
            40,
        );
        self.check(
            CAP_TEXT,
            "Capture text (including HTML and RTF)",
            !p.skip_text,
            168,
        );
        self.check(CAP_IMAGE, "Capture images", !p.skip_images, 198);
        self.check(CAP_FILE, "Capture files", !p.skip_files, 228);
        self.check(ALLOW, "Capture only from the listed apps", p.allowlist, 258);
        self.label("Applications (process names separated by commas)", 292, 21);
        self.input(APPS, &p.ignored_apps, LEFT, 314, WIDTH, 25);
        self.button(ADD_APP, "Add application…", 343);
        self.label(
            "Exclude matching text (one regular expression per line)",
            377,
            21,
        );
        self.input(PATTERNS, &p.patterns, LEFT, 399, WIDTH, 53);
        self.label(
            "Ignore clipboard formats (one name or numeric ID per line)",
            458,
            21,
        );
        self.input(FORMATS, &p.ignored_formats, LEFT, 480, WIDTH, 53);
        self.button(RESET_FORMATS, "Reset format exclusions", 538);
        self.check(
            CLEAR_QUIT,
            "Clear unpinned history on exit",
            p.clear_on_quit,
            570,
        );
        self.check(PAUSED, "Pause capture", p.paused, 600);
        self.check(
            CONFIRM_CLEAR,
            "Ask before clearing history",
            !p.skip_clear_prompt,
            630,
        );
        self.check(
            CLEAR_SYSTEM,
            "Also empty the Windows clipboard when clearing history",
            p.clear_clipboard,
            660,
        );
        if packaged {
            self.button(POLICY, "Privacy policy (English)", 692);
        }
    }
    fn shortcuts(&mut self, p: &Preferences) {
        self.label(
            "Focus a field and press the new shortcut. Backspace clears it.",
            11,
            25,
        );
        self.bold("Global shortcut", 37, WIDTH);
        self.0.push(self.1.control(
            0,
            "STATIC",
            t("Open history"),
            SS_NOPREFIX,
            LEFT,
            67,
            350,
            21,
        ));
        self.input(OPENING, &Chord::opening(p).to_string(), 374, 62, 166, 27);
        self.button(RESTORE, "Restore Ctrl+Shift+C", 93);
        self.bold("In the history window", 137, 248);
        self.button(RESET_KEYS, "Reset all shortcuts", 134);
        for (i, &(_, key, _)) in ACTIONS.iter().enumerate() {
            let y = 166 + i as i32 * 33;
            self.0.push(
                self.1
                    .control(0, "STATIC", t(key), SS_NOPREFIX, LEFT, y + 4, 350, 23),
            );
            self.input(
                OPENING + i + 1,
                &shortcut::gesture(i, p).to_string(),
                374,
                y,
                166,
                27,
            );
        }
        self.button(REFERENCE, "Other keyboard controls", 599);
    }
    fn appearance(&mut self, p: &Preferences, screens: &[String]) {
        self.combo(THEME, "History theme", &THEMES, &p.theme, 17);
        self.combo(
            POSITION,
            "Open history at",
            &POSITIONS,
            POSITIONS.get(p.position as usize).unwrap_or(&"Pointer"),
            68,
        );
        let names: Vec<_> = screens
            .iter()
            .map(|s| {
                if s.is_empty() {
                    t("Automatic")
                } else {
                    s.as_str()
                }
            })
            .collect();
        self.label("Display", 119, 21);
        self.0.push(
            self.1.combo(
                SCREEN,
                &names,
                screens
                    .iter()
                    .position(|s| s == &p.screen)
                    .unwrap_or_default(),
                LEFT,
                141,
                WIDTH,
            ),
        );
        self.button(RESET_POSITION, "Reset saved popup position", 169);
        self.number(
            IMAGE_HEIGHT,
            "Maximum history image height (1–200)",
            p.image_height.unwrap_or(40).clamp(1, 200),
            203,
        );
        self.number(
            PREVIEW_WIDTH,
            "Preview pane width",
            p.preview_width.unwrap_or(400).max(200),
            255,
        );
        self.check(
            AUTO_PREVIEW,
            "Open preview automatically",
            p.auto_preview,
            303,
        );
        self.number(
            DELAY,
            "Preview delay (milliseconds)",
            p.delay.unwrap_or(500),
            337,
        );
        self.combo(
            HIGHLIGHT,
            "Highlight search matches",
            &HIGHLIGHTS,
            &p.highlight,
            389,
        );
        self.combo(
            SEARCH_FIELD,
            "Show search field",
            &SEARCH_FIELDS,
            &p.search_field,
            440,
        );
        let checks = [
            (SYMBOLS, "Show whitespace symbols", !p.hide_symbols),
            (TITLE, "Show title", !p.hide_title),
            (TYPES, "Show item type icons", !p.hide_type_icons),
            (APP_ICONS, "Show source application icons", p.show_app_icons),
            (SWATCHES, "Show hex color swatches", !p.hide_swatches),
            (FOOTER, "Show footer", !p.hide_footer),
            (TRAY_VISIBLE, "Show notification area icon", !p.hide_tray),
        ];
        for (i, (id, key, value)) in checks.into_iter().enumerate() {
            self.check(id, key, value, 489 + i as i32 * 30);
        }
        self.combo(
            TRAY_ICON,
            "Notification area icon",
            &TRAYS,
            &p.tray_icon,
            704,
        );
        self.check(
            TOOLTIP,
            "Show recent copy in the icon tooltip",
            p.recent_in_tray,
            752,
        );
    }
    fn updates(&mut self, p: &Preferences, packaged: bool) {
        if packaged {
            self.label(
                "Microsoft Store manages updates for this installation.",
                17,
                45,
            );
            self.button(STORE, "Open Microsoft Store updates", 66);
        } else {
            self.label("Windows release repository (owner/name)", 17, 21);
            let name = if p.update_repository.trim().is_empty() {
                integration::DEFAULT_REPOSITORY
            } else {
                p.update_repository.trim()
            };
            self.input(REPO, name, LEFT, 39, WIDTH, 25);
            self.check(
                AUTOMATIC,
                "Check for updates at startup and daily",
                p.auto_update,
                65,
            );
            self.button(CHECK, "Check for updates", 94);
            self.0.push(
                self.1
                    .control(STATUS, "STATIC", "", SS_NOPREFIX, LEFT, 128, WIDTH, 66),
            );
            self.button(RELEASE, "View release", 198);
        }
    }
    fn pins(&mut self, p: &Preferences) {
        self.1.stretch(87, 355);
        self.0.push(
            self.1
                .heading(t("Contextual pins and templates"), 14, 12, WIDTH),
        );
        let pin = shortcut::gesture(0, p).to_string();
        let hint=t("Pin an item in history with {0}. Select a pin here to choose its apps or edit its template.")
            .replace("{0}",if pin.is_empty(){t("Pin / unpin")}else{&pin});
        self.label(&hint, 39, 44);
        let list = self.1.control(
            PIN_LIST,
            "LISTBOX",
            "",
            WS_TABSTOP | WS_BORDER | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            14,
            87,
            522,
            268,
        );
        message(list, LB_SETITEMHEIGHT, 0, px(54, self.1.dpi) as isize);
        self.0.push(list);
        self.0.push(self.1.button(UNPIN, t("Unpin"), 145, 362, 95));
        self.0
            .push(self.1.button(DELETE, t("Delete item"), 248, 362, 142));
        self.0
            .push(self.1.button(EDIT, t("Edit pin…"), 398, 362, 140));
        self.label("Changes and deletions take effect immediately.", 398, 30);
    }
}

type Validation<T> = std::result::Result<T, (usize, &'static str)>;

fn assign_shortcuts(p: &mut Preferences, items: &[Entry], names: &[String]) -> Validation<()> {
    let mut used = HashSet::new();
    for (n, name) in names.iter().enumerate() {
        let chord = Chord::parse(name).ok_or((OPENING + n, "Choose a valid shortcut."))?;
        if chord.0 != 0 && (chord.reserved() || !used.insert(chord)) {
            return Err((
                OPENING + n,
                "Choose distinct shortcuts that are not reserved.",
            ));
        }
        match n {
            0 => {
                p.hotkey = i32::from(chord.0);
                p.opening_modifiers = Some(chord.1 as i32);
            }
            1 => p.pin_gesture = Some(name.clone()),
            2 => p.delete_gesture = Some(name.clone()),
            3 => p.preview_gesture = Some(name.clone()),
            _ => {
                p.picker_gestures
                    .insert(ACTIONS[n - 1].0.to_owned(), name.clone());
            }
        }
    }
    for key in items
        .iter()
        .filter_map(|e| e.pin.as_deref())
        .filter(|k| !k.is_empty())
    {
        if shortcut::pin_label(key, p).is_empty() {
            return Err((
                OPENING,
                "Keep a Ctrl or Alt shortcut available for each pin.",
            ));
        }
    }
    Ok(())
}

fn read_preferences(
    f: &Form,
    app: &App,
    languages: &[(&str, String)],
    screens: &[String],
    reset_position: bool,
) -> Validation<Preferences> {
    let get = |id| text(field(f, id));
    let yes = |id| checked(field(f, id));
    let selection = |id| choice(field(f, id));
    let number = |id| get(id).trim().parse::<i32>().unwrap_or_default();
    let mut p = app.history.options.clone();
    p.retention_amount = if yes(EXPIRE) {
        let n = number(AMOUNT);
        if n <= 0 {
            return Err((AMOUNT, "Enter a whole number greater than zero."));
        }
        n
    } else {
        0
    };
    p.retention_unit = UNITS[selection(UNIT)].into();
    let limit = number(LIMIT);
    if !valid_limit(limit, p.limit) {
        return Err((LIMIT, "Choose a history limit between 1 and 999."));
    }
    p.limit = limit;
    let height = number(IMAGE_HEIGHT);
    if !(1..=200).contains(&height) {
        return Err((IMAGE_HEIGHT, "Choose an image height between 1 and 200."));
    }
    p.image_height = Some(height);
    let width = number(PREVIEW_WIDTH);
    if width < 200 {
        return Err((PREVIEW_WIDTH, "Choose a preview width of at least 200."));
    }
    p.preview_width = Some(width);
    let delay = number(DELAY);
    if !(200..=100000).contains(&delay) {
        return Err((DELAY, "Choose a preview delay between 200 and 100000 ms."));
    }
    p.delay = Some(delay);
    let names = (OPENING..=OPENING + ACTIONS.len())
        .map(get)
        .collect::<Vec<_>>();
    assign_shortcuts(&mut p, &app.history.items, &names)?;
    p.ignored_formats = get(FORMATS);
    p.patterns = get(PATTERNS);
    if !clipboard::valid_formats(&p.ignored_formats) {
        return Err((
            FORMATS,
            "Enter format names up to 255 characters or IDs from 1 to 65535.",
        ));
    }
    if !clipboard::valid_patterns(&p.patterns) {
        return Err((PATTERNS, "Invalid regular expression."));
    }
    if !app.packaged {
        p.update_repository = get(REPO).trim().into();
        if !p.update_repository.is_empty() && !integration::valid_repository(&p.update_repository) {
            return Err((REPO, "Enter the Windows release repository (owner/name)."));
        }
        p.auto_update = yes(AUTOMATIC);
    }
    p.language = selection(LANG)
        .checked_sub(1)
        .and_then(|n| languages.get(n))
        .map_or("", |(code, _)| code)
        .into();
    p.sort = SORTS[selection(SORT)].into();
    p.search = SEARCHES[selection(MODE)].into();
    p.paste_by_default = yes(PASTE);
    p.plain_by_default = yes(PLAIN);
    p.pins_at_bottom = yes(BOTTOM);
    p.notify_on_capture = yes(NOTIFY_CAPTURE);
    p.notify_on_selection = yes(NOTIFY_COPY);
    p.play_feedback_sound = yes(SOUND);
    p.ignored_apps = get(APPS).trim().into();
    p.skip_text = !yes(CAP_TEXT);
    p.skip_images = !yes(CAP_IMAGE);
    p.skip_files = !yes(CAP_FILE);
    p.allowlist = yes(ALLOW);
    p.clear_on_quit = yes(CLEAR_QUIT);
    p.presentation_mode = yes(PRESENTATION);
    p.paused = yes(PAUSED);
    p.skip_clear_prompt = !yes(CONFIRM_CLEAR);
    p.clear_clipboard = yes(CLEAR_SYSTEM);
    p.theme = THEMES[selection(THEME)].into();
    p.position = selection(POSITION) as i32;
    p.screen = screens[selection(SCREEN)].clone();
    if reset_position {
        p.last_x = None;
        p.last_y = None;
    }
    p.auto_preview = yes(AUTO_PREVIEW);
    p.highlight = HIGHLIGHTS[selection(HIGHLIGHT)].into();
    p.search_field = SEARCH_FIELDS[selection(SEARCH_FIELD)].into();
    p.tray_icon = TRAYS[selection(TRAY_ICON)].into();
    p.hide_symbols = !yes(SYMBOLS);
    p.hide_title = !yes(TITLE);
    p.hide_type_icons = !yes(TYPES);
    p.show_app_icons = yes(APP_ICONS);
    p.hide_swatches = !yes(SWATCHES);
    p.hide_footer = !yes(FOOTER);
    p.hide_tray = !yes(TRAY_VISIBLE);
    p.recent_in_tray = yes(TOOLTIP);
    Ok(p)
}

fn valid_limit(limit: i32, prior: i32) -> bool {
    (1..=999).contains(&limit) || (limit == 1000 && prior == 1000)
}

fn pin_label(entry: &Entry, prefs: &Preferences, private: bool) -> String {
    let key = shortcut::pin_label(entry.pin.as_deref().unwrap_or_default(), prefs);
    let title = if private {
        t(&entry.kind).to_owned()
    } else {
        entry.title.replace(['\r', '\n', '\t'], " ")
    };
    let apps = if private {
        t("Presentation mode")
    } else if entry.pin_apps.is_empty() {
        t("No app priority")
    } else {
        &entry.pin_apps
    };
    format!("{key}\t{title}\t{apps}")
}

fn refresh_pins(f: &Form, history: &History, ids: &mut Vec<Uuid>) {
    let h = field(f, PIN_LIST);
    let index = message(h, LB_GETCURSEL, 0, 0).max(0) as usize;
    let selected = ids.get(index).copied();
    let private = history.options.presentation_mode || checked(field(f, PRESENTATION));
    let redraw = visible(h);
    if redraw {
        message(h, WM_SETREDRAW, 0, 0);
    }
    message(h, LB_RESETCONTENT, 0, 0);
    ids.clear();
    for entry in history.items.iter().filter(|e| e.pin.is_some()) {
        let label = wide(&pin_label(entry, &history.options, private));
        if message(h, LB_ADDSTRING, 0, label.as_ptr() as isize) >= 0 {
            ids.push(entry.id);
        }
    }
    if !ids.is_empty() {
        let n = ids
            .iter()
            .position(|&id| Some(id) == selected)
            .unwrap_or_else(|| index.min(ids.len() - 1));
        message(h, LB_SETCURSEL, n, 0);
    }
    if redraw {
        message(h, WM_SETREDRAW, 1, 0);
        unsafe {
            InvalidateRect(h, null(), 1);
        }
    }
    for id in [UNPIN, DELETE, EDIT] {
        enabled(field(f, id), !ids.is_empty());
    }
    let bytes = history.storage_bytes();
    set(
        field(f, DISK),
        &t("History on disk: {0:N1} MiB")
            .replace("{0:N1}", &format!("{:.1}", bytes as f64 / 1048576.0)),
    );
}

fn dependencies(f: &Form) {
    for id in [AMOUNT, UNIT] {
        enabled(field(f, id), checked(field(f, EXPIRE)));
    }
    for id in [TRAY_ICON, TOOLTIP] {
        enabled(field(f, id), checked(field(f, TRAY_VISIBLE)));
    }
}

fn add_process(f: &Form) {
    let mut path = vec![0u16; 32768];
    let filter = wide(&(t("Applications (*.exe)|*.exe").replace('|', "\0") + "\0"));
    let mut req = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: f.h,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_FILEMUSTEXIST
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut req) } == 0 {
        return;
    }
    let path = from_wide(&path);
    let Some(name) = std::path::Path::new(&path)
        .file_stem()
        .and_then(|s| s.to_str())
    else {
        return;
    };
    let prior = text(field(f, APPS));
    if !clipboard::matches_app(name, &prior) {
        let updated = if prior.trim().is_empty() {
            name.to_owned()
        } else {
            format!("{}, {name}", prior.trim_end())
        };
        set(field(f, APPS), &updated);
    }
}

fn references() -> String {
    [
        (
            "Copy / paste (reversed with automatic paste)",
            "Enter / Alt+Enter",
        ),
        ("Paste with alternate formatting", "Alt+Shift+Enter"),
        ("Select / paste a recent item", "Ctrl+1…9 / Alt+1…9"),
        ("Select / paste a pin", t("Displayed key / Alt + key")),
        ("Previous / next item", "↑ / ↓ · Ctrl+P / Ctrl+N"),
        ("First / last result", "Page Up / Page Down"),
        ("Save edits", "Ctrl+Enter"),
        ("Paste next stack item", "Ctrl+V"),
        ("Mark with the mouse", t("Ctrl+click")),
        ("Pause capture from the tray", t("Alt+click")),
        ("Ignore next copy from the tray", t("Alt+Shift+click")),
        ("Close or cancel", "Esc"),
    ]
    .into_iter()
    .map(|(name, keys)| format!("{}    ·    {keys}", t(name)))
    .collect::<Vec<_>>()
    .join("\r\n\r\n")
}

fn read_only(app: &mut App, owner: HWND, title: &str, content: &str) -> Result<()> {
    let form = Form::new(owner, t(title), 590, 435, app.colors)?;
    form.stretch(14, 379);
    let content = content.replace("\r\n", "\n").replace('\n', "\r\n");
    let body = form.control(
        100,
        "EDIT",
        &content,
        WS_TABSTOP | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
        14,
        14,
        562,
        365,
    );
    form.button(1, "OK", 467, 391, 109);
    form.open(body);
    message(body, EM_SETSEL, 0, 0);
    while !matches!(form.next(app)?.0, 1 | 2) {}
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_conflicts_and_legacy_history_limit() {
        let mut options = Preferences::default();
        let mut keys = vec![Chord::opening(&options).to_string()];
        keys.extend(ACTIONS.iter().map(|(_, _, key)| key.to_string()));
        assign_shortcuts(&mut options, &[], &keys).unwrap();
        keys[1] = keys[2].clone();
        assert_eq!(
            assign_shortcuts(&mut options, &[], &keys).unwrap_err().0,
            OPENING + 2
        );
        keys[1] = "Ctrl+V".into();
        assert!(assign_shortcuts(&mut options, &[], &keys).is_err());
        keys[1] = "Alt+K".into();
        let pin = Entry {
            pin: Some("k".into()),
            ..Default::default()
        };
        assert!(assign_shortcuts(&mut options, &[pin], &keys).is_err());
        assert!(!valid_limit(1000, 999));
        assert!(valid_limit(1000, 1000));
        assert!(valid_limit(1, 1000));
        assert!(!valid_limit(0, 200));
    }

    #[test]
    fn presentation_masks_pin_contents_and_context() {
        let pin = Entry {
            kind: "Text".into(),
            title: "private message".into(),
            pin_apps: "sensitive".into(),
            pin: Some("b".into()),
            ..Default::default()
        };
        let p = Preferences::default();
        assert!(pin_label(&pin, &p, false).contains("private message"));
        let private = pin_label(&pin, &p, true);
        assert!(!private.contains("private message"));
        assert!(!private.contains("sensitive"));
    }

    #[test]
    #[ignore = "Uses a private Windows desktop to create native preference controls"]
    fn native_preferences() {
        thread::spawn(|| {
            let _desktop = crate::ui::bench::Desktop::create();
            let root = std::env::temp_dir().join(format!("MaccySettings-{}", Uuid::new_v4()));
            let mut history = History::open(&root).unwrap();
            history.options.theme = "Light".into();
            let mut app = App::new(window().unwrap(), history, None, false).unwrap();
            let languages = localization::languages();
            let screens = [String::new(), "Fixture".to_string()];
            for &(code, _) in &languages {
                localization::set_language(Some(code));
                app.history.options.language = code.to_owned();
                app.packaged = code == "fr";
                let f = Form::preferences(app.h, app.colors).unwrap();
                let pages = Page::build(&f, &app, &languages, &screens).unwrap();
                assert_eq!(text(field(&f, TAB)), t("General"));
                assert_eq!(text(field(&f, EDIT)), t("Edit pin…"));
                assert_eq!(field(&f, REPO).is_null(), app.packaged);
                assert_eq!(field(&f, STARTUP).is_null(), !app.packaged);
                assert_eq!(field(&f, LOGIN).is_null(), app.packaged);
                if code == "fr" {
                    pages[0].show(true);
                    f.open(field(&f, LANG));
                    let panel = pages[0].1.h;
                    let button = field(&f, NOTIFICATIONS);
                    let bounds = screen_rect(panel);
                    assert!(screen_rect(button).bottom > bounds.bottom);
                    unsafe {
                        SetFocus(button);
                    }
                    assert!(screen_rect(button).bottom <= bounds.bottom);
                    message(panel, WM_VSCROLL, SB_TOP as usize, 0);
                    assert!(screen_rect(button).bottom > bounds.bottom);
                    message(panel, WM_MOUSEWHEEL, ((-120i16) as u16 as usize) << 16, 0);
                    assert!(screen_rect(button).bottom <= bounds.bottom);
                    let mut limits = MINMAXINFO::default();
                    message(f.h, WM_GETMINMAXINFO, 0, &mut limits as *mut _ as isize);
                    let minimum = limits.ptMinTrackSize;
                    assert!(minimum.x >= px(404, f.dpi) && minimum.y >= px(321, f.dpi));
                    let original = screen_rect(f.h);
                    let resize = |w, h| unsafe {
                        SetWindowPos(
                            f.h,
                            null_mut(),
                            0,
                            0,
                            w,
                            h,
                            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                        )
                    };
                    resize(minimum.x, minimum.y);
                    assert!(client(panel).bottom < bounds.bottom - bounds.top);
                    resize(
                        original.right - original.left + 160,
                        original.bottom - original.top + px(128, f.dpi),
                    );
                    assert!(screen_rect(button).bottom <= screen_rect(panel).bottom);
                    assert!(client(field(&f, LIMIT)).right > bounds.right - bounds.left);
                }
                for page in &pages {
                    page.show(false);
                }
                let read = || read_preferences(&f, &app, &languages, &screens, false);
                let initial = read().unwrap();
                assert_eq!(initial.language, code);
                if code == "en" {
                    // Toggle one native control at a time. Comparing the complete
                    // result also detects accidental changes to unrelated options.
                    macro_rules! flip {
                        ($($id:ident => $field:ident),+ $(,)?) => {$({
                            let h = field(&f, $id);
                            assert!(!h.is_null(), stringify!($id));
                            let was = checked(h);
                            message(h, BM_SETCHECK, usize::from(!was), 0);
                            let mut expected = initial.clone();
                            expected.$field = !expected.$field;
                            assert_eq!(read().unwrap(), expected, "{}", stringify!($field));
                            message(h, BM_SETCHECK, usize::from(was), 0);
                        })+};
                    }
                    flip! {
                        PASTE => paste_by_default, PLAIN => plain_by_default, BOTTOM => pins_at_bottom,
                        NOTIFY_CAPTURE => notify_on_capture, NOTIFY_COPY => notify_on_selection,
                        SOUND => play_feedback_sound, CAP_TEXT => skip_text, CAP_IMAGE => skip_images,
                        CAP_FILE => skip_files, ALLOW => allowlist, CLEAR_QUIT => clear_on_quit,
                        PRESENTATION => presentation_mode, PAUSED => paused, CONFIRM_CLEAR => skip_clear_prompt,
                        CLEAR_SYSTEM => clear_clipboard, AUTO_PREVIEW => auto_preview, SYMBOLS => hide_symbols,
                        TITLE => hide_title, TYPES => hide_type_icons, APP_ICONS => show_app_icons,
                        SWATCHES => hide_swatches, FOOTER => hide_footer, TRAY_VISIBLE => hide_tray,
                        TOOLTIP => recent_in_tray, AUTOMATIC => auto_update,
                    }
                    for (id, values, read_value) in [
                        (SORT, SORTS.as_slice(), (|p: &Preferences| &p.sort) as fn(&Preferences) -> &String),
                        (MODE, &SEARCHES, |p| &p.search),
                        (THEME, &THEMES, |p| &p.theme),
                        (TRAY_ICON, &TRAYS, |p| &p.tray_icon),
                        (SEARCH_FIELD, &SEARCH_FIELDS, |p| &p.search_field),
                        (HIGHLIGHT, &HIGHLIGHTS, |p| &p.highlight),
                    ] {
                        let h = field(&f,id);
                        let original = choice(h);
                        for (i,&value) in values.iter().enumerate() {
                            message(h, CB_SETCURSEL, i, 0);
                            assert_eq!(read_value(&read().unwrap()), value);
                        }
                        message(h, CB_SETCURSEL, original, 0);
                    }
                    for (id, bad, good) in [
                        (IMAGE_HEIGHT, "201", "200"), (DELAY, "199", "200"),
                        (PREVIEW_WIDTH, "199", "200"), (FORMATS, "65536", "13"),
                        (REPO, "invalid", "example/maccy"),
                    ] {
                        set(field(&f, id), bad);
                        assert_eq!(read().unwrap_err().0, id);
                        set(field(&f, id), good);
                        read().unwrap();
                    }
                    set(field(&f, FORMATS), DEFAULT_IGNORED_FORMATS);
                }
                assert_eq!(initial.ignored_formats, DEFAULT_IGNORED_FORMATS);
                assert_eq!(initial.limit, 200);
                assert_eq!(
                    Chord::opening(&initial),
                    Chord::opening(&Preferences::default())
                );
                set(field(&f, LIMIT), "17");
                set(field(&f, AMOUNT), "0");
                message(field(&f, EXPIRE), BM_SETCHECK, 1, 0);
                assert_eq!(read().unwrap_err().0, AMOUNT);
                set(field(&f, AMOUNT), "12");
                message(field(&f, UNIT), CB_SETCURSEL, 2, 0);
                message(field(&f, MODE), CB_SETCURSEL, 3, 0);
                set(field(&f, PATTERNS), "[");
                assert_eq!(read().unwrap_err().0, PATTERNS);
                set(field(&f, PATTERNS), "^secret");
                let edited = read().unwrap();
                assert_eq!(edited.limit, 17);
                assert_eq!(edited.retention_amount, 12);
                assert_eq!(edited.retention_unit, "Weeks");
                assert_eq!(edited.search, "Mixed");
            }
            drop(app);
            std::fs::remove_file(root.join("session.lock")).unwrap();
            std::fs::remove_dir(&root).unwrap();
        })
        .join()
        .unwrap();
    }
}
