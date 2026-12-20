//! End-user actions on disposable Win32 windows. There is no clipboard
//! listener, system shortcut, tray icon, network access or input injection.
use super::*;
use windows_sys::Win32::System::SystemServices::MK_CONTROL;

fn exercise(test: fn(&mut App, [Uuid; 4]) -> Result<()>) {
    thread::spawn(move || {
        let _desktop = Desktop::create();
        let root = std::env::temp_dir().join(format!("MaccyPicker-{}", Uuid::new_v4()));
        let mut history = History::open(&root).unwrap();
        history
            .configure(Preferences {
                hotkey: 0,
                hide_tray: true,
                auto_preview: false,
                skip_clear_prompt: true,
                language: "fr".into(),
                theme: "Light".into(),
                ..Default::default()
            })
            .unwrap();
        let ids = ["Amandine", "Basile", "Charlotte", "David"]
            .map(|text| history.add(&Clip::from_text(text), "Fixture", "").unwrap());
        let mut app = App::new(window().unwrap(), history, None, false).unwrap();
        app.open().unwrap();
        pump(&mut app);
        let result = test(&mut app, ids);
        drop(app);
        std::fs::remove_dir_all(&root).unwrap();
        result.unwrap();
    })
    .join()
    .unwrap();
}

fn pointer(app: &mut App, x: i32, y: i32, flags: u32, msg: u32) -> Result<()> {
    let d = |v| px(v, app.layout.dpi);
    app.mouse(msg, flags as usize, (d(y) << 16 | d(x)) as isize)
}

fn click(app: &mut App, x: i32, y: i32, flags: u32) -> Result<()> {
    pointer(app, x, y, flags | 1, WM_LBUTTONDOWN)?;
    pointer(app, x, y, flags, WM_LBUTTONUP)
}

#[test]
#[ignore = "uses a private Windows desktop"]
fn stack_mark_search_unmark_and_localized_button() {
    exercise(|app, [a, b, c, d]| {
        let first = app.layout.top + 17;
        assert_eq!(app.selected_id(), Some(d));
        let copy = app.layout.action;
        click(app, 65, first + 36, MK_CONTROL)?;
        assert_eq!(app.rows.marks, [c]);
        assert!(app.stack.is_none());
        set(app.query, "Basile");
        pump(app);
        assert!(app.key(Chord(VK_SPACE, MOD_CONTROL))?);
        assert_eq!(app.rows.marks, [c, b]);
        set(app.query, "xyz");
        pump(app);
        assert!(app.rows.indices.is_empty());
        assert_eq!(app.rows.marks, [c, b]);
        app.key(Chord(VK_U, MOD_CONTROL))?;
        pump(app);
        click(app, 65, first + 36, MK_CONTROL)?;
        click(app, 65, first + 108, MK_CONTROL)?;
        assert_eq!(app.rows.marks, [b, a]);
        assert_eq!(
            app.rows
                .label(3, app.selected().unwrap(), &app.history.options),
            "Pile 2"
        );
        assert!(app.layout.action.left < copy.left);
        screenshot(app, "picker-stack");
        for language in ["fr", "en", "de", "pt-BR", "ar", "zh-Hant"] {
            localization::set_language(Some(language));
            app.draw();
            let button = app.layout.action;
            let y = (button.top + button.bottom) / 2;
            for x in [button.left, button.right - 1] {
                assert_eq!(app.hit(x, y), Hit::Use);
                assert!(FRAME.with_borrow(|f| contains(f.content.2, x, y)));
            }
            assert_eq!(app.hit(button.left - 1, y), Hit::None);
            assert_eq!(app.hit(button.right, y), Hit::None);
            assert_eq!(app.hit(button.left + 10, button.top - 1), Hit::None);
        }
        localization::set_language(Some("fr"));
        app.history.options.hide_footer = true;
        app.refresh(None)?;
        assert_eq!(app.hit(copy.left + 10, copy.top + 10), Hit::None);
        assert!(app.key(Chord(VK_ESCAPE, 0))?);
        assert!(app.stack.is_none() && app.rows.marks.is_empty());
        app.open()?;
        assert!(app.rows.marks.is_empty());
        Ok(())
    });
}

