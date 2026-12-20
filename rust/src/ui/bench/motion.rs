//! Measure the input path on a private Windows desktop. Include real DPAPI
//! payloads, native controls, rendering and message processing. Time until
//! detailed pixels are available separately from input-to-frame latency.
use super::*;

fn fixture() -> (App, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("MaccyMotion-{}", Uuid::new_v4()));
    let mut history = History::open(&root).unwrap();
    history
        .configure(Preferences {
            hotkey: 0,
            paused: true,
            hide_tray: true,
            auto_preview: false,
            language: "en".into(),
            picker_height: Some(550),
            picker_width: Some(450),
            preview_width: Some(400),
            ..Default::default()
        })
        .unwrap();
    for i in 0..24 {
        history
            .add(&Clip::from_text(&format!("Note {i}")), "Fixture", "")
            .unwrap();
    }
    for i in 0..4 {
        history
            .add(&Clip::from_text(&format!("Caption {i}")), "Fixture", "")
            .unwrap();
        let pixels = image::RgbImage::from_fn(2560, 1440, |x, y| {
            let stripe = if y % 41 < 3 { 200 } else { 41 };
            image::Rgb([(x / 8) as u8, (y / 6) as u8, stripe + i])
        });
        let mut output = std::io::Cursor::new(Vec::new());
        pixels
            .write_to(&mut output, image::ImageFormat::Png)
            .unwrap();
        let mut clip = Clip::default();
        clip.parts.insert(Format::Png, output.into_inner());
        history.add(&clip, "Fixture", "").unwrap();
    }
    let mut app = App::new(window().unwrap(), history, None, false).unwrap();
    app.open().unwrap();
    pump(&mut app);
    assert_eq!(app.rows.indices.len(), 32);
    assert!(!app.selected().unwrap().thumbnail.is_empty());
    (app, root)
}

