use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Format {
    Text,
    Html,
    Rtf,
    Files,
    Png,
    Dib,
    DibV5,
    LocalOnly,
    Jpeg,
    Tiff,
    Gif,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub parts: BTreeMap<Format, Vec<u8>>,
    pub native: BTreeMap<String, Vec<u8>>,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: Uuid,
    pub payload_id: Option<Uuid>,
    pub title: String,
    pub kind: String,
    pub source: String,
    pub source_path: String,
    pub pin: Option<String>,
    pub pin_apps: String,
    pub is_template: bool,
    pub first: i64,
    pub last: i64,
    pub copies: i32,
    pub formats: BTreeMap<Format, String>,
    pub native_formats: BTreeMap<String, String>,
    pub thumbnail: Vec<u8>,
    pub recognized_text: Option<String>,
}
impl Entry {
    pub fn stored_id(&self) -> Uuid {
        self.payload_id.filter(|v| !v.is_nil()).unwrap_or(self.id)
    }
    pub fn can_edit(&self) -> bool {
        self.pin.is_some() || matches!(self.kind.as_str(), "Text" | "Rich text")
    }
}

pub const DEFAULT_IGNORED_FORMATS: &str = "Pasteboard generator type\r\ncom.agilebits.onepassword\r\ncom.typeit4me.clipping\r\nde.petermaurer.TransientPasteboardType\r\nnet.antelle.keeweb";

// Keep the on-disk identifiers independent of localized UI labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub limit: i32,
    pub retention_amount: i32,
    pub retention_unit: String,
    pub presentation_mode: bool,
    pub sort: String,
    pub search: String,
    pub paste_by_default: bool,
    pub paused: bool,
    pub ignored_apps: String,
    pub hotkey: i32,
    pub pins_at_bottom: bool,
    pub skip_text: bool,
    pub skip_images: bool,
    pub skip_files: bool,
    pub allowlist: bool,
    pub clear_on_quit: bool,
    pub clear_clipboard: bool,
    pub plain_by_default: bool,
    pub auto_update: bool,
    pub auto_preview: bool,
    pub notify_on_capture: bool,
    pub notify_on_selection: bool,
    pub play_feedback_sound: bool,
    pub hide_title: bool,
    pub hide_footer: bool,
    pub hide_symbols: bool,
    pub hide_type_icons: bool,
    pub hide_swatches: bool,
    pub show_app_icons: bool,
    pub hide_tray: bool,
    pub recent_in_tray: bool,
    pub skip_clear_prompt: bool,
    pub highlight: String,
    pub search_field: String,
    pub tray_icon: String,
    pub theme: String,
    pub image_height: Option<i32>,
    pub preview_width: Option<i32>,
    pub picker_width: Option<i32>,
    pub picker_height: Option<i32>,
    pub patterns: String,
    pub ignored_formats: String,
    pub screen: String,
    pub language: String,
    pub update_repository: String,
    pub position: i32,
    pub opening_modifiers: Option<i32>,
    pub delay: Option<i32>,
    pub last_x: Option<i32>,
    pub last_y: Option<i32>,
    pub pin_gesture: Option<String>,
    pub delete_gesture: Option<String>,
    pub preview_gesture: Option<String>,
    pub picker_gestures: BTreeMap<String, String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            limit: 200,
            retention_amount: 0,
            retention_unit: "Hours".into(),
            presentation_mode: false,
            sort: "LastCopied".into(),
            search: "Exact".into(),
            paste_by_default: false,
            paused: false,
            ignored_apps: String::new(),
            hotkey: 67,
            pins_at_bottom: false,
            skip_text: false,
            skip_images: false,
            skip_files: false,
            allowlist: false,
            clear_on_quit: false,
            clear_clipboard: false,
            plain_by_default: false,
            auto_update: false,
            auto_preview: true,
            notify_on_capture: false,
            notify_on_selection: false,
            play_feedback_sound: false,
            hide_title: false,
            hide_footer: false,
            hide_symbols: false,
            hide_type_icons: false,
            hide_swatches: false,
            show_app_icons: false,
            hide_tray: false,
            recent_in_tray: false,
            skip_clear_prompt: false,
            highlight: "Bold".into(),
            search_field: "Always".into(),
            tray_icon: "Maccy".into(),
            theme: "System".into(),
            image_height: None,
            preview_width: None,
            picker_width: None,
            picker_height: None,
            patterns: String::new(),
            ignored_formats: DEFAULT_IGNORED_FORMATS.into(),
            screen: String::new(),
            language: String::new(),
            update_repository: String::new(),
            position: 0,
            opening_modifiers: None,
            delay: Some(1500),
            last_x: None,
            last_y: None,
            pin_gesture: None,
            delete_gesture: None,
            preview_gesture: None,
            picker_gestures: BTreeMap::new(),
        }
    }
}
