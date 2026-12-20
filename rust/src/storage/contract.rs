//! Mapping of the v1 HistoryState and Clip data contracts. DataContractSerializer
//! expects members in ordinal name order, including optional members.

use super::{
    Result, invalid,
    nbfx::{Reader, Value, Writer},
};
use crate::model::{Clip, Entry, Format, Preferences};
use std::collections::{BTreeMap, HashSet};

const FORMAT_STR: &str = "KeyValueOfClipFormatstringRxs1yin_S";
const FORMAT_BIN: &str = "KeyValueOfClipFormatbase64BinaryRxs1yin_S";
const STRING_STR: &str = "KeyValueOfstringstring";
const STRING_BIN: &str = "KeyValueOfstringbase64Binary";

fn format_key(key: Format) -> &'static str {
    match key {
        Format::Text => "Text",
        Format::Html => "Html",
        Format::Rtf => "Rtf",
        Format::Files => "Files",
        Format::Png => "Png",
        Format::Dib => "Dib",
        Format::DibV5 => "DibV5",
        Format::LocalOnly => "LocalOnly",
        Format::Jpeg => "Jpeg",
        Format::Tiff => "Tiff",
        Format::Gif => "Gif",
    }
}

fn read_formats<T: Value>(
    r: &mut Reader<'_>,
    name: &str,
    pair: &str,
    map: &mut BTreeMap<Format, T>,
) -> Result<()> {
    use Format::*;
    const KEYS: [Format; 11] = [
        Text, Html, Rtf, Files, Png, Dib, DibV5, LocalOnly, Jpeg, Tiff, Gif,
    ];
    r.map(name, pair, |key, value| {
        let format = KEYS
            .into_iter()
            .find(|k| format_key(*k) == key)
            .ok_or_else(invalid)?;
        if map.insert(format, value).is_some() {
            return Err(invalid());
        }
        Ok(())
    })
}

fn read_map<T: Value>(
    r: &mut Reader<'_>,
    name: &str,
    pair: &str,
    map: &mut BTreeMap<String, T>,
) -> Result<()> {
    r.map(name, pair, |key, value| {
        if map.insert(key, value).is_some() {
            return Err(invalid());
        }
        Ok(())
    })
}

fn write_formats<T: Value>(w: &mut Writer, name: &str, pair: &str, map: &BTreeMap<Format, T>) {
    // Keep newer enum variants in optional dictionaries so pre-2.9 readers
    // can skip those members without failing on an unknown enum constant.
    let extended = name.starts_with("Extended");
    let entries = map.iter().filter_map(|(&k, v)| {
        let new = matches!(k, Format::Jpeg | Format::Tiff | Format::Gif);
        (extended == new).then_some((format_key(k), v))
    });
    w.map(name, pair, entries, !extended);
}

pub(super) fn clip(bytes: &[u8]) -> Result<Clip> {
    let mut r = Reader::root(bytes, "Clip")?;
    let mut c = Clip::default();
    read_formats(&mut r, "ExtendedParts", FORMAT_BIN, &mut c.parts)?;
    read_map(&mut r, "NativeParts", STRING_BIN, &mut c.native)?;
    read_formats(&mut r, "Parts", FORMAT_BIN, &mut c.parts)?;
    r.finish()?;
    if c.parts.is_empty() {
        return Err(invalid());
    }
    Ok(c)
}

pub(super) fn encode_clip(c: &Clip) -> Vec<u8> {
    let size = c
        .parts
        .values()
        .chain(c.native.values())
        .map(Vec::len)
        .sum::<usize>();
    let mut w = Writer::root("Clip", size + 1024);
    write_formats(&mut w, "ExtendedParts", FORMAT_BIN, &c.parts);
    w.map("NativeParts", STRING_BIN, c.native.iter(), false);
    write_formats(&mut w, "Parts", FORMAT_BIN, &c.parts);
    w.finish()
}

