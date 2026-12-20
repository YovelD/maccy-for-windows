//! Reproduces Checks/LargeHistoryChecks.cs on a private, never activated
//! desktop. No clipboard read/write, tray icon, global shortcut or network.
use super::*;
use std::time::Instant;
use windows_sys::Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId};
mod features;
mod motion;

pub(super) struct Desktop(HDESK, HDESK);
impl Desktop {
    pub(super) fn create() -> Self {
        unsafe {
            let old = GetThreadDesktop(GetCurrentThreadId());
            let name = wide(&format!("MaccyChecks-{}", Uuid::new_v4()));
            let handle = CreateDesktopW(name.as_ptr(), null(), null(), 0, 0x1ff, null());
            assert!(
                !handle.is_null(),
                "CreateDesktop {}",
                io::Error::last_os_error()
            );
            assert_ne!(
                SetThreadDesktop(handle),
                0,
                "SetThreadDesktop {}",
                io::Error::last_os_error()
            );
            Self(handle, old)
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            SetThreadDesktop(self.1);
            CloseDesktop(self.0);
        }
    }
}
fn pump(app: &mut App) {
    unsafe {
        let mut m = MSG::default();
        let mut count = 0;
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            count += 1;
            assert!(count < 10000, "message loop did not become idle");
            if !app.dispatch(&m, false).unwrap() {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        GdiFlush();
    }
}
fn wait_for_preview(app: &mut App) {
    let start = Instant::now();
    loop {
        pump(app);
        if app.preview.as_ref().is_some_and(Preview::ready) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "F2 preview timeout"
        );
        thread::sleep(Duration::from_millis(2));
    }
}
fn screenshot(app: &App, name: &str) -> image::RgbaImage {
    FRAME.with_borrow(|frame| unsafe {
        let b = frame.buffer.as_ref().unwrap();
        // Native EDITs own their own pixels outside the backing bitmap.
        for child in [app.query, app.body] {
            if visible(child) {
                let r = client(child);
                let mut origin = POINT::default();
                MapWindowPoints(child, app.h, &mut origin, 1);
                // Render into a separate destination, just as on screen.
                // The empty search control samples the parent bitmap.
                let edit = Buffer::create(child, r.right, r.bottom).unwrap();
                SendMessageW(
                    child,
                    WM_PRINTCLIENT,
                    edit.dc as usize,
                    (PRF_CLIENT | PRF_ERASEBKGND) as isize,
                );
                BitBlt(
                    b.dc, origin.x, origin.y, r.right, r.bottom, edit.dc, 0, 0, SRCCOPY,
                );
            }
        }
        capture_buffer(b, name)
    })
}

