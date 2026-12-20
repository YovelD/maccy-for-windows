//! Windows interface labels and local OCR language detection.
use std::{
    borrow::Cow,
    collections::HashMap,
    mem::size_of,
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};
use windows::{Win32::Globalization::*, core::PCWSTR};

type Labels = HashMap<&'static str, Cow<'static, str>>;

struct Catalog {
    code: &'static str,
    source: &'static str,
    labels: OnceLock<Labels>,
}

impl Catalog {
    // Strings are borrowed from the executable's read-only data. Only build
    // an index when this language is selected.
    fn labels(&self) -> &Labels {
        self.labels.get_or_init(|| {
            self.source
                .trim_start_matches('\u{feff}')
                .lines()
                .filter_map(|line| {
                    let (key, value) = line
                        .trim()
                        .strip_prefix('"')?
                        .strip_suffix("\";")?
                        .split_once("\" = \"")?;
                    let value = if value.contains('\\') {
                        Cow::Owned(value.replace("\\\"", "\"").replace("\\n", "\n"))
                    } else {
                        Cow::Borrowed(value)
                    };
                    Some((key, value))
                })
                .collect()
        })
    }

    fn lookup<'a>(&'a self, key: &'a str) -> &'a str {
        self.labels().get(key).map(|s| s.as_ref()).unwrap_or(key)
    }
}

macro_rules! locales {
    ($($code:literal),+ $(,)?) => {
        [$(Catalog {
            code: $code,
            source: include_str!(concat!("../../Translations/", $code, ".lproj/Windows.strings")),
            labels: OnceLock::new(),
        }),+]
    };
}

static CATALOGS: [Catalog; 43] = locales![
    "en", "fr", "ar", "be", "bn", "bs", "ca", "ckb", "cs", "de", "el", "eo", "es", "fa", "fi",
    "he", "hi", "hr", "hu", "id", "it", "ja", "km", "ko", "lt", "lv", "nb", "nl", "pl", "pt-BR",
    "pt", "ro", "ru", "sl", "sv", "ta", "th", "tr", "uk", "uz", "vi", "zh-Hans", "zh-Hant",
];
static LANGUAGE: AtomicUsize = AtomicUsize::new(0);

fn resolve(code: &str) -> usize {
    fn index(code: &str) -> Option<usize> {
        CATALOGS
            .iter()
            .position(|c| c.code.eq_ignore_ascii_case(code))
    }
    let mut tag = code;
    loop {
        if let Some(i) = index(tag) {
            return i;
        }
        let Some((parent, _)) = tag.rsplit_once('-') else {
            break;
        };
        tag = parent;
    }
    // Windows returns language-region names (e.g. zh-TW) for the UI LANGID.
    // The .strings catalogs identify Chinese by script.
    if tag.eq_ignore_ascii_case("zh") {
        let traditional = code.split('-').any(|p| {
            ["tw", "hk", "mo", "hant"]
                .iter()
                .any(|a| p.eq_ignore_ascii_case(a))
        });
        return index(if traditional { "zh-Hant" } else { "zh-Hans" }).unwrap_or(0);
    }
    0
}

pub fn set_language(code: Option<&str>) {
    let index = code
        .filter(|s| !s.is_empty())
        .map(resolve)
        .unwrap_or_else(|| {
            let mut name = [0; 85];
            // SAFETY: LCIDToLocaleName writes at most name.len() UTF-16 units.
            let n =
                unsafe { LCIDToLocaleName(GetUserDefaultUILanguage().into(), Some(&mut name), 0) };
            resolve(&String::from_utf16_lossy(
                &name[..n.saturating_sub(1).max(0) as usize],
            ))
        });
    LANGUAGE.store(index, Ordering::Relaxed);
}

pub fn t(key: &str) -> &str {
    CATALOGS[LANGUAGE.load(Ordering::Relaxed)].lookup(key)
}

pub fn rtl() -> bool {
    matches!(
        CATALOGS[LANGUAGE.load(Ordering::Relaxed)].code,
        "ar" | "ckb" | "fa" | "he"
    )
}

pub fn languages() -> Vec<(&'static str, String)> {
    let mut list = CATALOGS
        .iter()
        .map(|catalog| {
            let code = catalog.code;
            let wide: Vec<u16> = code.encode_utf16().chain([0]).collect();
            let mut buffer = [0u16; 256];
            // SAFETY: wide is NUL-terminated and the output is a bounded slice.
            let n = unsafe {
                GetLocaleInfoEx(
                    PCWSTR(wide.as_ptr()),
                    LOCALE_SNATIVEDISPLAYNAME,
                    Some(&mut buffer),
                )
            };
            let name = if n > 1 {
                String::from_utf16_lossy(&buffer[..n as usize - 1])
            } else {
                code.to_owned()
            };
            (code, name)
        })
        .collect::<Vec<_>>();
    list[2..].sort_by(|a, b| a.1.cmp(&b.1));
    list
}

