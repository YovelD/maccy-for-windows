//! Search a single group at a time. Pinned and recent groups can match different
//! phases of Mixed search. All returned ranges are UTF-8 byte ranges.
use crate::{
    model::Entry,
    patterns::{self, Pattern},
};
use regex::Regex;
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashMap,
    ops::Range,
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;

fn searchable(item: &Entry) -> Cow<'_, str> {
    match item.recognized_text.as_deref() {
        Some(ocr) if !ocr.is_empty() => Cow::Owned(format!("{}\n{ocr}", item.title)),
        _ => Cow::Borrowed(&item.title),
    }
}

// Keep the compiled expression across paint operations. Only the current
// query lives in this cache, never any history data.
#[derive(Default)]
struct Query {
    text: String,
    exact: Option<Option<Regex>>,
    regex: Option<Option<Pattern>>,
    fuzzy: Option<Fuzzy>,
}

impl Query {
    fn exact(&mut self) -> Option<&Regex> {
        self.exact
            .get_or_insert_with(|| patterns::literal(&self.text))
            .as_ref()
    }

    fn pattern(&mut self) -> Option<&Pattern> {
        self.regex
            .get_or_insert_with(|| Pattern::new(&self.text))
            .as_ref()
    }

    fn fuzzy(&mut self) -> &Fuzzy {
        self.fuzzy.get_or_insert_with(|| {
            let literal = self
                .exact
                .clone()
                .unwrap_or_else(|| patterns::literal(&self.text));
            Fuzzy::new(&self.text, literal)
        })
    }
}

fn with_query<T>(query: &str, run: impl FnOnce(&mut Query) -> T) -> T {
    thread_local! { static CACHE: RefCell<Query> = RefCell::default(); }
    CACHE.with_borrow_mut(|compiled| {
        if compiled.text != query {
            *compiled = Query {
                text: query.to_owned(),
                ..Default::default()
            };
        }
        run(compiled)
    })
}

pub fn filter(items: &[Entry], indices: &[usize], query: &str, mode: &str) -> (Vec<usize>, String) {
    with_query(query, |compiled| {
        if query.is_empty() {
            return (indices.to_vec(), mode.to_owned());
        }
        if matches!(mode, "Exact" | "Mixed") {
            let mut found = Vec::new();
            if let Some(re) = compiled.exact() {
                let spans_lines = query.contains('\n');
                found.extend(indices.iter().copied().filter(|&i| {
                    let item = &items[i];
                    // The title and OCR are separated by a newline. A single
                    // line literal cannot cross it, so avoid joining large OCR.
                    if spans_lines {
                        re.is_match(&searchable(item))
                    } else {
                        re.is_match(&item.title)
                            || item
                                .recognized_text
                                .as_deref()
                                .is_some_and(|s| re.is_match(s))
                    }
                }));
            }
            if !found.is_empty() || mode == "Exact" {
                return (found, "Exact".into());
            }
        }
        if matches!(mode, "Regex" | "Mixed") {
            let mut found = Vec::new();
            if let Some(re) = compiled.pattern() {
                let start = Instant::now();
                for &i in indices {
                    match re.is_match(&searchable(&items[i])) {
                        Some(true) => found.push(i),
                        Some(false) => {}
                        None => {
                            // Discard a partial group on a VM limit, as on
                            // RegexMatchTimeoutException in the C# filter.
                            found.clear();
                            break;
                        }
                    }
                    if matches!(re, Pattern::Extended(_))
                        && start.elapsed() > Duration::from_millis(100)
                    {
                        found.clear();
                        break;
                    }
                }
            }
            if !found.is_empty() || mode == "Regex" {
                return (found, "Regex".into());
            }
        }
        let pattern = compiled.fuzzy();
        let mut found = Vec::new();
        for &i in indices {
            let score = pattern.score(&searchable(&items[i]), None);
            if score < 1.0 {
                found.push((i, score));
            }
        }
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        (found.into_iter().map(|(i, _)| i).collect(), "Fuzzy".into())
    })
}

pub fn highlight(title: &str, query: &str, mode: &str) -> Vec<Range<usize>> {
    with_query(query, |compiled| {
        let mut ranges = Vec::new();
        if !query.is_empty() && !title.is_empty() {
            if mode == "Fuzzy" {
                compiled.fuzzy().score(title, Some(&mut ranges));
            } else {
                let found = if mode == "Regex" {
                    compiled.pattern().and_then(|re| re.find(title))
                } else {
                    compiled
                        .exact()
                        .and_then(|re| re.find(title))
                        .map(|m| m.range())
                };
                if let Some(mut range) = found
                    && !range.is_empty()
                {
                    // GDI measures and draws the runs separately. A combining
                    // mark or emoji joiner must stay with its base glyph.
                    if !title.is_ascii() {
                        for (start, g) in title.grapheme_indices(true) {
                            let end = start + g.len();
                            if start < range.start && range.start < end {
                                range.start = start;
                            }
                            if end >= range.end {
                                range.end = end;
                                break;
                            }
                        }
                    }
                    ranges.push(range);
                }
            }
        }
        ranges
    })
}

