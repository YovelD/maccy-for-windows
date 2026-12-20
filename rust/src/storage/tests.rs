use super::*;
use std::os::windows::fs::OpenOptionsExt;
use std::process::Command;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("Maccy-storage-test-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn clips(&self) -> usize {
        fs::read_dir(&self.0)
            .unwrap()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|s| s == "clip"))
            .count()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn contract_rejects_truncation_and_unsupported_members() {
    let bytes = contract::encode_index(std::iter::empty(), &Preferences::default());
    for i in 0..bytes.len() {
        assert!(contract::index(&bytes[..i]).is_err());
    }
    let mut unknown = bytes;
    let pos = unknown.windows(5).position(|w| w == b"Theme").unwrap();
    unknown[pos] = b'Z';
    assert!(contract::index(&unknown).is_err());

    let mut clip = Clip::default();
    for (n, format) in [
        Format::Text,
        Format::Gif,
        Format::Jpeg,
        Format::Tiff,
        Format::DibV5,
        Format::LocalOnly,
    ]
    .into_iter()
    .enumerate()
    {
        clip.parts
            .insert(format, vec![17; [0, 1, 255, 256, 65535, 65536][n]]);
    }
    clip.native
        .insert("text/fixture".into(), vec![0, 1, 2, 255]);
    let bytes = contract::encode_clip(&clip);
    assert_eq!(contract::clip(&bytes).unwrap(), clip);
}

#[test]
fn rich_duplicate_edit_and_pin_cleanup() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = History::open(&tmp.0)?;
    let mut rich = Clip::from_text("sample");
    rich.parts.insert(Format::Rtf, br"{\rtf1 sample}".to_vec());
    rich.parts.insert(Format::LocalOnly, vec![0; 4]);
    rich.native.insert("text/rtf".into(), vec![1, 2, 3]);
    let id = h.add(&rich, "Writer", "")?;
    h.toggle_pin(id)?;
    h.edit_item(id, "alias", Some("k"), None, Some("code"), Some(true))?;
    assert_eq!(h.add(&Clip::from_text("sample"), "Editor", "")?, id);
    assert_eq!(h.items[0].copies, 2);
    assert_eq!(h.items[0].source, "Writer");
    assert_eq!(h.load(&h.items[0])?, rich);
    let old = h.items[0].clone();
    h.edit_item(id, "alias", Some("\\"), Some("updated"), None, None)?;
    h.set_recognized_text(&old, "stale")?;
    drop(h);
    let mut h = History::open(&tmp.0)?;
    let e = &h.items[0];
    assert_eq!(e.id, id);
    assert_ne!(e.stored_id(), id);
    assert_eq!(e.first, old.first);
    assert_eq!(e.pin.as_deref(), Some("\\"));
    assert!(e.is_template && e.recognized_text.is_none());
    let data = h.load(e)?;
    assert_eq!(data.plain_text().as_deref(), Some("updated"));
    assert!(data.native.is_empty() && data.parts.contains_key(&Format::LocalOnly));
    let second = h.add(&Clip::from_text("two"), "", "")?;
    h.toggle_pin(second)?;
    h.move_pin_to(second, id)?;
    assert_eq!(h.items[0].id, second);
    assert!(!h.available_keys(second).contains(&"\\".to_owned()));
    h.toggle_pin(id)?;
    assert!(!h.items[1].is_template && h.items[1].pin_apps.is_empty());
    h.clear(false)?;
    assert_eq!(tmp.clips(), 1);
    h.clear(true)?;
    assert_eq!(tmp.clips(), 0);
    assert!(History::read_index(&tmp.0)?.0.is_empty());
    Ok(())
}