fn entry(r: &mut Reader<'_>) -> Result<Entry> {
    let mut e = Entry {
        copies: r.required("Copies")?,
        ..Entry::default()
    };
    read_formats(r, "ExtendedFormats", FORMAT_STR, &mut e.formats)?;
    e.first = r.required("First")?;
    read_formats(r, "Formats", FORMAT_STR, &mut e.formats)?;
    e.id = r.required("Id")?;
    r.field("IsTemplate", &mut e.is_template)?;
    e.kind = r.required("Kind")?;
    e.last = r.required("Last")?;
    read_map(r, "NativeFormats", STRING_STR, &mut e.native_formats)?;
    r.field("PayloadId", &mut e.payload_id)?;
    r.field("Pin", &mut e.pin)?;
    r.field("PinApps", &mut e.pin_apps)?;
    r.field("RecognizedText", &mut e.recognized_text)?;
    r.field("Source", &mut e.source)?;
    r.field("SourcePath", &mut e.source_path)?;
    r.field("Thumbnail", &mut e.thumbnail)?;
    e.title = r.required("Title")?;
    r.end()?;
    if e.id.is_nil() || e.formats.is_empty() {
        return Err(invalid());
    }
    Ok(e)
}

fn write_entry(w: &mut Writer, e: &Entry) {
    w.start("Entry");
    w.field("Copies", &e.copies);
    write_formats(w, "ExtendedFormats", FORMAT_STR, &e.formats);
    w.field("First", &e.first);
    write_formats(w, "Formats", FORMAT_STR, &e.formats);
    w.field("Id", &e.id);
    if e.is_template {
        w.field("IsTemplate", &true);
    }
    w.field("Kind", &e.kind);
    w.field("Last", &e.last);
    w.map("NativeFormats", STRING_STR, e.native_formats.iter(), false);
    if let Some(id) = e.payload_id {
        w.field("PayloadId", &id);
    }
    w.field("Pin", &e.pin);
    if !e.pin_apps.is_empty() {
        w.field("PinApps", &e.pin_apps);
    }
    if let Some(text) = &e.recognized_text {
        w.field("RecognizedText", text);
    }
    w.field("Source", &e.source);
    if !e.source_path.is_empty() {
        w.field("SourcePath", &e.source_path);
    }
    if e.thumbnail.is_empty() {
        w.field("Thumbnail", &None::<Vec<u8>>);
    } else {
        w.field("Thumbnail", &e.thumbnail);
    }
    w.field("Title", &e.title);
    w.end();
}

// Both directions share one ordered list. PickerGestures is a dictionary,
// RetentionHours a deprecated field read only by the migration below.
macro_rules! preferences {
    ($field:ident, $gestures:expr, $legacy:expr) => {
        $field!("Allowlist", allowlist);
        $field!("AutoPreview", auto_preview);
        $field!("AutoUpdate", auto_update);
        $field!("ClearClipboard", clear_clipboard);
        $field!("ClearOnQuit", clear_on_quit);
        $field!("Delay", delay);
        $field!("DeleteGesture", delete_gesture);
        $field!("HideFooter", hide_footer);
        $field!("HideSwatches", hide_swatches);
        $field!("HideSymbols", hide_symbols);
        $field!("HideTitle", hide_title);
        $field!("HideTray", hide_tray);
        $field!("HideTypeIcons", hide_type_icons);
        $field!("Highlight", highlight);
        $field!("Hotkey", hotkey);
        $field!("IgnoredApps", ignored_apps);
        $field!("IgnoredFormats", ignored_formats);
        $field!("ImageHeight", image_height);
        $field!("Language", language);
        $field!("LastX", last_x);
        $field!("LastY", last_y);
        $field!("Limit", limit);
        $field!("NotifyOnCapture", notify_on_capture);
        $field!("NotifyOnSelection", notify_on_selection);
        $field!("OpeningModifiers", opening_modifiers);
        $field!("PasteByDefault", paste_by_default);
        $field!("Patterns", patterns);
        $field!("Paused", paused);
        $gestures;
        $field!("PickerHeight", picker_height);
        $field!("PickerWidth", picker_width);
        $field!("PinGesture", pin_gesture);
        $field!("PinsAtBottom", pins_at_bottom);
        $field!("PlainByDefault", plain_by_default);
        $field!("PlayFeedbackSound", play_feedback_sound);
        $field!("Position", position);
        $field!("PresentationMode", presentation_mode);
        $field!("PreviewGesture", preview_gesture);
        $field!("PreviewWidth", preview_width);
        $field!("RecentInTray", recent_in_tray);
        $field!("RetentionAmount", retention_amount);
        $legacy;
        $field!("RetentionUnit", retention_unit);
        $field!("Screen", screen);
        $field!("Search", search);
        $field!("SearchField", search_field);
        $field!("ShowAppIcons", show_app_icons);
        $field!("SkipClearPrompt", skip_clear_prompt);
        $field!("SkipFiles", skip_files);
        $field!("SkipImages", skip_images);
        $field!("SkipText", skip_text);
        $field!("Sort", sort);
        $field!("Theme", theme);
        $field!("TrayIcon", tray_icon);
        $field!("UpdateRepository", update_repository);
    };
}

