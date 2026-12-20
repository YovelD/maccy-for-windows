//! Decoders for the clipboard's on-disk representations. Previewing a clip never
//! normalizes, strips or otherwise edits the bytes used for a subsequent paste.
use crate::model::{Clip, Format};
use std::sync::OnceLock;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar},
        System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

pub(super) fn characters(data: &[u8]) -> impl Iterator<Item = char> + '_ {
    let units = data
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes);
    char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
}

fn utf16(data: &[u8]) -> String {
    characters(data).collect()
}

fn ansi(data: &[u8]) -> String {
    if data.is_empty() {
        return String::new();
    }
    // DROPFILES with fWide == FALSE uses the *system* ANSI code page.
    unsafe {
        let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
        let count = MultiByteToWideChar(CP_ACP, flags, data, None);
        if count <= 0 {
            return String::new();
        }
        let mut units = vec![0; count as usize];
        let size = MultiByteToWideChar(CP_ACP, flags, data, Some(&mut units));
        String::from_utf16_lossy(&units[..size as usize])
    }
}

fn file_names(bytes: &[u8]) -> Option<String> {
    let header = bytes.get(..20)?;
    let offset = u32::from_le_bytes(header[..4].try_into().ok()?) as usize;
    if !(20..bytes.len()).contains(&offset) {
        return None;
    }
    let data = &bytes[offset..];
    let paths = if header[16..20] == [0; 4] {
        ansi(data)
    } else {
        utf16(data)
    };
    Some(
        paths
            .split("\0\0")
            .next()?
            .trim_end_matches('\0')
            .replace('\0', "\n"),
    )
}