#[test]
fn missing_or_damaged_payloads_do_not_swallow_new_copies() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = History::open(&tmp.0)?;
    let plain = Clip::from_text("example");
    let mut rich = plain.clone();
    rich.parts.insert(Format::Rtf, br"{\rtf1 example}".to_vec());
    rich.native
        .insert("text/fixture".into(), vec![12; 1024 * 1024]);
    let pin = h.add(&rich, "Writer", "")?;
    h.toggle_pin(pin)?;
    assert_eq!(h.add(&plain, "Editor", "")?, pin);
    assert!(h.checked_payloads.contains_key(&pin));
    fs::write(payload(&tmp.0, pin), b"corrupt")?;
    let fresh = h.add(&plain, "Editor", "")?;
    assert_ne!(fresh, pin);
    assert_eq!(h.add(&plain, "Editor", "")?, fresh);
    assert_eq!(h.items.len(), 2);
    assert_eq!(h.items[0].copies, 2);
    assert!(h.items[0].pin.is_some());
    assert_eq!(fs::read(payload(&tmp.0, pin))?, b"corrupt");
    assert_eq!(h.load(&h.items[1])?, plain);
    fs::remove_file(payload(&tmp.0, fresh))?;
    let next = h.add(&plain, "Editor", "")?;
    assert_ne!(next, fresh);
    drop(h);
    let reopened = History::open(&tmp.0)?;
    assert_eq!(
        reopened.load(reopened.items.iter().find(|e| e.id == next).unwrap())?,
        plain
    );
    Ok(())
}

#[test]
fn most_copied_and_alias_refresh() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = History::open(&tmp.0)?;
    h.configure(Preferences {
        limit: 2,
        sort: "MostCopied".into(),
        ..Preferences::default()
    })?;
    for text in ["A", "A", "A", "B", "B", " C "] {
        h.add(&Clip::from_text(text), "", "")?;
    }
    assert_eq!(h.items[1].title, "·C·");
    h.edit_item(h.items[0].id, "alias", None, None, None, None)?;
    h.configure(Preferences {
        hide_symbols: true,
        ..h.options.clone()
    })?;
    assert_eq!(h.items[0].title, "alias");
    assert_eq!(h.items[1].title, "C");
    assert_eq!(tmp.clips(), 2);
    Ok(())
}

#[test]
fn calendar_boundaries_and_retention() -> Result<()> {
    let ticks = |s: &str| {
        UNIX_EPOCH_TICKS + s.parse::<DateTime<Utc>>().unwrap().timestamp() * TICKS_PER_SEC + 42
    };
    let e = Entry {
        last: ticks("2024-01-31T14:30:00Z"),
        ..Entry::default()
    };
    for (amount, unit, end) in [
        (1, "Months", "2024-02-29T14:30:00Z"),
        (13, "Months", "2025-02-28T14:30:00Z"),
        (13, "Hours", "2024-02-01T03:30:00Z"),
        (4, "Days", "2024-02-04T14:30:00Z"),
        (2, "Weeks", "2024-02-14T14:30:00Z"),
    ] {
        let p = Preferences {
            retention_amount: amount,
            retention_unit: unit.into(),
            ..Preferences::default()
        };
        assert!(!expired(&e, &p, ticks(end) - 1));
        assert!(expired(&e, &p, ticks(end)));
    }
    let tmp = Scratch::new();
    let mut h = History::open(&tmp.0)?;
    let id = h.add(&Clip::from_text("pin"), "", "")?;
    h.toggle_pin(id)?;
    h.add(&Clip::from_text("old"), "", "")?;
    for item in &mut h.items {
        item.last = 0;
    }
    h.configure(Preferences {
        retention_amount: 1,
        ..h.options.clone()
    })?;
    assert_eq!(h.items.len(), 1);
    assert_eq!(h.items[0].id, id);
    h.add(&Clip::from_text("new"), "", "")?;
    h.items[1].last = 0;
    assert!(h.expire()?);
    assert!(!h.expire()?);
    assert_eq!(tmp.clips(), 1);
    Ok(())
}