/// Ask the offline Windows ELS language detector for its best candidate.
/// The service and result buffers are owned by ELS, so copy the tag before
/// releasing both buffers, including on an empty or malformed result.
pub fn detect(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    let input: Vec<u16> = text.encode_utf16().collect();
    let mut id = ELS_GUID_LANGUAGE_DETECTION;
    let options = MAPPING_ENUM_OPTIONS {
        Size: size_of::<MAPPING_ENUM_OPTIONS>(),
        pGuid: &mut id,
        _bitfield: OFFLINE_SERVICES,
        ..Default::default()
    };
    let mut services = null_mut();
    let mut count = 0;
    let mut bag = MAPPING_PROPERTY_BAG {
        Size: size_of::<MAPPING_PROPERTY_BAG>(),
        ..Default::default()
    };
    // SAFETY: the options, service GUID, normalized text and property bag
    // stay live for the complete synchronous ELS call. The output ranges
    // are read only after success and before MappingFreePropertyBag.
    unsafe {
        let n = NormalizeString(NormalizationC, &input, None);
        if n <= 0 {
            return None;
        }
        let mut normalized = vec![0; n as usize];
        let n = NormalizeString(NormalizationC, &input, Some(&mut normalized));
        if n <= 0 {
            return None;
        }
        MappingGetServices(Some(&options), &mut services, &mut count).ok()?;
        if services.is_null() {
            return None;
        }
        let mut result = None;
        if count > 0
            && MappingRecognizeText(services, &normalized[..n as usize], 0, None, &mut bag).is_ok()
        {
            if bag.dwRangesCount > 0
                && let Some(range) = bag.prgResultRanges.as_ref()
                && range.dwDataSize >= 2
                && !range.pData.is_null()
            {
                let units = std::slice::from_raw_parts(
                    range.pData.cast::<u16>(),
                    range.dwDataSize as usize / 2,
                );
                if let Some(tag) = units.split(|&v| v == 0).next().filter(|s| !s.is_empty()) {
                    result = String::from_utf16(tag).ok();
                }
            }
            let _ = MappingFreePropertyBag(&bag);
        }
        let _ = MappingFreeServices(services);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_windows_labels_and_format_tokens_survive() {
        let tokens = regex::Regex::new(r"\{[^}]+\}").unwrap();
        let placeholders = |s: &str| {
            let mut fields: Vec<_> = tokens.find_iter(s).map(|m| m.as_str().to_owned()).collect();
            fields.sort();
            fields
        };
        let english = CATALOGS[0].labels();
        assert_eq!(CATALOGS.len(), 43);
        assert!(english.len() >= 259);
        for catalog in &CATALOGS {
            assert_eq!(catalog.labels().len(), english.len(), "{}", catalog.code);
            assert_eq!(
                catalog.labels().len(),
                catalog.source.lines().count(),
                "{}",
                catalog.code
            );
            for &key in english.keys() {
                let value = &catalog.labels()[key];
                assert!(!value.trim().is_empty(), "{} {key}", catalog.code);
                assert_eq!(catalog.lookup(key), value, "{} {key}", catalog.code);
                assert_eq!(
                    placeholders(value),
                    placeholders(key),
                    "{} {key}",
                    catalog.code
                );
            }
        }
        assert_eq!(CATALOGS[resolve("de-DE")].lookup("General"), "Allgemein");
        assert_eq!(CATALOGS[resolve("ZH-tw")].code, "zh-Hant");
        assert_eq!(CATALOGS[resolve("zh-CN")].code, "zh-Hans");
        assert_eq!(CATALOGS[resolve("pt-br")].code, "pt-BR");
        assert_eq!(CATALOGS[resolve("fr-CA")].code, "fr");
        assert_eq!(CATALOGS[resolve("missing")].code, "en");
        assert_eq!(languages().len(), CATALOGS.len());
    }

    #[test]
    fn offline_french_detection() {
        assert_eq!(detect("  "), None);
        let sample = "Le jardin est plein de fleurs et les oiseaux chantent dans les arbres.";
        assert!(detect(sample).is_some_and(|s| s.starts_with("fr")));
    }
}