pub(super) fn capture_buffer(b: &Buffer, name: &str) -> image::RgbaImage {
    unsafe {
        let mut bytes = vec![0u8; (b.w * b.h * 4) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: b.w,
                biHeight: -b.h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let original = SelectObject(b.dc, b.old);
        let n = GetDIBits(
            b.dc,
            original,
            0,
            b.h as u32,
            bytes.as_mut_ptr() as _,
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(b.dc, original);
        assert_eq!(n, b.h);
        for px in bytes.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = 255
        }
        let image = image::RgbaImage::from_raw(b.w as u32, b.h as u32, bytes).unwrap();
        image.save(format!("target/{name}.png")).unwrap();
        image
    }
}

/// Check the highest-contrast channel, which works for both grayscale and
/// subpixel text. Tiny rounding differences at either endpoint do not count.
pub(super) fn intermediate_pixels(
    image: &image::RgbaImage,
    rect: RECT,
    background: u32,
    foreground: u32,
) -> (usize, usize) {
    let bg = background.to_le_bytes();
    let fg = foreground.to_le_bytes();
    let channel = (0..3).max_by_key(|&i| bg[i].abs_diff(fg[i])).unwrap();
    let lo = bg[channel].min(fg[channel]);
    let hi = bg[channel].max(fg[channel]);
    let margin = ((hi - lo) / 16).max(1);
    let mut shades = HashSet::new();
    let mut pixels = 0;
    for y in rect.top..rect.bottom {
        for x in rect.left..rect.right {
            let value = image.get_pixel(x as u32, y as u32)[channel];
            if value > lo.saturating_add(margin) && value < hi.saturating_sub(margin) {
                shades.insert(value);
                pixels += 1;
            }
        }
    }
    (pixels, shades.len())
}

#[test]
#[ignore = "renders the native picker at four scales on a private Windows desktop"]
fn picker_antialiasing() {
    thread::spawn(|| {
        let _desktop = Desktop::create();
        let root = std::env::temp_dir().join(format!("MaccyRender-{}", Uuid::new_v4()));
        let mut history = History::open(&root).unwrap();
        history.options = Preferences {
            hotkey: 0,
            paused: true,
            hide_tray: true,
            auto_preview: false,
            auto_update: false,
            show_app_icons: false,
            language: "en".into(),
            theme: "Light".into(),
            paste_by_default: true,
            hide_footer: false,
            ..Default::default()
        };
        for s in [
            "https://example.org/notes",
            "#245BD6",
            "Café & tea",
            "First line\r\nSecond line",
            "Maccy for Windows",
            "Meeting at 2:30 PM",
            "Clipboard history",
        ] {
            history.add(&Clip::from_text(s), "Fixture", "").unwrap();
        }
        let mut app = App::new(window().unwrap(), history, None, false).unwrap();
        app.rows
            .refresh(&app.history.items, &app.history.options, None);
        assert_eq!(app.rows.indices.len(), 7);
        assert_eq!(t("Paste  ↵"), "Paste  ↵");
        let mut failures = Vec::new();
        let (width, height) = (450, 400);
        for dpi in [96, 120, 144, 192] {
            let d = |n| px(n, dpi);
            // Exercise the real App::draw with a physical backing buffer.
            // No display configuration changes, scaling of a screenshot,
            // clipboard listener, foreground selection or hotkey registration.
            unsafe {
                assert_ne!(
                    SetWindowPos(
                        app.h,
                        null_mut(),
                        0,
                        0,
                        d(width),
                        d(height),
                        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW
                    ),
                    0
                );
                let font = make_font(d(13), 400, false, "");
                for child in [app.query, app.body] {
                    SendMessageW(child, WM_SETFONT, font as usize, 0);
                }
                DeleteObject(app.font);
                app.font = font;
            }
            app.layout = Layout::new(width, height, dpi, "", &app.history.options, false);
            app.rows.ensure(app.layout.height());
            position(app.query, dpi, 48, app.layout.search_y + 8, width - 98, 21);
            for theme in ["Light", "Dark"] {
                let name = format!("picker-{dpi}-{}", theme.to_ascii_lowercase());
                let colors = Palette::load(theme);
                app.colors = colors;
                app.draw();
                let image = screenshot(&app, &name);
                assert_eq!(image.dimensions(), (d(width) as u32, d(height) as u32));

                // English Paste fits the footer's 86 × 28 DIP minimum.
                // Sample each curve separately, away from the caption.
                let button_rect = |x, y, w, h| RECT {
                    left: d(width - 100 + x),
                    top: d(height - 36 + y),
                    right: d(width - 100 + x + w),
                    bottom: d(height - 36 + y + h),
                };
                let corners = [(0, 0), (79, 0), (0, 21), (79, 21)].map(|(x, y)| {
                    intermediate_pixels(
                        &image,
                        button_rect(x, y, 7, 7),
                        colors.surface,
                        colors.accent,
                    )
                });
                // Exclude the return glyph, the outer edge and all corners.
                let caption = intermediate_pixels(
                    &image,
                    button_rect(12, 4, 36, 20),
                    colors.accent,
                    colors.on,
                );
                let logo=intermediate_pixels(&image,RECT{left:d(21),top:d(15),right:d(36),bottom:d(30)},
                    colors.accent, colors.on);
                let hint=intermediate_pixels(&image,RECT{left:d(50),top:d(51),right:d(260),bottom:d(72)},
                    colors.field, colors.muted);
                let report = format!(
                    "{name}: (intermediate pixels, shades) corners={corners:?} Paste={caption:?} icon={logo:?} hint={hint:?}"
                );
                println!("{report}");
                if corners.iter().any(|&(n, shades)| n < 2 || shades < 2)
                    || caption.0 < 32 || caption.1 < 16
                    || logo.0 < 6 || logo.1 < 2 || hint.0 < 24
                {
                    failures.push(report);
                }
            }
        }
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
        // Generate all eight files before reporting any rendering regression.
        assert!(
            failures.is_empty(),
            "insufficient antialiasing:\n{}",
            failures.join("\n")
        );
    })
    .join()
    .unwrap();
}
fn timing(f: impl FnOnce()) -> f64 {
    let now = Instant::now();
    f();
    now.elapsed().as_secs_f64() * 1000.
}
fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.
}
fn scroll(app: &mut App, stage: &str, count: usize) {
    let mut times = vec![];
    let step = app.rows.total() * 3 / 1000;
    for i in 1..=count {
        times.push(timing(|| {
            app.rows.scroll = step * i as i32;
            app.draw();
            pump(app);
        }));
    }
    let m = median(&mut times);
    println!(
        "{stage} ({count}) median {m:.3} ms p95 {:.3} ms max {:.3} ms",
        times[count * 95 / 100 - 1],
        times[count - 1]
    );
}
fn measure(app: &mut App, name: &str) {
    println!("{name}");
    app.open().unwrap();
    pump(app);
    assert!(visible(app.h));
    assert_eq!(app.rows.indices.len(), 1000);
    assert_eq!(app.selected_id(), Some(app.history.items[0].id));
    app.dismiss(false);
    pump(app);
    let mut changed = vec![];
    let mut warm = vec![];
    for _ in 0..5 {
        app.history.used(app.history.items[1].id).unwrap();
        changed.push(timing(|| {
            app.open().unwrap();
            pump(app);
        }));
        assert_eq!(app.selected_id(), Some(app.history.items[0].id));
        app.dismiss(false);
        pump(app);
    }
    for i in 0..11 {
        warm.push(timing(|| {
            app.open().unwrap();
            pump(app);
        }));
        if i < 10 {
            app.dismiss(false);
            pump(app);
        }
    }
    println!(
        "Changed median {:.3} ms, reopen median {:.3} ms",
        median(&mut changed),
        median(&mut warm)
    );
    scroll(app, "after opening", 100);
    app.key(Chord(VK_NEXT, 0)).unwrap();
    assert_eq!(app.rows.selected, 999);
    app.dismiss(false);
    pump(app);
    app.open().unwrap();
    pump(app);
    assert_eq!(app.rows.scroll, 0);
    set(app.query, "Entry");
    pump(app);
    scroll(app, "while filtering", 200);
    set(app.query, "");
    pump(app);
    scroll(app, "after clearing", 200);
    set(app.query, "Entry 0999");
    pump(app);
    assert_eq!(app.rows.indices.len(), 1);
    app.dismiss(false);
    pump(app);
}
fn scenario() -> Result<()> {
    let _desktop = Desktop::create();
    let root = std::env::temp_dir().join(format!("MaccyChecks-{}", Uuid::new_v4()));
    let mut history = History::open(&root)?;
    history.configure(Preferences {
        limit: 1000,
        hotkey: 0,
        paused: true,
        hide_tray: true,
        auto_preview: false,
        language: "fr".into(),
        ..Default::default()
    })?;
    let mut app = App::new(window()?, history, None, false)?;
    let samples = [
        "https://example.org/notes",
        "Rendez-vous à 14 h 30",
        "#245BD6",
        "Café, thé et chocolat",
        "Projet Maccy · Windows",
        "Ligne 1\r\nLigne 2",
        "Données de démonstration",
    ];
    for s in samples {
        app.history.add(&Clip::from_text(s), "Fixture", "")?;
    }
    app.open()?;
    pump(&mut app);
    assert_eq!(app.selected().unwrap().title, samples[6]);
    assert!(visible(app.h));
    app.key(Chord(VK_P, MOD_ALT))?;
    pump(&mut app);
    assert!(app.selected().unwrap().pin.is_some());
    app.history.items[0].pin = Some("h".to_string());
    app.colors = Palette::load("Light");
    app.draw();
    screenshot(&app, "picker-light");
    app.colors = Palette::load("Dark");
    app.draw();
    screenshot(&app, "picker-dark");
    app.key(Chord(VK_F2, 0))?;
    wait_for_preview(&mut app);
    assert!(app.preview.is_some());
    assert!(
        app.preview
            .as_ref()
            .unwrap()
            .pane
            .buttons
            .iter()
            .any(|b| b.hit == Hit::Command(4))
    );
    screenshot(&app, "picker-preview-dark");
    app.colors = Palette::load("Light");
    app.draw();
    pump(&mut app);
    screenshot(&app, "picker-preview");
    app.key(Chord(VK_F2, 0))?;
    app.key(Chord(VK_SPACE, MOD_CONTROL))?;
    set(app.query, "rendez");
    pump(&mut app);
    assert_eq!(app.rows.indices.len(), 1);
    assert_eq!(app.rows.marks.len(), 1);
    assert!(
        app.command("get selected")?["title"]
            .as_str()
            .unwrap()
            .starts_with("Rendez")
    );
    app.key(Chord(VK_U, MOD_CONTROL))?;
    app.history.options.presentation_mode = true;
    app.colors = Palette::load("Plum");
    app.refresh(None)?;
    pump(&mut app);
    screenshot(&app, "picker-private");
    app.dismiss(false);
    pump(&mut app);
    app.history.options.presentation_mode = false;
    app.history.clear(true)?;
    app.history.items = (0..1000)
        .map(|i| Entry {
            id: Uuid::new_v4(),
            kind: "Text".into(),
            title: format!("Entry {i:04} {}", "x".repeat(400)),
            last: 1000 - i,
            source: "Fixture".into(),
            ..Default::default()
        })
        .collect();
    app.colors = Palette::load("Light");
    measure(&mut app, "Text");
    app.history.options.show_app_icons = true;
    measure(&mut app, "Missing source icons");
    app.history.options.show_app_icons = false;
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(1600, 800).write_to(&mut png, image::ImageFormat::Png)?;
    let mut clip = Clip::default();
    clip.parts.insert(Format::Png, png.into_inner());
    let thumb = actions::thumbnail(&clip);
    assert!(!thumb.is_empty());
    for i in (0..1000).step_by(4) {
        let e = &mut app.history.items[i];
        e.kind = "Image".into();
        e.title = "Image".into();
        e.thumbnail = thumb.clone();
    }
    measure(&mut app, "25% wide images");
    drop(app);
    std::fs::remove_dir_all(&root)?;
    Ok(())
}
#[test]
#[ignore = "creates a private Win32 desktop and benchmarks real picker windows"]
fn synthetic_picker() {
    thread::spawn(|| scenario().unwrap()).join().unwrap()
}

