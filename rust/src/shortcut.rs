use crate::model::Preferences;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub const ACTIONS: [(&str, &str, &str); 13] = [
    ("Pin", "Pin / unpin", "Alt+P"),
    ("Delete", "Delete item", "Alt+Delete"),
    ("Preview", "Preview", "F2"),
    ("SmartPaste", "Smart Paste…", "Ctrl+K"),
    ("Edit", "Edit item or pin", "Ctrl+F2"),
    ("Mark", "Mark / unmark for stack", "Ctrl+Space"),
    ("MoveUp", "Move pin up", "Alt+Up"),
    ("MoveDown", "Move pin down", "Alt+Down"),
    ("ClearSearch", "Clear search", "Ctrl+U"),
    ("ClearUnpinned", "Clear unpinned…", "Ctrl+Shift+Delete"),
    ("ClearAll", "Clear all…", "Ctrl+Shift+Backspace"),
    ("Presentation", "Presentation mode", ""),
    ("Preferences", "Preferences…", "Ctrl+,"),
];

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord(pub u16, pub u32);
const SPECIAL: &[(u16, &str)] = &[
    (3, "Cancel"),
    (8, "Backspace"),
    (9, "Tab"),
    (12, "Clear"),
    (13, "Return"),
    (19, "Pause"),
    (20, "Capital"),
    (21, "KanaMode"),
    (23, "JunjaMode"),
    (24, "FinalMode"),
    (25, "HanjaMode"),
    (27, "Escape"),
    (28, "ImeConvert"),
    (29, "ImeNonConvert"),
    (30, "ImeAccept"),
    (31, "ImeModeChange"),
    (32, "Space"),
    (33, "PageUp"),
    (34, "Next"),
    (35, "End"),
    (36, "Home"),
    (37, "Left"),
    (38, "Up"),
    (39, "Right"),
    (40, "Down"),
    (41, "Select"),
    (42, "Print"),
    (43, "Execute"),
    (44, "Snapshot"),
    (45, "Insert"),
    (46, "Delete"),
    (47, "Help"),
    (93, "Apps"),
    (95, "Sleep"),
    (106, "Multiply"),
    (107, "Add"),
    (108, "Separator"),
    (109, "Subtract"),
    (110, "Decimal"),
    (111, "Divide"),
    (144, "NumLock"),
    (145, "Scroll"),
    (166, "BrowserBack"),
    (167, "BrowserForward"),
    (168, "BrowserRefresh"),
    (169, "BrowserStop"),
    (170, "BrowserSearch"),
    (171, "BrowserFavorites"),
    (172, "BrowserHome"),
    (173, "VolumeMute"),
    (174, "VolumeDown"),
    (175, "VolumeUp"),
    (176, "MediaNextTrack"),
    (177, "MediaPreviousTrack"),
    (178, "MediaStop"),
    (179, "MediaPlayPause"),
    (180, "LaunchMail"),
    (181, "SelectMedia"),
    (182, "LaunchApplication1"),
    (183, "LaunchApplication2"),
    (186, "Oem1"),
    (187, "OemPlus"),
    (188, ","),
    (189, "OemMinus"),
    (190, "OemPeriod"),
    (191, "OemQuestion"),
    (192, "Oem3"),
    (193, "AbntC1"),
    (194, "AbntC2"),
    (219, "OemOpenBrackets"),
    (220, "Oem5"),
    (221, "Oem6"),
    (222, "OemQuotes"),
    (223, "Oem8"),
    (226, "OemBackslash"),
    (229, "ImeProcessed"),
    (240, "OemAttn"),
    (241, "OemFinish"),
    (242, "OemCopy"),
    (243, "DbeSbcsChar"),
    (244, "OemEnlw"),
    (245, "OemBackTab"),
    (246, "DbeNoRoman"),
    (247, "DbeEnterWordRegisterMode"),
    (248, "DbeEnterImeConfigureMode"),
    (249, "EraseEof"),
    (250, "Play"),
    (251, "DbeNoCodeInput"),
    (252, "NoName"),
    (253, "Pa1"),
    (254, "OemClear"),
];
fn name(v: u16) -> String {
    match v {
        48..=57 | 65..=90 => (v as u8 as char).to_string(),
        112..=135 => format!("F{}", v - 111),
        96..=105 => format!("NumPad{}", v - 96),
        _ => SPECIAL
            .iter()
            .find(|p| p.0 == v)
            .map(|p| p.1.to_string())
            .unwrap_or_default(),
    }
}
impl std::fmt::Display for Chord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0 == 0 {
            return Ok(());
        }
        for (flag, label) in [(2, "Ctrl+"), (1, "Alt+"), (4, "Shift+"), (8, "Win+")] {
            if self.1 & flag != 0 {
                f.write_str(label)?
            }
        }
        f.write_str(&name(self.0))
    }
}
impl Chord {
    pub fn opening(p: &Preferences) -> Self {
        Self(p.hotkey as u16, p.opening_modifiers.unwrap_or(6) as u32)
    }
    pub fn reserved(self) -> bool {
        matches!(self.0, 9 | 13 | 27)
            || (self.1 == 2 && matches!(self.0, 65 | 67 | 78 | 80 | 86 | 88 | 89 | 90))
            || (matches!(self.1, 1 | 2) && (49..=57).contains(&self.0))
    }
    pub fn valid(self) -> bool {
        self.0 == 0 || (!name(self.0).is_empty() && (self.1 != 0 || (112..=135).contains(&self.0)))
    }
    pub fn parse(s: &str) -> Option<Self> {
        if s.is_empty() {
            return Some(Self::default());
        }
        let mut parts = s.split('+').map(str::trim);
        let last = parts.next_back()?.to_ascii_lowercase();
        let mut mods = 0;
        for part in parts {
            let flag = match part.to_ascii_lowercase().as_str() {
                "alt" => 1,
                "ctrl" => 2,
                "shift" | "maj" => 4,
                "win" => 8,
                _ => return None,
            };
            if mods & flag != 0 {
                return None;
            }
            mods |= flag;
        }
        let v = match last.as_str() {
            "oemcomma" => 188,
            "back" => 8,
            "enter" => 13,
            "capslock" => 20,
            "hangulmode" => 21,
            "kanjimode" => 25,
            "prior" => 33,
            "pagedown" => 34,
            "printscreen" => 44,
            "oemsemicolon" => 186,
            "oem2" => 191,
            "oemtilde" => 192,
            "oem4" => 219,
            "oempipe" => 220,
            "oemclosebrackets" => 221,
            "oem7" => 222,
            "oem102" => 226,
            "dbealphanumeric" => 240,
            "dbekatakana" => 241,
            "dbehiragana" => 242,
            "oemauto" => 243,
            "dbedbcschar" => 244,
            "dberoman" => 245,
            "attn" => 246,
            "crsel" => 247,
            "exsel" => 248,
            "dbeflushstring" => 249,
            "dbecodeinput" => 250,
            "zoom" => 251,
            "dbedeterminestring" => 252,
            "dbeenterdialogconversionmode" => 253,
            s if s.len() == 2 && s.starts_with('d') && s.as_bytes()[1].is_ascii_digit() => {
                s.as_bytes()[1] as u16
            }
            s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                s.as_bytes()[0].to_ascii_uppercase() as u16
            }
            s if s.starts_with('f') && s.len() > 1 && s.as_bytes()[1].is_ascii_digit() => {
                let f = s[1..].parse::<u16>().ok()?;
                if !(1..=24).contains(&f) || s.as_bytes()[1] == b'0' {
                    return None;
                }
                111 + f
            }
            s if s.starts_with("numpad") && s.len() == 7 && s.as_bytes()[6].is_ascii_digit() => {
                96 + u16::from(s.as_bytes()[6] - b'0')
            }
            s if !s.is_empty() => {
                SPECIAL
                    .iter()
                    .find(|(_, key)| key.eq_ignore_ascii_case(s))?
                    .0
            }
            _ => return None,
        };
        let c = Self(v, mods);
        c.valid().then_some(c)
    }
    pub fn current(v: u16) -> Self {
        let held = |k| unsafe { GetKeyState(k as i32) < 0 };
        Self(
            v,
            held(VK_MENU) as u32
                | ((held(VK_CONTROL) as u32) << 1)
                | ((held(VK_SHIFT) as u32) << 2)
                | (((held(VK_LWIN) || held(VK_RWIN)) as u32) << 3),
        )
    }
    pub fn matches_key(self, key: &str) -> bool {
        if self.1 & 3 == 0 || key.len() != 1 {
            return false;
        }
        let ch = key.as_bytes()[0];
        if ch.is_ascii_alphanumeric() {
            return self.0 == ch.to_ascii_uppercase() as u16;
        }
        let code = unsafe { VkKeyScanW(ch as u16) };
        let flags = ((code >> 8) & 7) as u32;
        let mods = (flags & 2) | ((flags & 4) >> 2) | ((flags & 1) << 2);
        code != -1 && self.0 == code as u16 & 255 && (self.1 == mods | 1 || self.1 == mods | 2)
    }
}
pub fn gesture(index: usize, p: &Preferences) -> Chord {
    let (id, _, default) = ACTIONS[index];
    let value = match index {
        0 => p.pin_gesture.as_ref(),
        1 => p.delete_gesture.as_ref(),
        2 => p.preview_gesture.as_ref(),
        _ => p.picker_gestures.get(id),
    };
    value
        .and_then(|v| Chord::parse(v))
        .unwrap_or_else(|| Chord::parse(default).unwrap())
}
pub fn pin_label(key: &str, p: &Preferences) -> String {
    if key.len() != 1 {
        return String::new();
    }
    let v = key.as_bytes()[0].to_ascii_uppercase();
    if !v.is_ascii_alphabetic() {
        return format!("Ctrl+{key}");
    }
    for flag in [2, 1] {
        let c = Chord(v as u16, flag);
        if !c.reserved()
            && c != Chord::opening(p)
            && !(0..ACTIONS.len()).any(|i| gesture(i, p) == c)
        {
            return c.to_string();
        }
    }
    String::new()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wpf_key_names_and_aliases() {
        // KeyInterop.VirtualKeyFromKey in the original .NET Framework app.
        for &(key, _) in SPECIAL {
            let chord = Chord(key, 2);
            assert_eq!(Chord::parse(&chord.to_string()), Some(chord));
        }
        for (alias, key) in [
            ("AbntC1", 193),
            ("AbntC2", 194),
            ("ImeProcessed", 229),
            ("Oem4", 219),
            ("Oem102", 226),
            ("Oem2", 191),
            ("DbeAlphanumeric", 240),
            ("DbeKatakana", 241),
            ("DbeHiragana", 242),
            ("OemAuto", 243),
            ("DbeDbcsChar", 244),
            ("DbeRoman", 245),
            ("Attn", 246),
            ("CrSel", 247),
            ("ExSel", 248),
            ("DbeFlushString", 249),
            ("DbeCodeInput", 250),
            ("Zoom", 251),
            ("DbeDetermineString", 252),
            ("DbeEnterDialogConversionMode", 253),
            ("MediaPreviousTrack", 177),
            ("MediaNextTrack", 176),
            ("MediaStop", 178),
            ("VolumeMute", 173),
        ] {
            assert_eq!(Chord::parse(&format!("Ctrl+{alias}")), Some(Chord(key, 2)));
        }
        for invalid in ["LineFeed", "DeadCharProcessed", "System", "LWin", "LeftAlt"] {
            assert!(Chord::parse(&format!("Ctrl+{invalid}")).is_none());
        }
    }
    #[test]
    fn chords() {
        let p = Preferences::default();
        for (i, (_, _, v)) in ACTIONS.iter().enumerate() {
            assert_eq!(gesture(i, &p).to_string(), *v)
        }
        assert_eq!(pin_label("k", &p), "Alt+K");
        assert_eq!(pin_label("n", &p), "Alt+N");
        assert_eq!(pin_label("[", &p), "Ctrl+[");
        assert!(Chord::parse("Ctrl+Ctrl+X").is_none());
        assert!(Chord::parse("G").is_none());
        assert!(Chord::parse("Ctrl+3").unwrap().reserved());
        assert_eq!(Chord::parse("Ctrl+Maj+C"), Some(Chord::opening(&p)));
        for key in [
            "Alt+MediaPlayPause",
            "Ctrl+BrowserBack",
            "Shift+NumPad9",
            "Ctrl+F24",
            "Alt+Oem8",
        ] {
            assert_eq!(Chord::parse(key).unwrap().to_string(), key);
        }
        assert!(Chord::parse("Ctrl+F25").is_none());
        assert!(Chord::parse("Ctrl+NumPad10").is_none());
    }
}