const MASK_BITS: usize = 64;
const WINDOW: usize = 71 + MASK_BITS;
const MAX_GRAPHEMES: usize = 5001;

/// Fuse 1.4 Bitap with location 0, distance 100 and threshold 0.7.
/// With this distance only the first 70 + pattern length symbols can
/// influence the score. Longer patterns still allow a full-string match.
struct Fuzzy {
    literal: Option<Regex>,
    length: usize,
    alphabet: HashMap<String, u64>,
    ascii: [u64; 128],
}

impl Fuzzy {
    fn new(query: &str, literal: Option<Regex>) -> Self {
        let length = query.graphemes(true).take(MASK_BITS + 1).count();
        let mut result = Self {
            literal,
            length,
            alphabet: HashMap::new(),
            ascii: [0; 128],
        };
        if length <= MASK_BITS {
            for (i, grapheme) in query.graphemes(true).enumerate() {
                let bit = 1u64 << (length - i - 1);
                if let [ch] = grapheme.as_bytes() {
                    result.ascii[ch.to_ascii_lowercase() as usize] |= bit;
                } else {
                    *result.alphabet.entry(grapheme.to_lowercase()).or_default() |= bit;
                }
            }
        }
        result
    }

    fn mask(&self, grapheme: &str) -> u64 {
        if let [ch] = grapheme.as_bytes() {
            self.ascii[ch.to_ascii_lowercase() as usize]
        } else if self.alphabet.is_empty() {
            0
        } else {
            self.alphabet
                .get(&grapheme.to_lowercase())
                .copied()
                .unwrap_or(0)
        }
    }

