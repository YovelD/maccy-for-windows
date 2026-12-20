//! Pure capture/restore policy. The tests supply a synthetic clipboard, so
//! running them cannot read, empty or overwrite the interactive clipboard.
use super::{Clip, ClipError, Preferences};
use crate::model::Format::{self, *};
use crate::patterns::with_exclusions;

pub(super) const BUDGET: usize = 128 * 1024 * 1024;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Key<'a> {
    Id(u32),
    Name(&'a str),
}
use Key::{Id, Name};

pub(super) const RESTORED: Key<'static> = Name("Maccy.Windows.Restored");
const EXCLUDE: Key<'static> = Name("ExcludeClipboardContentFromMonitorProcessing");
const IGNORE: Key<'static> = Name("Clipboard Viewer Ignore");
const HISTORY: Key<'static> = Name("CanIncludeInClipboardHistory");
const CLOUD: Key<'static> = Name("CanUploadToCloudClipboard");
const READ: [Format; 10] = [Files, Png, Jpeg, Gif, Tiff, Html, Rtf, Text, DibV5, Dib];
const WRITE: [Format; 10] = [Files, Png, Jpeg, Gif, Tiff, DibV5, Dib, Html, Rtf, Text];

fn key(f: Format) -> Key<'static> {
    match f {
        Files => Id(15),
        Png => Name("PNG"),
        Jpeg => Name("JFIF"),
        Gif => Name("GIF"),
        Tiff => Id(6),
        Html => Name("HTML Format"),
        Rtf => Name("Rich Text Format"),
        Text => Id(13),
        DibV5 => Id(17),
        Dib => Id(8),
        LocalOnly => CLOUD,
    }
}