#[test]
#[ignore = "uses a private Windows desktop"]
fn navigation_pin_reorder_drag_context_and_delete() {
    exercise(|app, [a, b, c, d]| {
        for (v, m, id) in [
            (VK_N, 2, c),
            (VK_P, 2, d),
            (VK_NEXT, 0, a),
            (VK_PRIOR, 0, d),
            (VK_DOWN, 0, c),
            (VK_UP, 0, d),
        ] {
            assert!(app.key(Chord(v, m))?);
            assert_eq!(app.selected_id(), Some(id));
        }
        for id in [b, c] {
            app.select(
                app.rows
                    .indices
                    .iter()
                    .position(|&i| app.history.items[i].id == id)
                    .unwrap(),
                false,
            )?;
            app.key(Chord(VK_P, MOD_ALT))?;
            assert!(app.selected().unwrap().pin.is_some());
        }
        let pins = |app: &App| {
            app.history
                .items
                .iter()
                .filter(|e| e.pin.is_some())
                .map(|e| e.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(pins(app), [b, c]);
        app.key(Chord(VK_UP, MOD_ALT))?;
        assert_eq!(pins(app), [c, b]);
        app.key(Chord(VK_DOWN, MOD_ALT))?;
        assert_eq!(pins(app), [b, c]);
        let y = app.layout.top + 14;
        pointer(app, 55, y, 1, WM_LBUTTONDOWN)?;
        pointer(app, 55, y + 36, 1, WM_MOUSEMOVE)?;
        pointer(app, 55, y + 36, 0, WM_LBUTTONUP)?;
        assert_eq!(pins(app), [c, b]);
        app.history.edit_item(
            b,
            "Salut",
            Some("k"),
            Some("Bonjour {nom}"),
            Some("WINWORD.exe"),
            Some(true),
        )?;
        app.rows.app = "winword".into();
        app.refresh(None)?;
        assert_eq!(app.history.items[app.rows.indices[0]].id, b);
        assert_eq!(app.selected_id(), Some(d));
        app.key(Chord(VK_PRIOR, 0))?;
        assert_eq!(app.command("get selected")?["text"], "Bonjour {nom}");
        assert!(
            app.command(&format!("select {b}"))
                .unwrap_err()
                .to_string()
                .contains(t("Open Maccy to fill in this template."))
        );
        assert_eq!(
            app.rows
                .label(0, app.selected().unwrap(), &app.history.options),
            "Alt+K"
        );
        app.key(Chord(VK_DOWN, MOD_ALT))?;
        assert_eq!(
            pins(app),
            [c, b],
            "cannot drag a contextual pin across groups"
        );
        app.key(Chord(VK_P, MOD_ALT))?;
        let e = app.selected().unwrap();
        assert_eq!(e.id, b);
        assert!(e.pin.is_none() && !e.is_template && e.pin_apps.is_empty());
        app.key(Chord(VK_DELETE, MOD_ALT))?;
        assert!(!app.history.items.iter().any(|e| e.id == b));
        app.key(Chord(VK_DELETE, MOD_CONTROL | MOD_SHIFT))?;
        assert_eq!(app.history.items.len(), 1);
        assert_eq!(app.selected_id(), Some(c));
        app.key(Chord(VK_BACK, MOD_CONTROL | MOD_SHIFT))?;
        assert!(app.history.items.is_empty());
        Ok(())
    });
}

#[test]
#[ignore = "uses a private Windows desktop"]
fn appearance_keep_open_hidden_search_and_privacy() {
    exercise(|app, [a, ..]| {
        let pin = app.layout.list - 87;
        click(app, pin, 18, 0)?;
        assert!(app.keep);
        set(app.query, "Amandine");
        pump(app);
        for theme in shell::THEMES {
            let mut options = app.history.options.clone();
            options.theme = theme.into();
            options.search_field = "Hidden".into();
            app.apply(options)?;
            assert!(!app.layout.search);
            assert!(app.colors == Palette::load(theme));
            assert_eq!(app.rows.query, "Amandine");
            assert_eq!(app.selected_id(), Some(a));
        }
        app.history.options.search_field = "DuringSearch".into();
        app.refresh(None)?;
        assert!(app.layout.search);
        app.key(Chord(VK_U, MOD_CONTROL))?;
        assert!(!app.layout.search);
        assert!(app.rows.query.is_empty());
        app.history.options.auto_preview = true;
        app.history.options.delay = Some(200);
        app.schedule()?;
        let start = Instant::now();
        while app.preview.is_none() && start.elapsed() < Duration::from_secs(3) {
            pump(app);
            thread::sleep(Duration::from_millis(10));
        }
        assert!(app.preview.is_some());
        app.action(11)?;
        assert!(app.history.options.presentation_mode && app.preview.is_none());
        assert!(app.layout.search_y > 51);
        assert!(!visible(app.body) && text(app.body).is_empty());
        app.key(Chord(VK_F2, 0))?;
        assert!(app.preview.is_some());
        app.key(Chord(VK_DOWN, 0))?;
        assert!(app.preview.is_none());
        app.action(11)?;
        click(app, pin, 18, 0)?;
        assert!(!app.keep);
        app.dismiss(false);
        for position in 0..=4 {
            app.history.options.position = position;
            app.open()?;
            pump(app);
            assert!(visible(app.h));
            let bounds = screen_rect(app.h);
            let work = area(app.h);
            assert!(
                bounds.left >= work.left
                    && bounds.right <= work.right
                    && bounds.top >= work.top
                    && bounds.bottom <= work.bottom
            );
            app.dismiss(false);
        }
        Ok(())
    });
}

#[test]
#[ignore = "uses a private Windows desktop"]
fn cli_selection_ids_position_pause_skip_and_clearing() {
    exercise(|app, [a, b, c, d]| {
        app.history.toggle_pin(a)?;
        app.history.options.pins_at_bottom = true;
        app.refresh(None)?;
        assert_eq!(app.command("get 1")?["id"], d.to_string());
        assert_eq!(app.command("get 4")?["id"], a.to_string());
        app.select(2, false)?;
        assert_eq!(app.command("get")?["id"], b.to_string());
        app.dismiss(false);
        assert!(app.command("get selected").is_err());
        assert_eq!(app.command("get")?["id"], d.to_string());
        assert_eq!(app.command(&format!("get {c}"))?["text"], "Charlotte");
        assert!(app.command("get 0").is_err());
        assert!(app.command("clear all").is_err());
        assert_eq!(app.command("capture skip-next")?["skipNext"], true);
        assert_eq!(app.command("capture pause")?["paused"], true);
        assert_eq!(app.command("capture skip-next")?["skipNext"], false);
        assert_eq!(app.command("capture resume")?["paused"], false);
        app.command(&format!("delete {c}"))?;
        app.command("delete 2")?;
        assert!(app.command(&format!("get {b}")).is_err());
        app.command("open")?;
        assert!(visible(app.h));
        app.command("clear")?;
        assert_eq!(app.history.items.len(), 1);
        assert_eq!(app.command("get 1")?["id"], a.to_string());
        app.command("clear --all")?;
        assert!(app.history.items.is_empty());
        Ok(())
    });
}
