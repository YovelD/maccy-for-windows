//! Shared search and capture expression handling. Keep ordinary expressions
//! on the linear engine. Lookarounds, backreferences and atomic groups can
//! use the bounded VM without loading a .NET runtime.
use regex::{Regex, RegexBuilder, RegexSet, RegexSetBuilder};
use std::{
    cell::RefCell,
    ops::Range,
    time::{Duration, Instant},
};

const COMPILED_BYTES: usize = 2 * 1024 * 1024;
const MAX_EXPRESSION: usize = 16 * 1024;
const MAX_RULES_BYTES: usize = 64 * 1024;
const MAX_EXTENDED_RULES: usize = 32;
const MAX_VM_INPUT: usize = 64 * 1024;

pub(crate) fn literal(text: &str) -> Option<Regex> {
    RegexBuilder::new(&regex::escape(text))
        .case_insensitive(true)
        .size_limit(COMPILED_BYTES)
        .dfa_size_limit(COMPILED_BYTES)
        .build()
        .ok()
}

// Normalize differences for the legacy DataContract's .NET expressions.
// Retain the original string in Preferences. Never silently reinterpret a
// balancing group as a group whose name happens to contain a minus sign.
fn normalize(source: &str) -> Option<String> {
    if source.len() > MAX_EXPRESSION {
        return None;
    }
    let mut result = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    let mut classes = 0usize;
    let mut multiline = false;
    let mut modes = Vec::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                'Z' if classes == 0 => result.push_str(r"(?=\n?\z)"),
                'g' => return None, // recursive subroutine calls aren't .NET patterns
                escaped => {
                    result.push('\\');
                    result.push(escaped);
                }
            },
            '[' => {
                classes += 1;
                result.push(c);
            }
            ']' if classes != 0 => {
                classes -= 1;
                result.push(c);
            }
            '-' if classes != 0 && chars.peek() == Some(&'[') => {
                // .NET [a-z-[aeiou]] equals regex-syntax [a-z--[aeiou]].
                result.push_str("--");
            }
            // .NET treats && and ~~ as literals. Rust otherwise interprets
            // them as set operators, silently weakening exclusion rules.
            '&' if classes != 0 => result.push_str(r"\x26"),
            '~' if classes != 0 => result.push_str(r"\x7e"),
            _ if classes != 0 => result.push(c),
            '(' => {
                result.push(c);
                modes.push(multiline);
                if chars.peek() != Some(&'?') {
                    continue;
                }
                chars.next();
                result.push('?');
                match chars.peek().copied()? {
                    '<' | '\'' => {
                        let start = chars.next()?;
                        result.push(start);
                        if start == '<' && matches!(chars.peek(), Some('=' | '!')) {
                            continue; // lookbehind
                        }
                        let end = if start == '<' { '>' } else { '\'' };
                        loop {
                            let name_char = chars.next()?;
                            if name_char == '-' {
                                return None;
                            }
                            result.push(name_char);
                            if name_char == end {
                                break;
                            }
                        }
                    }
                    'i' | 's' | 'm' | 'x' | '-' => {
                        let mut enabled = true;
                        while let Some(&flag) = chars.peek() {
                            match flag {
                                'i' | 's' | 'x' => {}
                                'm' => multiline = enabled,
                                '-' => enabled = false,
                                ')' => {
                                    // An unscoped flag affects the enclosing group.
                                    modes.pop();
                                    result.push(chars.next()?);
                                    break;
                                }
                                _ => break,
                            }
                            result.push(chars.next()?);
                        }
                    }
                    'P' if chars.clone().nth(1) == Some('>') => return None,
                    _ => {}
                }
            }
            ')' => {
                multiline = modes.pop()?;
                result.push(c);
            }
            '$' if !multiline => {
                // In .NET, $ may precede the final LF. A terminal anchor can
                // stay linear without changing any captured group. For an
                // internal assertion, keep the match position unchanged.
                if chars.peek().is_none() {
                    result.push_str(r"\n?\z");
                } else {
                    result.push_str(r"(?=\n?\z)");
                }
            }
            _ => result.push(c),
        }
    }
    Some(result)
}