pub(super) trait Reader {
    fn available(&self, key: Key<'_>) -> Result<bool, ClipError>;
    fn read(&self, key: Key<'_>, limit: usize) -> Option<Vec<u8>>;
    fn native_formats(&self) -> Vec<(u32, String)>;
}

pub fn matches_app(source: &str, list: &str) -> bool {
    if source.is_empty() || list.is_empty() {
        return false;
    }
    let process = source.to_lowercase();
    list.split([',', ';', '\r', '\n']).any(|name| {
        let name = name.trim().to_lowercase();
        name == process || name.strip_suffix(".exe") == Some(process.as_str())
    })
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\r', '\n']).filter(|s| !s.trim().is_empty())
}

fn custom_key(line: &str) -> Option<Key<'_>> {
    let name = line.trim();
    if name.contains('\0') || name.encode_utf16().count() > 255 {
        return None;
    }
    if name.chars().all(|c| c.is_numeric()) {
        return name
            .parse::<u16>()
            .ok()
            .filter(|n| *n > 0)
            .map(|id| Id(id.into()));
    }
    Some(Name(name))
}

pub fn valid_formats(value: &str) -> bool {
    lines(value).all(|s| custom_key(s).is_some())
}

pub fn valid_patterns(value: &str) -> bool {
    with_exclusions(value, |rules| rules.is_some())
}

// Keep only known self-contained companion formats. Never treat shell IDs,
// embedded OLE objects or owner-dependent handles as reusable payloads.
fn portable(name: &str) -> bool {
    if name.contains('\0') || name.encode_utf16().count() > 255 {
        return false;
    }
    matches!(
        name,
        "Csv" | "Biff8" | "Biff12" | "XML Spreadsheet" | "Rich Text Format Without Objects"
    ) || name.split_once('/').is_some_and(|(prefix, _)| {
        ["text", "image", "application"]
            .iter()
            .any(|kind| prefix.eq_ignore_ascii_case(kind))
    })
}

fn opted_out(reader: &impl Reader, marker: Key<'_>) -> Result<bool, ClipError> {
    if !reader.available(marker)? {
        return Ok(false);
    }
    // A missing, malformed or unreadable Windows opt-in DWORD is a refusal.
    // GlobalSize can be slightly larger than the requested 4 bytes.
    Ok(!reader
        .read(marker, 256)
        .is_some_and(|bytes| bytes.starts_with(&1u32.to_le_bytes())))
}

fn normalize_unicode(bytes: &mut Vec<u8>) -> bool {
    let units = bytes.as_chunks::<2>().0;
    let length = units
        .iter()
        .position(|w| *w == [0, 0])
        .unwrap_or(units.len())
        * 2;
    bytes.truncate(length);
    // Avoid doubling a large, unterminated UTF-16 allocation for two bytes.
    bytes.reserve_exact(2);
    bytes.extend([0, 0]);
    length > 0
}

pub(super) fn collect(
    reader: &impl Reader,
    source: &str,
    opts: &Preferences,
    mut remaining: usize,
) -> Result<Option<Clip>, ClipError> {
    if opts.paused
        // An unknown owner cannot be checked against an exclusion list.
        || (source.is_empty() && !opts.ignored_apps.trim().is_empty())
        || matches_app(source, &opts.ignored_apps) != opts.allowlist
        || reader.available(RESTORED)?
        || reader.available(EXCLUDE)?
        || reader.available(IGNORE)?
        || opted_out(reader, HISTORY)?
    {
        return Ok(None);
    }
    for line in lines(&opts.ignored_formats) {
        let id = custom_key(line).ok_or_else(ClipError::invalid)?;
        if reader.available(id)? {
            return Ok(None);
        }
    }
    let check_text = !opts.patterns.trim().is_empty();
    let mut clip = Clip::default();
    for format in READ {
        let is_text = matches!(format, Text | Rtf | Html);
        if (format == Files && opts.skip_files)
            || (format.is_image() && opts.skip_images)
            || (is_text && opts.skip_text && !check_text)
            || (format == Dib && clip.parts.contains_key(&DibV5))
        {
            continue;
        }
        let id = key(format);
        if !reader.available(id)? {
            continue;
        }
        let Some(mut bytes) = reader.read(id, remaining) else {
            if is_text && check_text {
                return Ok(None);
            }
            continue;
        };
        remaining -= bytes.len();
        if format == Text && !normalize_unicode(&mut bytes) {
            continue;
        }
        clip.parts.insert(format, bytes);
    }
    if clip.parts.is_empty() {
        return Ok(None);
    }
    if !opts.skip_text && !opts.skip_images && !opts.skip_files {
        for (id, name) in reader.native_formats() {
            if portable(&name)
                && let Some(data) = reader.read(Id(id), remaining)
            {
                remaining -= data.len();
                clip.native.insert(name, data);
            }
        }
    }
    if opted_out(reader, CLOUD)? {
        clip.parts.insert(LocalOnly, vec![0; 4]);
    }
    Ok(Some(clip))
}

pub(super) fn filter(mut clip: Clip, opts: &Preferences) -> Option<Clip> {
    if !opts.patterns.trim().is_empty() {
        // Validate even for a non-text clip. An unreadable rule or failed
        // match must not silently disable the user's privacy preferences.
        with_exclusions(&opts.patterns, |rules| {
            let rules = rules?;
            if clip.parts.keys().any(|k| matches!(k, Text | Rtf | Html)) {
                let text = clip.plain_text().or_else(|| clip.rich_text())?;
                if rules.excludes(&text) {
                    return None;
                }
            }
            Some(())
        })?;
    }
    if opts.skip_text {
        clip.parts.retain(|f, _| !matches!(f, Text | Rtf | Html));
    }
    // Normally the first non-space character is enough. Never allocate a
    // second, UTF-8 copy of a multi-megabyte string just to check whitespace.
    if clip.parts.keys().all(|&k| matches!(k, Text | LocalOnly))
        && clip.parts.get(&Text).is_none_or(|bytes| {
            super::clip::characters(bytes).all(|c| c == '\0' || c.is_whitespace())
        })
    {
        return None;
    }
    Some(clip)
}

type Part<'a> = (Key<'a>, &'a [u8]);
pub(super) fn restore_parts(clip: &Clip, plain: bool) -> Result<Vec<Part<'_>>, ClipError> {
    let strip = plain && clip.parts.contains_key(&Text);
    let mut result: Vec<Part<'_>> = Vec::new();
    if clip.parts.contains_key(&LocalOnly) {
        result.push((CLOUD, &[0; 4]));
    }
    if !strip {
        for (name, data) in &clip.native {
            if portable(name) {
                result.push((Name(name), data));
            }
        }
    }
    let mut has_data = false;
    for f in WRITE {
        if strip && !matches!(f, Files | Text) {
            continue;
        }
        if let Some(data) = clip.parts.get(&f) {
            result.push((key(f), data));
            has_data = true;
        }
    }
    has_data.then_some(result).ok_or_else(ClipError::invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fixture(Vec<(Key<'static>, Vec<u8>)>);

    impl Reader for Fixture {
        fn available(&self, key: Key<'_>) -> Result<bool, ClipError> {
            Ok(self.0.iter().any(|(k, _)| *k == key))
        }
        fn read(&self, key: Key<'_>, limit: usize) -> Option<Vec<u8>> {
            let (_, bytes) = self.0.iter().find(|(k, _)| *k == key)?;
            (!bytes.is_empty() && bytes.len() <= limit).then(|| bytes.clone())
        }
        fn native_formats(&self) -> Vec<(u32, String)> {
            vec![
                (0xc000, "text/csv".into()),
                (0xc001, "Object Descriptor".into()),
            ]
        }
    }
    impl Fixture {
        fn text(value: &str) -> Self {
            Self(vec![(
                key(Text),
                Clip::from_text(value).parts.remove(&Text).unwrap(),
            )])
        }
        fn with(mut self, key: Key<'static>, data: &[u8]) -> Self {
            self.0.push((key, data.to_vec()));
            self
        }
        fn capture(&self, opts: &Preferences) -> Option<Clip> {
            collect(self, "WINWORD", opts, BUDGET)
                .unwrap()
                .and_then(|c| filter(c, opts))
        }
    }

    #[test]
    fn capture_switches_are_independent_for_mixed_data() {
        let data = Fixture::text("Fixture")
            .with(key(Png), &[1, 2, 3])
            .with(
                key(Files),
                &Clip::from_file(r"C:\Fixture.txt").parts[&Files],
            )
            .with(Id(0xc000), b"one,two");
        for mask in 0..16 {
            let p = Preferences {
                skip_text: mask & 1 != 0,
                skip_images: mask & 2 != 0,
                skip_files: mask & 4 != 0,
                paused: mask & 8 != 0,
                ..Default::default()
            };
            let clip = data.capture(&p);
            if mask >= 7 {
                assert!(clip.is_none());
            } else {
                let clip = clip.unwrap();
                for (format, disabled) in [
                    (Text, p.skip_text),
                    (Png, p.skip_images),
                    (Files, p.skip_files),
                ] {
                    assert_eq!(clip.parts.contains_key(&format), !disabled);
                }
                assert_eq!(clip.native.contains_key("text/csv"), mask == 0);
            }
        }
    }

    #[test]
    fn windows_exclusions_and_local_only() {
        let opts = Preferences::default();
        for k in [
            EXCLUDE,
            IGNORE,
            RESTORED,
            HISTORY,
            Name("com.agilebits.onepassword"),
        ] {
            assert!(
                Fixture::text("value")
                    .with(k, &[0; 4])
                    .capture(&opts)
                    .is_none()
            );
        }
        assert!(
            Fixture::text("value")
                .with(HISTORY, &[1])
                .capture(&opts)
                .is_none()
        );
        let clip = Fixture::text("Grüße 📋")
            .with(HISTORY, &[1, 0, 0, 0, 0, 0, 0, 0])
            .with(CLOUD, &[])
            .capture(&opts)
            .unwrap();
        assert_eq!(clip.parts[&LocalOnly], [0; 4]);
        let transformed = Clip::from_text("Test").inherit_privacy(&clip);
        assert_eq!(
            restore_parts(&transformed, true).unwrap()[0],
            (CLOUD, &[0u8; 4][..])
        );
    }

    #[test]
    fn office_privacy_combinations() {
        let mut opts = Preferences {
            allowlist: true,
            ignored_apps: "Editor; WinWord.EXE".into(),
            patterns: "^Fixture private".into(),
            skip_text: true,
            ..Default::default()
        };
        let mixed = Fixture::text("Fixture private with file").with(key(Files), &[2; 32]);
        assert!(mixed.capture(&opts).is_none());
        let public = Fixture::text("other").with(key(Files), &[2; 32]);
        assert_eq!(public.capture(&opts).unwrap().parts.len(), 1);
        opts.allowlist = false;
        assert!(public.capture(&opts).is_none());
        opts.ignored_apps.clear();
        opts.ignored_formats = " 15 \nother".into();
        assert!(public.capture(&opts).is_none());
        opts.ignored_formats = "Custom marker".into();
        assert!(
            public
                .with(Name("Custom marker"), &[1])
                .capture(&opts)
                .is_none()
        );
        assert!(!matches_app("", ",;.exe"));
        assert!(matches_app("KeePassXC", "Editor, keepassxc.EXE"));
    }

    #[test]
    fn unknown_owners_require_an_unrestricted_application_policy() {
        let fixture = Fixture::text("unidentified");
        let mut opts = Preferences::default();
        let accepts = |p: &Preferences| collect(&fixture, "", p, BUDGET).unwrap().is_some();
        assert!(accepts(&opts));
        opts.ignored_apps = "Private.exe".into();
        assert!(!accepts(&opts));
        opts.allowlist = true;
        assert!(!accepts(&opts));
        opts.ignored_apps.clear();
        assert!(!accepts(&opts));
    }

    #[test]
    fn malformed_filters_fail_closed() {
        assert!(!valid_formats("0"));
        assert!(!valid_formats("65536"));
        assert!(!valid_formats(&"a".repeat(256)));
        assert!(valid_formats("13\r\n  PNG \n65535"));
        assert!(!valid_patterns("["));
        let opts = Preferences {
            patterns: "[".into(),
            ..Default::default()
        };
        assert!(Fixture::text("value").capture(&opts).is_none());
        let opts = Preferences {
            patterns: "secret".into(),
            ..Default::default()
        };
        assert!(
            Fixture::default()
                .with(key(Html), b"<p>secret</p>")
                .capture(&opts)
                .is_none()
        );
    }

    #[test]
    fn imported_dotnet_rules_are_applied_and_cache_tracks_changes() {
        let mut opts = Preferences {
            patterns: r"^secret$\r\n(?i)(?<=code: )\d{4}(?!\d)".replace(r"\r\n", "\r\n"),
            ..Default::default()
        };
        assert!(valid_patterns(&opts.patterns));
        assert!(Fixture::text("secret\n").capture(&opts).is_none());
        assert!(Fixture::text("Code: 1234").capture(&opts).is_none());
        assert!(Fixture::text("code: 12345").capture(&opts).is_some());
        opts.patterns = "^[a-z&&0-9~~]+$".into();
        assert!(valid_patterns(&opts.patterns));
        assert!(Fixture::text("secret&~123").capture(&opts).is_none());
        assert!(Fixture::text("OTHER").capture(&opts).is_some());
        opts.patterns = r"^(?<name>\w+):\k<name>$".into();
        assert!(Fixture::text("été:été").capture(&opts).is_none());
        assert!(Fixture::text("Code: 1234").capture(&opts).is_some());
        opts.patterns = r"^(?<open>a)+(?<-open>b)+$".into();
        assert!(!valid_patterns(&opts.patterns));
        assert!(Fixture::text("not checked").capture(&opts).is_none());
        opts.patterns = String::new();
        assert!(Fixture::text("not checked").capture(&opts).is_some());
    }

    #[test]
    fn resource_limits_never_allow_a_partial_privacy_check() {
        let text = Fixture::text(&"x".repeat(70_000));
        let mut opts = Preferences {
            patterns: "(?<=pin=)secret".into(),
            ..Default::default()
        };
        assert!(text.capture(&opts).is_none());
        opts.patterns = "ordinary".into();
        assert!(text.capture(&opts).is_some());
        opts.patterns = "a".repeat(70_000);
        assert!(!valid_patterns(&opts.patterns));
        assert!(Fixture::text("test").capture(&opts).is_none());
    }

    #[test]
    fn budget_keeps_small_formats_unless_filter_cannot_be_checked() {
        let mut opts = Preferences::default();
        let data = Fixture::text("short")
            .with(key(Png), &[0; 64])
            .with(key(Dib), &[1; 8])
            .with(key(DibV5), &[2; 8]);
        let result = collect(&data, "test", &opts, 30).unwrap().unwrap();
        assert_eq!(result.parts.len(), 2);
        assert_eq!(result.parts[&DibV5], [2; 8]);
        opts.patterns = "private".into();
        let data = Fixture::text("private").with(key(Png), &[0; 10]);
        assert!(collect(&data, "test", &opts, 20).unwrap().is_none());
    }

    #[test]
    fn plain_restore_only_strips_when_unicode_is_available() {
        let opts = Preferences::default();
        assert!(Fixture::text(" \r\n\t").capture(&opts).is_none());
        let mut clip = Fixture::text("Name\0padding")
            .with(key(Rtf), b"rtf")
            .with(Id(0xc000), b"csv")
            .with(Id(0xc001), b"opaque")
            .capture(&opts)
            .unwrap();
        assert_eq!(clip.plain_text().as_deref(), Some("Name"));
        assert_eq!(clip.native.len(), 1);
        let keys = |clip: &Clip, plain| {
            restore_parts(clip, plain)
                .unwrap()
                .iter()
                .map(|(k, _)| format!("{k:?}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            keys(&clip, false),
            ["Name(\"text/csv\")", "Name(\"Rich Text Format\")", "Id(13)"]
        );
        assert_eq!(keys(&clip, true), ["Id(13)"]);
        clip.parts.insert(Files, vec![1; 24]);
        assert_eq!(keys(&clip, true), ["Id(15)", "Id(13)"]);
        clip.parts.remove(&Text);
        assert_eq!(keys(&clip, true), keys(&clip, false));
        assert!(restore_parts(&Clip::default(), false).is_err());
    }
}
