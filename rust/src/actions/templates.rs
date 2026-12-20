use crate::model::Clip;
use regex::Regex;
use std::{collections::HashMap, ops::Range, sync::LazyLock};
use windows::Win32::{Globalization::*, System::SystemInformation::GetLocalTime};

const TOO_LONG: &str = "The template is too long.";
const MAX_UTF16_UNITS: usize = 4_000_000;

// Doubled braces are literal. Neighbor checks avoid lookaround and do not
// consume delimiters, so adjacent fields like {a}{b} work as expected.
fn tokens(text: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\{([\p{L}_][\p{L}\d_]{0,39})\}").expect("fixed template syntax")
    });
    TOKEN.captures_iter(text).filter_map(|capture| {
        let span = capture.get(0)?.range();
        if text[..span.start].ends_with('{') || text[span.end..].starts_with('}') {
            None
        } else {
            Some((span, capture.get(1)?.as_str()))
        }
    })
}

/// Item order is prompt order. A thirteenth distinct field is the overflow
/// signal used before opening the dialog for this item or the whole stack.
pub fn fields(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for (_, name) in tokens(text) {
        if !matches!(name, "date" | "time") && !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
            if names.len() == 13 {
                break;
            }
        }
    }
    names
}

/// Capture the date and time together once per paste stack. The regional
/// format is independent of the selected interface language.
pub struct TemplateTime {
    date: String,
    time: String,
}

impl TemplateTime {
    pub fn now() -> Self {
        let mut date = [0; 256];
        let mut time = [0; 256];
        // SAFETY: all strings use the Windows user defaults. Both outputs
        // are bounded slices and the SYSTEMTIME stays live across both calls.
        let (d, t) = unsafe {
            let when = GetLocalTime();
            (
                GetDateFormatEx(
                    None,
                    DATE_SHORTDATE,
                    Some(&when),
                    None,
                    Some(&mut date),
                    None,
                ),
                GetTimeFormatEx(None, TIME_NOSECONDS, Some(&when), None, Some(&mut time)),
            )
        };
        let local = |buffer: &[u16], n: i32, fallback: &str| {
            if n > 1 {
                String::from_utf16_lossy(&buffer[..n as usize - 1])
            } else {
                chrono::Local::now().format(fallback).to_string()
            }
        };
        Self {
            date: local(&date, d, "%Y-%m-%d"),
            time: local(&time, t, "%H:%M"),
        }
    }

    pub fn render(
        &self,
        source: &Clip,
        values: &HashMap<String, String>,
    ) -> Result<Clip, &'static str> {
        if values.len() > 12 {
            return Err("Use at most 12 fields at a time.");
        }
        let text = source.preview_text();
        let mut size = text.encode_utf16().count();
        if size > MAX_UTF16_UNITS {
            return Err(TOO_LONG);
        }
        let mut result = String::with_capacity(text.len());
        let mut offset = 0;
        for (span, name) in tokens(&text) {
            let value = match name {
                "date" => &self.date,
                "time" => &self.time,
                _ => values
                    .get(name)
                    .ok_or("Open Maccy to fill in this template.")?,
            };
            if value.contains('\0') {
                return Err("Clipboard text cannot contain a null character.");
            }
            size = size - text[span.clone()].encode_utf16().count() + value.encode_utf16().count();
            if size > MAX_UTF16_UNITS {
                return Err(TOO_LONG);
            }
            result.push_str(&text[offset..span.start]);
            result.push_str(value);
            offset = span.end;
        }
        result.push_str(&text[offset..]);
        Ok(Clip::from_text(&result).inherit_privacy(source))
    }
}

pub fn render(source: &Clip, values: &HashMap<String, String>) -> Result<Clip, &'static str> {
    TemplateTime::now().render(source, values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Format;

    #[test]
    fn named_fields_are_literal_and_local() {
        let text = "Hi {name} {date} {time} {name} {{literal}}";
        let mut clip = Clip::from_text(text);
        clip.parts.insert(Format::LocalOnly, vec![0; 4]);
        let now = TemplateTime {
            date: "17/12/2026".to_owned(),
            time: "15:20".to_owned(),
        };
        assert_eq!(fields(text), ["name"]);
        assert!(render(&clip, &HashMap::new()).is_err());
        let result = now
            .render(
                &clip,
                &HashMap::from([("name".to_owned(), "{time}".to_owned())]),
            )
            .unwrap();
        assert_eq!(
            result.plain_text().as_deref(),
            Some("Hi {time} 17/12/2026 15:20 {time} {{literal}}")
        );
        assert!(result.parts.contains_key(&Format::LocalOnly));
        assert_eq!(clip.plain_text().as_deref(), Some(text));
        let current = TemplateTime::now();
        assert!(!current.date.is_empty() && !current.time.is_empty());
    }

    #[test]
    fn names_distinct_bounded_and_unicode() {
        assert_eq!(
            fields("{{one}} {name}{name}{Name}{_12} {équipe} {0} {東京} {abc-1}"),
            ["name", "Name", "_12", "équipe", "東京"]
        );
        assert!(fields(&format!("{{{}}}", "a".repeat(41))).is_empty());
        assert_eq!(
            fields(
                &(1..=15)
                    .map(|i| format!("{{field{i}}}"))
                    .collect::<String>()
            )
            .len(),
            13
        );
    }
}
