//! Smart Paste and opted-in pinned templates. All transformations are local and
//! side-effect free. The caller decides when to copy, export or create a file.
mod images;
mod templates;
pub use images::{decode, decode_with_size, export, thumbnail};
pub use templates::{TemplateTime, fields, render};

use crate::model::Clip;
use regex::Regex;
use std::sync::LazyLock;

const FAILED: &str = "Could not complete this action.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    CleanLink,
    Upper,
    Lower,
    SingleLine,
    Spaces,
    Json,
    TextFile,
    Qr,
    Image,
    Half,
    Jpeg,
    Ocr,
    Base64,
    Scan,
    Paths,
    Names,
}

pub fn available(source: &Clip, ocr: &str) -> Vec<(Action, &'static str)> {
    use Action::*;
    match source.kind() {
        "Files" => vec![(Paths, "Full paths"), (Names, "File names")],
        "Image" => {
            let mut list = vec![
                (Image, "Original size"),
                (Half, "Resize to 50%"),
                (Jpeg, "Compress as JPEG"),
            ];
            if !ocr.trim().is_empty() {
                list.push((Ocr, "Recognized text"));
            }
            list.extend([(Base64, "PNG as Base64"), (Scan, "Read QR code")]);
            list
        }
        _ => {
            let mut list = Vec::new();
            if is_link(source.preview_text().trim()) {
                list.push((CleanLink, "Remove tracking parameters"));
            }
            list.extend([
                (Lower, "Lowercase"),
                (Upper, "Uppercase"),
                (SingleLine, "Remove line breaks"),
                (Spaces, "Trim extra spaces"),
                (Json, "Format JSON"),
                (TextFile, "Text file (.txt)"),
                (Qr, "Generate QR code"),
            ]);
            list
        }
    }
}

fn is_link(input: &str) -> bool {
    let Some((scheme, rest)) = input.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        && !host.is_empty()
        && !host.starts_with(':')
        && !input.contains(char::is_whitespace)
        && !input.contains(char::is_control)
}

fn tracking(field: &str) -> bool {
    let key = field.split_once('=').map_or(field, |(key, _)| key);
    let mut bytes = key.bytes();
    let mut decoded = [0; 8];
    let mut n = 0;
    while let Some(mut byte) = bytes.next() {
        if n == decoded.len() {
            return false;
        }
        if byte == b'%' {
            let mut hex = || char::from(bytes.next()?).to_digit(16);
            let (Some(a), Some(b)) = (hex(), hex()) else {
                return false;
            };
            byte = (a * 16 + b) as u8;
        }
        decoded[n] = byte.to_ascii_lowercase();
        n += 1;
        if n == 4 && &decoded[..4] == b"utm_" {
            return true;
        }
    }
    matches!(
        &decoded[..n],
        b"fbclid" | b"gclid" | b"msclkid" | b"dclid" | b"mc_eid" | b"mc_cid" | b"igshid"
    )
}

/// Remove only recognized fields. Preserve escape sequences, duplicate
/// keys, query ordering and fragments byte-for-byte, including signed URLs.
fn clean_link(input: &str) -> String {
    if !is_link(input) {
        return input.to_owned();
    }
    let end = input.find('#').unwrap_or(input.len());
    let Some((prefix, query)) = input[..end].split_once('?') else {
        return input.to_owned();
    };
    let mut result = prefix.to_owned();
    let mut delimiter = '?';
    for field in query.split('&').filter(|field| !tracking(field)) {
        result.push(delimiter);
        result.push_str(field);
        delimiter = '&';
    }
    result.push_str(&input[end..]);
    result
}

fn pretty_json(input: &str) -> Result<String, &'static str> {
    if input.encode_utf16().count() > 1_000_000 {
        return Err("This JSON is too large.");
    }
    // Validate with serde_json. Re-indent tokens directly so repeated keys,
    // escapes and the spelling of numbers (even beyond 64 bits) all survive.
    serde_json::from_str::<serde_json::Value>(input).map_err(|_| "Invalid JSON.")?;
    let mut out = String::with_capacity(input.len());
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut opening = false;
    let newline = |out: &mut String, depth| {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', depth * 2));
    };
    for ch in input.chars() {
        if in_string {
            out.push(ch);
            if ch == '"' && !escaped {
                in_string = false;
            }
            escaped = !escaped && ch == '\\';
        } else if !ch.is_ascii_whitespace() {
            let close = matches!(ch, '}' | ']');
            if close {
                depth -= 1;
            }
            if opening != close {
                newline(&mut out, depth);
            }
            opening = matches!(ch, '{' | '[');
            out.push(ch);
            match ch {
                '"' => in_string = true,
                '{' | '[' => depth += 1,
                ':' => out.push(' '),
                ',' => newline(&mut out, depth),
                _ => {}
            }
        }
    }
    Ok(out)
}