pub(super) fn index(bytes: &[u8]) -> Result<(Vec<Entry>, Preferences)> {
    let mut r = Reader::root(bytes, "HistoryState")?;
    r.start("Items")?;
    let mut entries = Vec::new();
    let mut ids = HashSet::new();
    while r.optional("Entry")? {
        let e = entry(&mut r)?;
        if !ids.insert(e.id) {
            return Err(invalid());
        }
        entries.push(e);
    }
    r.end()?;
    r.start("Options")?;
    let mut p = Preferences::default();
    let mut hours = 0i32;
    macro_rules! read {
        ($name:literal, $field:ident) => {
            r.field($name, &mut p.$field)?
        };
    }
    preferences!(
        read,
        read_map(&mut r, "PickerGestures", STRING_STR, &mut p.picker_gestures)?,
        r.field("RetentionHours", &mut hours)?
    );
    r.end()?;
    r.finish()?;
    if p.retention_amount == 0 && matches!(hours, 1 | 24 | 168) {
        p.retention_amount = 1;
        p.retention_unit = match hours {
            24 => "Days",
            168 => "Weeks",
            _ => "Hours",
        }
        .into();
    }
    validate(&p)?;
    Ok((entries, p))
}

pub(super) fn validate(p: &Preferences) -> Result<()> {
    if p.limit <= 0
        || p.retention_amount < 0
        || !matches!(
            p.retention_unit.as_str(),
            "Hours" | "Days" | "Weeks" | "Months"
        )
        || !matches!(p.sort.as_str(), "LastCopied" | "FirstCopied" | "MostCopied")
        || !matches!(p.search.as_str(), "Exact" | "Fuzzy" | "Regex" | "Mixed")
        || !matches!(
            p.search_field.as_str(),
            "Always" | "DuringSearch" | "Hidden"
        )
        || !matches!(
            p.theme.as_str(),
            "System" | "Light" | "Dark" | "Sage" | "Plum"
        )
        || !matches!(
            p.tray_icon.as_str(),
            "Maccy" | "Clipboard" | "Scissors" | "Paperclip"
        )
        || !matches!(
            p.highlight.as_str(),
            "Bold" | "Italic" | "Underline" | "Color"
        )
    {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn encode_index<'a>(
    entries: impl Iterator<Item = &'a Entry> + Clone,
    p: &Preferences,
) -> Vec<u8> {
    let size: usize = entries
        .clone()
        .map(|e| {
            e.thumbnail.len()
                + e.title.len()
                + e.source.len()
                + e.source_path.len()
                + e.recognized_text.as_ref().map_or(0, String::len)
                + 384
                + 112 * (e.formats.len() + e.native_formats.len())
        })
        .sum();
    let mut w = Writer::root("HistoryState", size + 2048);
    w.start("Items");
    for e in entries {
        write_entry(&mut w, e);
    }
    w.end();
    w.start("Options");
    macro_rules! write {
        ($name:literal, $field:ident) => {
            w.field($name, &p.$field)
        };
    }
    preferences!(
        write,
        w.map(
            "PickerGestures",
            STRING_STR,
            p.picker_gestures.iter(),
            false
        ),
        {}
    );
    w.end();
    w.finish()
}