fn wait_detail(app: &mut App) {
    let start = Instant::now();
    loop {
        pump(app);
        if app
            .preview
            .as_ref()
            .is_some_and(|p| p.info.contains("2560 × 1440") && p.image.is_some())
        {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "No detailed image"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn report(name: &str, samples: &mut [f64]) {
    let m = median(samples);
    let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
    let worst = samples[samples.len() - 1];
    println!(
        "{name} (n={}) median {m:.3} ms p95 {p95:.3} ms max {worst:.3} ms",
        samples.len()
    );
}

#[test]
#[ignore = "benchmarks the native F2 preview on a private Windows desktop"]
fn f2_scrolling() {
    thread::spawn(|| {
        let _desktop = Desktop::create();
        let (mut app, root) = fixture();
        let start = Instant::now();
        app.key(Chord(VK_F2, 0)).unwrap();
        pump(&mut app);
        let open = start.elapsed().as_secs_f64() * 1000.;
        wait_detail(&mut app);
        println!(
            "F2 first frame {open:.3} ms, detailed image {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.
        );
        println!(
            "DPI {}, {} x {} DIP, 32 entries including 4 encrypted 2560 x 1440 PNGs",
            app.layout.dpi, app.layout.w, app.layout.h
        );
        let r = screen_rect(app.h);
        let wheel_point =
            (((r.top + 160) as u16 as usize) << 16 | ((r.left + 64) as u16 as usize)) as isize;
        let mut wheel = vec![];
        for i in 0..40 {
            let delta: i16 = if i % 2 == 0 { -120 } else { 120 };
            wheel.push(timing(|| {
                app.mouse(WM_MOUSEWHEEL, (delta as u16 as usize) << 16, wheel_point)
                    .unwrap();
                pump(&mut app);
            }));
            assert_eq!(app.rows.scroll, if i % 2 == 0 { 108 } else { 0 });
        }
        report("Wheel with fixed image", &mut wheel);
        let mut images = vec![];
        let mut texts = vec![];
        for n in 1..=40 {
            let index = n % 8;
            let y = app.layout.top + app.rows.offsets[index] + 12;
            assert!(y < app.layout.end);
            let d = |v| px(v, app.layout.dpi);
            let pos = (d(y) << 16 | d(72)) as isize;
            let elapsed = timing(|| {
                app.mouse(WM_MOUSEMOVE, 0, pos).unwrap();
                pump(&mut app);
            });
            assert_eq!(app.rows.selected, index);
            if app.selected().unwrap().thumbnail.is_empty() {
                texts.push(elapsed)
            } else {
                images.push(elapsed)
            }
        }
        assert_eq!((texts.len(), images.len()), (20, 20));
        report("Hover into text", &mut texts);
        report("Hover into image", &mut images);
        let settled = timing(|| wait_detail(&mut app));
        println!("Additional time to final detailed image {settled:.3} ms");
        // The last sweep ends on the original, cached image. Visit a
        // different image after closing the pane to measure a cold hover.
        app.key(Chord(VK_F2, 0)).unwrap();
        app.select(1, false).unwrap();
        app.key(Chord(VK_F2, 0)).unwrap();
        wait_for_preview(&mut app);
        let start = Instant::now();
        app.select(2, true).unwrap();
        pump(&mut app);
        let frame = start.elapsed().as_secs_f64() * 1000.;
        assert!(app.preview.as_ref().unwrap().is_image());
        wait_detail(&mut app);
        println!(
            "Uncached image hover first frame {frame:.3} ms, detailed image {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.
        );
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    })
    .join()
    .unwrap();
}

// Hold a real completed worker result outside the message pump to exercise
// races deterministically, without guessing how fast the decoder runs.
fn receive_detail(app: &App) -> preview::Completion {
    match app.receiver.recv_timeout(Duration::from_secs(8)).unwrap() {
        Job::Preview(result) => result,
        _ => panic!("Unexpected worker while previewing fixtures"),
    }
}

#[test]
#[ignore = "exercises F2 cancellation, OCR and cached pixels on a private Windows desktop"]
fn f2_only_shows_current_payload() {
    thread::spawn(|| {
        let _desktop = Desktop::create();
        let root = std::env::temp_dir().join(format!("MaccyPreview-{}", Uuid::new_v4()));
        let mut history = History::open(&root).unwrap();
        history
            .configure(Preferences {
                hotkey: 0,
                hide_tray: true,
                auto_preview: false,
                paused: true,
                language: "en".into(),
                picker_height: Some(465),
                image_height: Some(16),
                ..Default::default()
            })
            .unwrap();
        for n in 0..15 {
            history
                .add(&Clip::from_text(&format!("Note {n}")), "Fixture", "")
                .unwrap();
        }
        let text_id = history.items[0].id;
        for width in [320u32, 500] {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbImage::from_pixel(width, 190, image::Rgb([17, 55, 230]))
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            let mut clip = Clip::default();
            clip.parts.insert(Format::Png, out.into_inner());
            history.add(&clip, "Fixture", "").unwrap();
            let entry = history.items[0].clone();
            history
                .set_recognized_text(&entry, &format!("OCR {width}"))
                .unwrap();
        }
        let mut app = App::new(window().unwrap(), history, None, false).unwrap();
        app.open().unwrap();
        pump(&mut app);
        let f2 = Chord(VK_F2, 0);
        app.key(f2).unwrap();
        let stale = receive_detail(&app);
        app.select(2, false).unwrap();
        app.select(1, false).unwrap();
        assert_eq!(text(app.body), "");
        assert!(app.preview.as_ref().unwrap().is_image());
        app.request_detail().unwrap();
        app.finish_detail(stale).unwrap();
        assert!(app.preview.as_ref().unwrap().image.is_none());
        let ocr = app
            .preview
            .as_ref()
            .unwrap()
            .pane
            .buttons
            .iter()
            .find(|b| b.hit == Hit::OcrTab)
            .unwrap();
        let d = |v| px(v, app.layout.dpi);
        let point = (d(ocr.y + 10) << 16 | d(ocr.x + 8)) as isize;
        app.mouse(WM_LBUTTONDOWN, 1, point).unwrap();
        app.mouse(WM_LBUTTONUP, 0, point).unwrap();
        wait_for_preview(&mut app);
        assert!(app.preview.as_ref().unwrap().show_ocr);
        assert_eq!(text(app.body), "OCR 320");
        assert!(app.preview.as_ref().unwrap().info.contains("320 × 190"));
        app.select(2, false).unwrap();
        let old_text = receive_detail(&app);
        assert_eq!(app.selected_id(), Some(text_id));
        app.history
            .edit_item(text_id, "Note 14", None, Some("Edited\nline"), None, None)
            .unwrap();
        app.changed().unwrap();
        app.finish_detail(old_text).unwrap();
        assert_eq!(text(app.body), "");
        wait_for_preview(&mut app);
        assert_eq!(text(app.body), "Edited\r\nline");

        // A late completion must not populate a reopened pane, even for
        // exactly the same item. Selecting it again in-session uses the cache.
        app.select(0, false).unwrap();
        app.request_detail().unwrap();
        let old_image = receive_detail(&app);
        app.key(f2).unwrap();
        app.key(f2).unwrap();
        app.finish_detail(old_image).unwrap();
        assert!(!app.preview.as_ref().unwrap().ready());
        wait_for_preview(&mut app);
        assert!(app.preview.as_ref().unwrap().info.contains("500 × 190"));
        app.select(1, false).unwrap();
        app.select(0, false).unwrap();
        assert!(app.preview.as_ref().unwrap().ready());
        let frame = |name| FRAME.with_borrow(|f| capture_buffer(f.buffer.as_ref().unwrap(), name));
        let before = frame("f2-before-wheel");
        app.rows.scroll = 108;
        app.draw_list();
        let after = frame("f2-after-wheel");
        let divide = px(app.layout.list, app.layout.dpi) as u32;
        assert!(before != after);
        for y in 0..before.height() {
            for x in divide..before.width() {
                assert_eq!(before.get_pixel(x, y), after.get_pixel(x, y));
            }
        }
        app.key(f2).unwrap();
        app.key(f2).unwrap();
        assert!(!app.preview.as_ref().unwrap().ready());
        let hidden = receive_detail(&app);
        app.action(11).unwrap();
        app.finish_detail(hidden).unwrap();
        assert!(app.preview.is_none() && !visible(app.body) && text(app.body).is_empty());
        app.key(f2).unwrap();
        let dismissed = receive_detail(&app);
        app.dismiss(false);
        app.finish_detail(dismissed).unwrap();
        assert!(app.preview.is_none() && !visible(app.h));
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    })
    .join()
    .unwrap();
}