fn rtf_text(bytes: &[u8]) -> Option<String> {
    // Let Windows' RichEdit parse the native RTF code page, Unicode escapes
    // and nested font tables. No automation, visible window or clipboard I/O.
    static LOADED: OnceLock<bool> = OnceLock::new();
    if !bytes.starts_with(br"{\rtf")
        || !*LOADED.get_or_init(|| unsafe {
            LoadLibraryExW(w!("msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).is_ok()
        })
    {
        return None;
    }
    let mut rtf = Vec::with_capacity(bytes.len() + 1);
    rtf.extend_from_slice(bytes);
    rtf.push(0);
    // EM_SETTEXTEX with ST_DEFAULT and CP_ACP reads NUL-terminated RTF data.
    let options = [0u32, CP_ACP];
    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("RICHEDIT50W"),
            None,
            WS_CHILD | WINDOW_STYLE(0x0004 /* ES_MULTILINE */),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .ok()?;
        struct Control(HWND);
        impl Drop for Control {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        let _owned = Control(hwnd);
        SendMessageW(
            hwnd,
            WM_USER + 53, /* EM_EXLIMITTEXT */
            None,
            Some(LPARAM(128 << 20)),
        );
        let result = SendMessageW(
            hwnd,
            WM_USER + 97,
            Some(WPARAM(options.as_ptr() as usize)),
            Some(LPARAM(rtf.as_ptr() as isize)),
        );
        let length = GetWindowTextLengthW(hwnd);
        if result.0 <= 0 || !(1..=128 << 20).contains(&length) {
            return None;
        }
        let mut output = vec![0u16; length as usize + 1];
        let read = GetWindowTextW(hwnd, &mut output);
        (read > 0).then(|| String::from_utf16_lossy(&output[..read as usize]))
    }
}

fn html_text(bytes: &[u8]) -> String {
    let source = String::from_utf8_lossy(bytes);
    let text = source.trim_end_matches('\0');
    let lower = text.to_ascii_lowercase();
    const BEGIN: &str = "<!--startfragment-->";
    const END: &str = "<!--endfragment-->";
    let mut rest = match (lower.find(BEGIN), lower.find(END)) {
        (Some(a), Some(b)) if a + BEGIN.len() <= b => &text[a + BEGIN.len()..b],
        _ => &text[text.find('<').unwrap_or(0)..],
    };
    let mut out = String::new();
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let Some(close) = rest.find('>') else { break };
        let tag = rest[1..close].trim().trim_end_matches('/').trim_end();
        if ["br", "/p", "/div"]
            .iter()
            .any(|name| tag.eq_ignore_ascii_case(name))
        {
            out.push_str("\r\n");
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    html_escape::decode_html_entities(&out).into_owned()
}

impl Clip {
    pub fn from_text(text: &str) -> Self {
        let mut clip = Self::default();
        let bytes = text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        clip.parts.insert(Format::Text, bytes);
        clip
    }

    pub fn from_file(path: &str) -> Self {
        let mut clip = Self::default();
        let mut data = vec![0u8; 20];
        data[0] = 20;
        data[16] = 1;
        data.extend(path.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes));
        clip.parts.insert(Format::Files, data);
        clip
    }

    pub fn inherit_privacy(mut self, source: &Self) -> Self {
        if source.parts.contains_key(&Format::LocalOnly) {
            self.parts.insert(Format::LocalOnly, vec![0; 4]);
        }
        self
    }

    pub fn has_image(&self) -> bool {
        self.parts.keys().any(|f| f.is_image())
    }

    pub fn kind(&self) -> &'static str {
        if self.parts.contains_key(&Format::Files) {
            "Files"
        } else if self.has_image() {
            "Image"
        } else if self.parts.contains_key(&Format::Rtf) || self.parts.contains_key(&Format::Html) {
            "Rich text"
        } else {
            "Text"
        }
    }

    pub fn plain_text(&self) -> Option<String> {
        let data = self.parts.get(&Format::Text)?;
        let mut text = utf16(data);
        text.truncate(text.trim_end_matches('\0').len());
        Some(text)
    }

    // Ignore file path previews for privacy filters. Mixed data can contain
    // sensitive text even when the displayed item is a file or an image.
    pub(super) fn rich_text(&self) -> Option<String> {
        self.parts
            .get(&Format::Rtf)
            .and_then(|b| rtf_text(b))
            .or_else(|| self.parts.get(&Format::Html).map(|b| html_text(b)))
    }

    pub fn preview_text(&self) -> String {
        if let Some(data) = self.parts.get(&Format::Files) {
            return file_names(data).unwrap_or_else(|| "Files".into());
        }
        self.plain_text()
            .or_else(|| self.rich_text())
            .unwrap_or_else(|| self.kind().into())
    }

    pub fn title(&self, special_symbols: bool) -> String {
        // Match the C# limit measured in UTF-16 code units, without bisecting
        // surrogate pairs. Avoid decoding the rest of a large plain-text clip.
        let preview = if !self.parts.contains_key(&Format::Files)
            && let Some(data) = self.parts.get(&Format::Text)
        {
            utf16(&data[..data.len().min(2002)])
        } else {
            self.preview_text()
        };
        let mut n = 0;
        let title: String = preview
            .trim_end_matches('\0')
            .chars()
            .take_while(|c| {
                n += c.len_utf16();
                n <= 1000
            })
            .filter(|&c| c != '\u{fffc}')
            .collect();
        if !special_symbols {
            return title.trim().to_owned();
        }
        let title = title
            .replace("\r\n", "⏎")
            .replace(['\r', '\n'], "⏎")
            .replace('\t', "⇥");
        let rest = title.trim_start_matches(' ');
        let middle = rest.trim_end_matches(' ');
        "·".repeat(title.len() - rest.len()) + middle + &"·".repeat(rest.len() - middle.len())
    }
}

impl Format {
    pub fn is_image(self) -> bool {
        matches!(
            self,
            Self::Png | Self::Jpeg | Self::Tiff | Self::Gif | Self::DibV5 | Self::Dib
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_and_surrogates() {
        assert_eq!(
            Clip::from_text("  foo\r\nbar\t ").title(true),
            "··foo⏎bar⇥·"
        );
        assert_eq!(Clip::from_text("  ").title(true), "··");
        assert_eq!(Clip::from_text("\t é\t ").title(false), "é");
        let long = "x".repeat(999);
        assert_eq!(Clip::from_text(&format!("{long}📋 next")).title(true), long);
        assert_eq!(
            Clip::from_text("Grüße 📋").plain_text().unwrap(),
            "Grüße 📋"
        );
    }

    #[test]
    fn rich_fragment_and_binary_preservation() {
        let mut clip = Clip::default();
        let input = b"Version:1.0\r\n<html><!--StartFragment--><b>A &amp; B</b><BR />C<!--EndFragment--></html>";
        clip.parts.insert(Format::Html, input.to_vec());
        assert_eq!(clip.title(true), "A & B⏎C");
        assert_eq!(clip.parts[&Format::Html], input);
        assert_eq!(clip.kind(), "Rich text");
        assert!(clip.plain_text().is_none());
    }

    #[test]
    fn native_rtf_preview() {
        let mut clip = Clip::default();
        clip.parts
            .insert(Format::Rtf, br"{\rtf1\ansi Hello \b world\b0 !}".to_vec());
        assert_eq!(clip.preview_text(), "Hello world!");
    }

    #[test]
    fn dropfiles_validates_offsets_and_stops_at_double_nul() {
        let mut clip = Clip::from_file("C:\\One.txt\0D:\\例.png");
        assert_eq!(clip.title(true), "C:\\One.txt⏎D:\\例.png");
        clip.parts.get_mut(&Format::Files).unwrap()[0] = 19;
        assert_eq!(clip.preview_text(), "Files");
        let mut bytes = vec![0; 20];
        bytes[0] = 20;
        bytes.extend_from_slice(b"file1\0file2\0\0padding");
        assert_eq!(file_names(&bytes).unwrap(), "file1\nfile2");
    }
}