    fn score(&self, text: &str, mut ranges: Option<&mut Vec<Range<usize>>>) -> f64 {
        let len = self.length;
        if text.is_empty() || len == 0 {
            return 1.0;
        }
        if len > MASK_BITS {
            // Only a full match qualifies. Do not populate thousands of
            // offsets and masks which the long-pattern branch never reads.
            let text = if text.len() <= MAX_GRAPHEMES {
                text
            } else {
                text.grapheme_indices(true)
                    .nth(MAX_GRAPHEMES)
                    .map_or(text, |(end, _)| &text[..end])
            };
            if self
                .literal
                .as_ref()
                .and_then(|p| p.find(text))
                .is_some_and(|m| m.as_str() == text)
            {
                if let Some(out) = ranges {
                    out.push(0..text.len());
                }
                return 0.0;
            }
            return 1.0;
        }
        let full_scan = ranges.is_some();
        let mut offsets = Vec::new();
        let mut masks = [0u64; WINDOW];
        let mut count = 0;
        let mut end = 0;
        let limit = if full_scan { MAX_GRAPHEMES } else { 71 + len };
        for (i, (start, g)) in text.grapheme_indices(true).take(limit).enumerate() {
            if full_scan {
                offsets.push(start);
            }
            if let Some(mask) = masks.get_mut(i) {
                *mask = self.mask(g);
            }
            count += 1;
            end = start + g.len();
        }
        let text = &text[..end];
        if full_scan {
            offsets.push(end);
        }
        let mut hits = vec![false; if full_scan { count } else { 0 }];
        let mut threshold = 0.7_f64;
        if full_scan {
            if let Some(p) = &self.literal {
                for m in p.find_iter(text) {
                    if let Ok(i) = offsets.binary_search(&m.start())
                        && i + len <= count
                    {
                        threshold = threshold.min(i as f64 / 100.0);
                        hits[i..i + len].fill(true);
                    }
                }
            }
        } else {
            // Tighten the threshold before allowing errors, without allocating offsets.
            if let Some(i) = masks[..count].windows(len).position(|window| {
                window
                    .iter()
                    .enumerate()
                    .all(|(k, mask)| (mask & (1 << (len - 1 - k))) != 0)
            }) {
                threshold = threshold.min(i as f64 / 100.0);
                if i == 0 {
                    return 0.0;
                }
            }
        }

        let mut previous = [0u64; WINDOW + 1];
        let mut current = [0u64; WINDOW + 1];
        let high_bit = 1u64 << (len - 1);
        let mut score = 1.0;
        for errors in 0..len {
            let penalty = errors as f64 / len as f64;
            if penalty > threshold {
                break;
            }
            let distance = ((threshold - penalty) * 100.0 + 1e-10).floor() as usize;
            let finish = count.min(distance) + len;
            current[finish] = (1u64 << errors) - 1;
            for i in (0..finish).rev() {
                let mask = masks[i];
                if full_scan && mask != 0 {
                    hits[i] = true;
                }
                current[i] = ((current[i + 1] << 1) | 1) & mask;
                if errors > 0 {
                    current[i] |= ((previous[i + 1] | previous[i]) << 1) | 1 | previous[i + 1];
                }
                if current[i] & high_bit != 0 {
                    score = penalty + i as f64 / 100.0;
                    threshold = threshold.min(score);
                }
            }
            std::mem::swap(&mut previous, &mut current);
        }
        if score < 1.0
            && let Some(out) = ranges.as_mut()
        {
            let mut i = 0;
            while i < count {
                if !hits[i] {
                    i += 1;
                    continue;
                }
                let start = offsets[i];
                while i < count && hits[i] {
                    i += 1;
                }
                out.push(start..offsets[i]);
            }
        }
        score
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(titles: &[&str]) -> Vec<Entry> {
        titles
            .iter()
            .map(|&title| Entry {
                title: title.into(),
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn upstream_ranking_and_fallback() {
        let data = items(&["foo bar baz", "foo bar zaz", "xxx yyy zzz"]);
        let search = |q, m| filter(&data, &[0, 1, 2], q, m);
        assert_eq!(search("FOO", "Exact").0, [0, 1]);
        assert_eq!(search("^foo", "Mixed"), (vec![0, 1], "Regex".into()));
        assert!(search("[", "Regex").0.is_empty());
        assert_eq!(search("fbb", "Mixed"), (vec![0, 1], "Fuzzy".into()));
        assert_eq!(search("z", "Fuzzy").0, [1, 2, 0]);
        let long = "s".repeat(65);
        assert_eq!(
            filter(
                &items(&[&long, &format!("{long}!")]),
                &[0, 1],
                &long,
                "Fuzzy"
            )
            .0,
            [0]
        );
        assert_eq!(
            highlight("hello world", "w.r", "Regex"),
            std::slice::from_ref(&(6..9))
        );
        assert_eq!(highlight("window", "wndow", "Fuzzy"), [0..1, 2..6]);
    }

    #[test]
    fn groups_ocr_and_unicode() {
        let mut data = items(&["plain", "Image", "🎆été", "élève"]);
        data[1].recognized_text = Some("saffron lighthouse".into());
        assert_eq!(filter(&data, &[1, 2, 3], "SAFFRON", "Mixed").0, [1]);
        assert!(filter(&data, &[0], "saffron", "Exact").0.is_empty());
        assert_eq!(filter(&data, &[2, 3], "ÉTÉ", "Exact").0, [2]);
        assert_eq!(
            highlight("🎆été", "ÉTÉ", "Exact"),
            std::slice::from_ref(&(4..9))
        );
        assert_eq!(
            highlight("e\u{301}té", "e\u{301}", "Fuzzy"),
            std::slice::from_ref(&(0..3))
        );
        let wide = "日".repeat(64);
        assert_eq!(
            Fuzzy::new(&wide, patterns::literal(&wide)).score(&wide, None),
            0.0
        );
        assert_eq!(
            Fuzzy::new("x", patterns::literal("x")).score(&format!("{}x", "a".repeat(71)), None),
            1.0
        );
    }

    #[test]
    fn dotnet_assertions_references_and_group_fallback() {
        let data = items(&["clé=bleu;", "clé=rouge;", "été été", "été hiver"]);
        let expr = r"(?<=clé=)(?!rouge)\w+(?=;)";
        assert_eq!(
            filter(&data, &[0, 1, 2, 3], expr, "Mixed"),
            (vec![0], "Regex".into())
        );
        assert_eq!(
            highlight(&data[0].title, expr, "Regex"),
            std::slice::from_ref(&(5..9))
        );
        for expr in [
            r"^(\w+) \1$",
            r"^(?<word>\w+) \k<word>$",
            r"^(?'word'\w+) \k'word'$",
        ] {
            assert_eq!(filter(&data, &[0, 1, 2, 3], expr, "Regex").0, [2], "{expr}");
            assert_eq!(
                highlight(&data[2].title, expr, "Regex"),
                std::slice::from_ref(&(0..11))
            );
        }
        assert!(filter(&data, &[0], "(?=", "Regex").0.is_empty());
        assert!(highlight("abc", "(?=b)", "Regex").is_empty());
    }

    #[test]
    fn highlight_whole_graphemes_and_search_across_ocr_boundary() {
        assert_eq!(
            highlight("e\u{301}té", "e", "Exact"),
            std::slice::from_ref(&(0..3))
        );
        assert_eq!(
            highlight("e\u{301}té", "\u{301}", "Regex"),
            std::slice::from_ref(&(0..3))
        );
        let family = "👩‍👩‍👦";
        assert_eq!(
            highlight(family, "👦", "Exact"),
            std::slice::from_ref(&(0..family.len()))
        );
        let mut data = items(&["Img"]);
        data[0].recognized_text = Some("HELLO".into());
        assert_eq!(filter(&data, &[0], "G\nhe", "Exact").0, [0]);
        assert_eq!(filter(&data, &[0], "hello", "Exact").0, [0]);
    }
}