#[test]
#[ignore = "exercises first-frame lifecycle on a private Win32 desktop"]
fn reopen_invalidation_and_preview() {
    thread::spawn(|| {
        let _desktop = Desktop::create();
        let root = std::env::temp_dir().join(format!("MaccyChecks-{}", Uuid::new_v4()));
        let mut history = History::open(&root).unwrap();
        history
            .configure(Preferences {
                hotkey: 0,
                paused: true,
                hide_tray: true,
                auto_preview: false,
                image_height: Some(200),
                ..Default::default()
            })
            .unwrap();
        let first = history
            .add(&Clip::from_text("initial"), "Fixture", "")
            .unwrap();
        let mut app = App::new(window().unwrap(), history, None, false).unwrap();
        let has_frame = || FRAME.with_borrow(|f| f.buffer.is_some());
        app.open().unwrap();
        pump(&mut app);
        assert!(app.opening.is_some());
        app.dismiss(false);
        pump(&mut app);
        assert!(has_frame());
        app.open().unwrap();
        pump(&mut app);
        assert_eq!(app.selected_id(), Some(first));
        app.dismiss(false);
        post(app.h, WM_TIMER, RELEASE_FRAME, 0);
        pump(&mut app);
        assert!(app.opening.is_none() && !has_frame());
        app.open().unwrap();
        app.dismiss(false);
        let next = app
            .history
            .add(&Clip::from_text("second"), "Fixture", "")
            .unwrap();
        app.open().unwrap();
        pump(&mut app);
        assert_eq!(app.selected_id(), Some(next));
        assert_eq!(app.rows.indices.len(), 2);
        app.key(Chord(VK_F2, 0)).unwrap();
        wait_for_preview(&mut app);
        assert_eq!(text(app.body), "second");
        let list = app.layout.list;
        assert!(app.layout.w > list);
        app.key(Chord(VK_F2, 0)).unwrap();
        pump(&mut app);
        assert_eq!(app.layout.w, list);
        assert!(app.opening.is_none());
        app.show_preview().unwrap();
        app.dismiss(false);
        app.open().unwrap();
        pump(&mut app);
        assert_eq!(app.layout.w, list);
        let dpi = app.layout.dpi;
        unsafe {
            SetWindowPos(
                app.h,
                null_mut(),
                0,
                0,
                px(483, dpi),
                px(321, dpi),
                SWP_NOZORDER | SWP_NOMOVE | SWP_NOACTIVATE,
            );
        }
        app.save_size(3).unwrap();
        assert_eq!(app.history.options.picker_width, Some(app.layout.list));
        assert_eq!(app.history.options.picker_height, Some(app.layout.h));
        app.dismiss(false);
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(150, 300)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let mut clip = Clip::default();
        clip.parts.insert(Format::Png, png.into_inner());
        let image = app.history.add(&clip, "Fixture", "").unwrap();
        app.open().unwrap();
        assert_eq!(app.cache.thumbnails[&image].h, 72);
        app.dismiss(false);
        app.open().unwrap();
        let until = Instant::now() + Duration::from_secs(8);
        while !app.cache.complete.contains(&image) && Instant::now() < until {
            pump(&mut app);
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(app.cache.thumbnails[&image].h, 300);
        app.show_preview().unwrap();
        wait_for_preview(&mut app);
        assert!(app.preview.as_ref().unwrap().info.contains("150 × 300"));
        app.dismiss(false);
        app.history.options.presentation_mode = true;
        app.open().unwrap();
        app.dismiss(false);
        assert!(app.opening.is_none() && !has_frame());
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    })
    .join()
    .unwrap();
}

// Drive native child controls on this test thread's private desktop. No
// input injection, cross-process handles, or system clipboard is involved.
unsafe extern "system" fn interact(_: HWND, _: u32, id: usize, _: u32) {
    let h = GetActiveWindow();
    if h.is_null() {
        return;
    }
    let mut name = [0u16; 80];
    GetClassNameW(h, name.as_mut_ptr(), 80);
    if from_wide(&name) != FORM {
        return;
    }
    let body = GetDlgItem(h, 105);
    let copy = GetDlgItem(h, 406);
    if !body.is_null() {
        set(body, "Edited in Win32");
        post(body, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        post(h, EVENT, 2, 0);
    } else if !copy.is_null() {
        if IsWindowEnabled(copy) == 0 {
            return;
        }
        SendMessageW(copy, BM_CLICK, 0, 0);
    } else {
        let field = GetDlgItem(h, 100);
        if !field.is_null() {
            set(field, "Eloïse");
        }
        post(h, EVENT, 1, 0);
    }
    KillTimer(null_mut(), id);
}
unsafe extern "system" fn save_editor(_: HWND, _: u32, id: usize, _: u32) {
    let h = GetActiveWindow();
    let body = GetDlgItem(h, 105);
    if !body.is_null() {
        set(body, "Edited in Win32");
        SendMessageW(GetDlgItem(h, 1), BM_CLICK, 0, 0);
        KillTimer(null_mut(), id);
    }
}
unsafe extern "system" fn timeout(_: HWND, _: u32, id: usize, _: u32) {
    KillTimer(null_mut(), id);
    PostQuitMessage(1);
}
#[test]
#[ignore = "runs native modal dialogs on a hidden desktop"]
fn native_dialogs() {
    thread::spawn(|| unsafe {
        let _desktop = Desktop::create();
        let root = std::env::temp_dir().join(format!("MaccyChecks-{}", Uuid::new_v4()));
        let mut history = History::open(&root).unwrap();
        history.options.paused = true;
        history.options.auto_preview = false;
        let id = history
            .add(&Clip::from_text("initial"), "test", "")
            .unwrap();
        history.toggle_pin(id).unwrap();
        let mut app = App::new(window().unwrap(), history, None, false).unwrap();
        for name in ["Maccy", "Clipboard", "Scissors", "Paperclip"] {
            assert!(!shell::tray_icon(name).0.is_null(), "missing icon {name}");
        }
        SendMessageW(app.h, TRAY_CALLBACK, 1, WM_LBUTTONUP as isize);
        pump(&mut app);
        assert!(visible(app.h));
        let watchdog = SetTimer(null_mut(), 0, 12000, Some(timeout));
        SetTimer(null_mut(), 0, 50, Some(interact));
        app.edit(id).unwrap();
        pump(&mut app);
        assert_eq!(app.history.items[0].title, "initial");
        SetTimer(null_mut(), 0, 50, Some(save_editor));
        app.edit(id).unwrap();
        pump(&mut app);
        assert_eq!(app.history.items[0].title, "Edited in Win32");
        SetTimer(null_mut(), 0, 50, Some(interact));
        let fields = app.prompt(&["name".into()]).unwrap().unwrap();
        assert_eq!(fields["name"], "Eloïse");
        SetTimer(null_mut(), 0, 50, Some(interact));
        let (out, paste) = app
            .smart_dialog(&Clip::from_text("EXAMPLE"), "")
            .unwrap()
            .unwrap();
        assert!(!paste);
        assert_eq!(out.plain_text().unwrap(), "example");
        KillTimer(null_mut(), watchdog);
        drop(app);
        std::fs::remove_dir_all(&root).unwrap();
    })
    .join()
    .unwrap();
}