#[test]
fn failure_to_publish_preserves_previous_profile() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = History::open(&tmp.0)?;
    let id = h.add(&Clip::from_text("synthetic-original"), "", "")?;
    let index = tmp.0.join(files::INDEX);
    let bytes = fs::read(&index)?;
    assert!(!bytes.windows(18).any(|s| s == b"synthetic-original"));
    assert!(History::open(&tmp.0).is_err());
    let guard = File::options().read(true).share_mode(0).open(&index)?;
    assert!(
        h.edit_item(id, "changed", None, Some("changed"), None, None)
            .is_err()
    );
    assert!(h.clear(true).is_err());
    drop(guard);
    assert_eq!(tmp.clips(), 1);
    assert_eq!(fs::read(&index)?, bytes);
    assert_eq!(h.items[0].title, "synthetic-original");
    drop(h);
    fs::write(&index, b"broken")?;
    assert!(History::open(&tmp.0).is_err());
    assert_eq!(fs::read(&index)?, b"broken");
    fs::remove_file(index)?;
    assert!(History::open(&tmp.0).is_err());
    assert_eq!(tmp.clips(), 1);
    Ok(())
}

#[test]
fn temporary_lock_on_deleted_clip_is_retried() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = History::open(&tmp.0)?;
    let id = h.add(&Clip::from_text("example"), "", "")?;
    let path = payload(&tmp.0, id);
    let guard = File::options().read(true).share_mode(0).open(&path)?;
    h.delete(id)?;
    assert!(h.items.is_empty());
    assert!(path.exists());
    drop(guard);
    h.expire()?;
    assert!(!path.exists());
    Ok(())
}

#[test]
fn import_is_exclusive_independent_and_once_only() -> Result<()> {
    let tmp = Scratch::new();
    let dest = tmp.0.join("rust");
    let mut h = History::open(&tmp.0)?;
    let id = h.add(&Clip::from_text("sample"), "", "")?;
    assert!(History::open_or_import(&dest, &tmp.0).is_err());
    drop(h);
    let original = fs::read(tmp.0.join(files::INDEX))?;
    let path = payload(&tmp.0, id);
    let content = fs::read(&path)?;
    fs::remove_file(&path)?;
    assert!(History::open_or_import(&dest, &tmp.0).is_err());
    assert!(!dest.try_exists()?);
    fs::write(&path, &content)?;
    let mut copy = History::open_or_import(&dest, &tmp.0)?;
    assert_eq!(copy.items[0].id, id);
    copy.clear(true)?;
    drop(copy);
    assert!(History::open_or_import(&dest, &tmp.0)?.items.is_empty());
    assert_eq!(fs::read(tmp.0.join(files::INDEX))?, original);
    assert_eq!(fs::read(path)?, content);
    Ok(())
}

#[test]
fn transfers_only_clean_owned_files() -> Result<()> {
    let tmp = Scratch::new();
    let h = History::open(&tmp.0)?;
    let path = h.transfers.create(b"fixture", ".txt")?;
    let other = path.with_file_name("Maccy-other.txt");
    fs::write(&other, b"fixture")?;
    assert!(h.transfers.create(b"", ".exe").is_err());
    h.transfers.clean(false);
    assert!(path.exists());
    drop(h);
    assert!(!path.exists() && other.exists());
    fs::remove_file(other)?;
    fs::remove_dir(path.parent().unwrap())?;
    Ok(())
}