fn transform(action: Action, input: &str) -> Result<String, &'static str> {
    static BREAKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\r\n]+[ \t]*").unwrap());
    static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+").unwrap());
    let text = match action {
        Action::Lower => input.to_lowercase(),
        Action::Upper => input.to_uppercase(),
        Action::SingleLine => BREAKS.replace_all(input, " ").trim().to_owned(),
        Action::Spaces => SPACES.replace_all(input.trim(), " ").into_owned(),
        Action::Json => pretty_json(input)?,
        Action::CleanLink => clean_link(input.trim()),
        Action::Names => input
            .split('\n')
            .map(|path| path.rsplit(['\\', '/']).next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\r\n"),
        Action::Paths => input.replace('\n', "\r\n"),
        Action::TextFile => input.to_owned(),
        _ => return Err(FAILED),
    };
    Ok(text)
}

/// TextFile returns the text for the preview. Only after confirmation should
/// the caller create a temporary UTF-8 transfer and inherit its privacy flag.
pub fn apply(action: Action, source: &Clip, ocr: &str) -> Result<Clip, &'static str> {
    use Action::*;
    let result = match action {
        Qr | Image | Half | Jpeg | Scan | Base64 => images::transform(action, source)?,
        Ocr => Clip::from_text(ocr),
        _ => Clip::from_text(&transform(action, &source.preview_text())?),
    };
    Ok(result.inherit_privacy(source))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Format;

    #[test]
    fn tracking_fragments_and_escapes() {
        let url = "https://example.test/a%2Fb?utm_medium=social&id=3&fbclid=1&id=4#top";
        assert_eq!(clean_link(url), "https://example.test/a%2Fb?id=3&id=4#top");
        assert_eq!(
            clean_link("https://example.test/?GCLID=12#ok"),
            "https://example.test/#ok"
        );
        assert_eq!(
            clean_link("https://example.test/?%75tm_id=a&x=%20"),
            "https://example.test/?x=%20"
        );
        for unchanged in [
            "https://example.test/#?utm_source=abc",
            "ftp://test/?gclid=2",
            "https:///?fbclid=1",
        ] {
            assert_eq!(clean_link(unchanged), unchanged);
        }
    }

    #[test]
    fn json_preserves_keys_numbers_and_escapes() {
        let input = r#"{"id":1234567890123456789012,"id":2.3100,"a":[{},[],"a\" , ]"]}"#;
        let output = pretty_json(input).unwrap();
        assert!(output.contains("\n  \"id\": 1234567890123456789012,\n  \"id\": 2.3100,"));
        assert!(output.contains("\n    {},\n    [],\n"));
        assert!(output.contains(r#""a\" , ]""#));
        assert_eq!(pretty_json(&output).unwrap(), output);
        assert!(pretty_json("{bad: }").is_err());
        assert_eq!(
            pretty_json(&"😀".repeat(500001)),
            Err("This JSON is too large.")
        );
    }

    #[test]
    fn text_and_file_actions_are_private() {
        assert_eq!(transform(Action::SingleLine, "a\r\n   b").unwrap(), "a b");
        assert_eq!(transform(Action::Spaces, "  a \t b ").unwrap(), "a b");
        assert_eq!(transform(Action::Upper, "Été").unwrap(), "ÉTÉ");
        let files = "C:\\é\\foo.txt\nD:\\文\\bar.txt";
        assert_eq!(
            transform(Action::Names, files).unwrap(),
            "foo.txt\r\nbar.txt"
        );
        assert_eq!(transform(Action::Paths, files).unwrap().lines().count(), 2);
        let mut source = Clip::from_text("https://test.invalid?fbclid=123");
        source.parts.insert(Format::LocalOnly, vec![0; 4]);
        assert_eq!(available(&source, "")[0].0, Action::CleanLink);
        let output = apply(Action::CleanLink, &source, "").unwrap();
        assert_eq!(output.plain_text().as_deref(), Some("https://test.invalid"));
        assert!(output.parts.contains_key(&Format::LocalOnly));
    }
}