fn extended(source: &str, attempts: usize) -> Option<fancy_regex::Regex> {
    fancy_regex::RegexBuilder::new(source)
        .backtrack_limit(attempts)
        .max_prog_size(16_384)
        .delegate_size_limit(COMPILED_BYTES)
        .delegate_dfa_size_limit(COMPILED_BYTES)
        .delegate_dfa_skip_cache_capacity_check(false)
        .build()
        .ok()
}

pub(crate) enum Pattern {
    Linear(Regex),
    Extended(Box<fancy_regex::Regex>),
}

impl Pattern {
    pub fn new(source: &str) -> Option<Self> {
        let normalized = normalize(source)?;
        match RegexBuilder::new(&normalized)
            .size_limit(COMPILED_BYTES)
            .dfa_size_limit(COMPILED_BYTES)
            .build()
        {
            Ok(re) => Some(Self::Linear(re)),
            Err(regex::Error::Syntax(_)) => {
                Some(Self::Extended(Box::new(extended(&normalized, 20_000)?)))
            }
            Err(_) => None,
        }
    }

    pub fn is_match(&self, text: &str) -> Option<bool> {
        match self {
            Self::Linear(re) => Some(re.is_match(text)),
            Self::Extended(re) if text.len() <= MAX_VM_INPUT => re.is_match(text).ok(),
            Self::Extended(_) => None,
        }
    }

    pub fn find(&self, text: &str) -> Option<Range<usize>> {
        match self {
            Self::Linear(re) => Some(re.find(text)?.range()),
            Self::Extended(re) if text.len() <= MAX_VM_INPUT => Some(re.find(text).ok()??.range()),
            Self::Extended(_) => None,
        }
    }
}

pub(crate) struct Exclusions {
    ordinary: RegexSet,
    advanced: Vec<fancy_regex::Regex>,
}

impl Exclusions {
    fn compile(value: &str) -> Option<Self> {
        if value.len() > MAX_RULES_BYTES {
            return None;
        }
        let lines = value
            .split(['\n', '\r'])
            .filter(|s| !s.trim().is_empty())
            .map(normalize)
            .collect::<Option<Vec<_>>>()?;
        let set = |patterns: &[String]| {
            RegexSetBuilder::new(patterns)
                .size_limit(COMPILED_BYTES)
                .dfa_size_limit(COMPILED_BYTES)
                .build()
        };
        // Most lists fit in one automaton and need just one pass per clip.
        let mut advanced = Vec::new();
        let ordinary = match set(&lines) {
            Ok(set) => set,
            Err(regex::Error::Syntax(_)) => {
                let mut simple = Vec::new();
                for source in lines {
                    match RegexBuilder::new(&source)
                        .size_limit(COMPILED_BYTES)
                        .build()
                    {
                        Ok(_) => simple.push(source),
                        Err(regex::Error::Syntax(_)) if advanced.len() < MAX_EXTENDED_RULES => {
                            advanced.push(extended(&source, 100_000)?);
                        }
                        Err(_) => return None,
                    }
                }
                set(&simple).ok()?
            }
            Err(_) => return None,
        };
        Some(Self { ordinary, advanced })
    }

    // An uncheckable copy must never pass a privacy rule. No partial matches
    // against a truncated prefix, including for very large clipboard data.
    pub fn excludes(&self, text: &str) -> bool {
        if !self.advanced.is_empty() && text.len() > MAX_VM_INPUT {
            return true;
        }
        let start = Instant::now();
        if self.ordinary.is_match(text) {
            return true;
        }
        for rule in &self.advanced {
            if !matches!(rule.is_match(text), Ok(false))
                || start.elapsed() > Duration::from_millis(100)
            {
                return true;
            }
        }
        false
    }
}

// Remember a single compiled rule list. Each new validation or capture
// replaces obsolete rules, and the cache never holds the input clipboard.
pub(crate) fn with_exclusions<T>(value: &str, run: impl FnOnce(Option<&Exclusions>) -> T) -> T {
    thread_local! {
        static RULES: RefCell<Option<(String, Option<Exclusions>)>> = const { RefCell::new(None) };
    }
    if value.len() > MAX_RULES_BYTES {
        return run(None);
    }
    RULES.with_borrow_mut(|cache| {
        if cache.as_ref().is_none_or(|(last, _)| last != value) {
            *cache = Some((value.to_owned(), Exclusions::compile(value)));
        }
        run(cache.as_ref().and_then(|(_, rules)| rules.as_ref()))
    })
}