#[test]
#[ignore = "requires Windows PowerShell 5.1 and the C# reference release"]
fn csharp_round_trip() -> Result<()> {
    let tmp = Scratch::new();
    let reference = |mode: &str, profile: &Path| -> Result<()> {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/storage/interop.ps1");
        let code = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-File"])
            .arg(script)
            .arg(mode)
            .arg(profile)
            .status()?;
        assert!(code.success(), "C# fixture {mode} failed");
        Ok(())
    };
    let source = tmp.0.join("csharp");
    let dest = tmp.0.join("rust");
    reference("create", &source)?;
    let mut h = History::open_or_import(&dest, &source)?;
    assert_eq!(h.options.retention_unit, "Weeks");
    assert_eq!(h.options.retention_amount, 1);
    assert_eq!(h.options.last_x, Some(-1096));
    assert!(h.options.presentation_mode);
    assert_eq!(h.options.theme, "Plum");
    assert_eq!(h.options.language, "fr");
    assert_eq!(h.options.preview_gesture.as_deref(), Some(""));
    assert_eq!(h.items[0].title, "東京日本");
    let rich = h.load(&h.items[0])?;
    assert_eq!(rich.native["text/plain"], [42, 0, 255, 1]);
    assert_eq!(h.items[0].formats, signatures(&rich.parts));
    let image = h.items.iter().find(|e| e.source == "paint").unwrap();
    let gif = h.load(image)?.parts.remove(&Format::Gif).unwrap();
    assert_eq!(gif.len(), 34);
    let long = h.items.iter().find(|e| e.source == "editor").unwrap();
    assert_eq!(h.load(long)?.plain_text().unwrap().len(), 100000);
    h.edit_item(long.id, "Edited", None, Some("updated"), None, None)?;
    h.configure(Preferences {
        theme: "Sage".into(),
        ..h.options.clone()
    })?;
    let mut new = Clip::from_text(&"x".repeat(70001));
    new.parts.insert(Format::Gif, gif);
    new.native.insert("text/plain".into(), vec![1; 7]);
    h.add(&new, "Rust", "")?;
    drop(h);
    reference("verify", &dest)?;
    Ok(())
}

/// Run explicitly in Release. The two programs read the same DPAPI files.
/// Restore the encrypted starting index in between runs so both exercise the
/// same copy counters, order and initial serializer output.
#[test]
#[ignore = "compares release-mode persistence with the C# executable"]
fn benchmark_csharp_storage() -> Result<()> {
    const SAMPLES: usize = 31;
    const SOURCE: &str = "Maccy synthetic storage benchmark";
    fn measure(label: &str, mut operation: impl FnMut() -> Result<()>) -> Result<()> {
        for _ in 0..3 {
            operation()?;
        }
        let mut times = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            let start = std::time::Instant::now();
            operation()?;
            times.push(start.elapsed());
        }
        times.sort();
        let ms = |i: usize| times[i].as_secs_f64() * 1000.0;
        println!(
            "Rust {label:<10} p50 {:8.3} ms   p95 {:8.3} ms",
            ms(SAMPLES / 2),
            ms((SAMPLES * 95).div_ceil(100) - 1)
        );
        Ok(())
    }

    let tmp = Scratch::new();
    let options = Preferences {
        limit: 1000,
        ..Preferences::default()
    };
    let mut entries = Vec::with_capacity(1000);
    let now = now_ticks();
    for i in 0..1000 {
        let title = format!("Entry {i:04} {}", "x".repeat(400));
        let clip = Clip::from_text(&title);
        let id = Uuid::new_v4();
        files::write(&payload(&tmp.0, id), contract::encode_clip(&clip))?;
        entries.push(Entry {
            id,
            title,
            source: SOURCE.into(),
            kind: "Text".into(),
            copies: 1,
            first: now - i,
            last: now - i,
            formats: signatures(&clip.parts),
            ..Entry::default()
        });
    }
    files::publish(&tmp.0, contract::encode_index(entries.iter(), &options))?;
    drop(entries);
    let path = tmp.0.join(files::INDEX);
    let original = fs::read(&path)?;
    println!(
        "1000 synthetic entries, {} encrypted index bytes, {SAMPLES} samples after 3 warmups",
        original.len()
    );
    measure("open", || {
        let h = History::open(&tmp.0)?;
        assert_eq!(h.items.len(), 1000);
        Ok(())
    })?;
    let mut h = History::open(&tmp.0)?;
    let first = &h.items[0];
    measure("load", || {
        std::hint::black_box(h.load(first)?);
        Ok(())
    })?;
    let clip = h.load(first)?;
    measure("duplicate", || {
        h.add(&clip, SOURCE, "")?;
        Ok(())
    })?;
    assert_eq!(h.items.len(), 1000);
    assert_eq!(h.items[0].copies, (1 + 3 + SAMPLES) as i32);
    drop(h);
    fs::write(path, original)?;
    let code = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/storage/benchmark.ps1"))
        .arg(&tmp.0)
        .arg(SAMPLES.to_string())
        .status()?;
    assert!(code.success(), "C# storage benchmark failed");
    Ok(())
}
