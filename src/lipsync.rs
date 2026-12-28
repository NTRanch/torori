//! The viseme-timeline module (VTuber grill item 4, Part A):
//! a faithful Rust port of TalkingHead's `LipsyncEn`
//! (`modules/lipsync-en.mjs`, MIT, Mika Suominen) — per-first-letter
//! NRL Report 7948 letter-to-sound rule tables whose outputs are
//! already Oculus viseme codes (aa, E, I, O, U, PP, SS, TH, DD, FF,
//! kk, nn, RR + sil; the JS tables also emit CH, EE and OO, which
//! carry the default duration 1 exactly as in the JS).
//!
//! GAP-TS (named at build time): torori's only TTS lane is
//! Qwen3-TTS via `tools/qwen_driver.py`, and `DriverResult`
//! (`crate::voice`) carried NO word timestamps — the contract
//! TalkingHead's class needs (per-word real [start, duration] to
//! scale each word's relative timeline onto). The cure landed here
//! is the smallest timestamp surface: `DriverResult.word_times`
//! (optional, serde-default None, so old driver outputs still
//! parse) plus the `torori_lipsync_timeline` tool, which accepts
//! caller-supplied word times ("engine") or a total duration to
//! allocate proportionally ("estimated") — and refuses untimed
//! text by name rather than silently defaulting a timing.
//!
//! No regex crate: the JS compiles each rule's context to a RegExp
//! over a tiny op language (# . % & @ ^ + : and space = \b). The
//! rule table below was generated mechanically from the oracle
//! module — each entry carries the exact RegExp source the JS
//! constructor compiles — and this module hand-rolls a backtracking
//! matcher over the parsed pattern atoms (literals, char classes
//! with `+`/`*`, `(?:a|b|…)` alternations, `\b`). Matching is
//! unanchored, exactly like `String.match`.
//!
//! Output seam: an absolute timeline is emitted as a
//! `viseme-track/1` JSON track whose event `viseme` values are the
//! parameter ids AT THIS SEAM. The ARKit/Live2D parameter mapping
//! is item 5's VBridger seam, not this item.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{TororiError, TororiResult};

include!("lipsync_rules.rs");

/// One word's real timing, as a TTS engine with word timestamps
/// would report it (the TalkingHead contract). Also the optional
/// `DriverResult.word_times` element (GAP-TS cure).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordTime {
    pub word: String,
    pub start_ms: f64,
    pub duration_ms: f64,
}

/// A relative viseme timeline, in the JS shape: parallel vectors,
/// times/durations in relative units (1 = average viseme length).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisemeTimeline {
    pub visemes: Vec<String>,
    pub times: Vec<f64>,
    pub durations: Vec<f64>,
}

impl VisemeTimeline {
    /// Total relative length (end of the last viseme; 0 when empty).
    pub fn total(&self) -> f64 {
        match (self.times.last(), self.durations.last()) {
            (Some(t), Some(d)) => t + d,
            _ => 0.0,
        }
    }
}

/// One viseme placed on an absolute millisecond timeline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimedViseme {
    pub viseme: String,
    pub start_ms: f64,
    pub duration_ms: f64,
}

// ── Hand-rolled pattern matcher (the JS RegExp subset) ─────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quant {
    One,
    Plus,
    Star,
}

#[derive(Clone, Debug)]
enum Atom {
    Lit(char),
    Class(Vec<char>, Quant),
    Alt(Vec<Vec<Atom>>),
    Boundary,
}

/// Parse one compiled rule pattern (RegExp source) into atoms.
/// The pattern language is exactly what the JS constructor emits:
/// literal chars, `\b`, `[...]` classes with optional `+`/`*`, and
/// `(?:...)` alternation groups whose alternatives are literals or
/// a single class.
fn parse_pattern(pattern: &str) -> Vec<Atom> {
    let chars: Vec<char> = pattern.chars().collect();
    let (atoms, _) = parse_seq(&chars, 0, false);
    atoms
}

fn parse_seq(chars: &[char], mut i: usize, in_group: bool) -> (Vec<Atom>, usize) {
    let mut atoms = Vec::new();
    while i < chars.len() {
        match chars[i] {
            ')' | '|' if in_group => break,
            '\\' => {
                // The only escape the constructor emits is \b.
                if chars.get(i + 1) == Some(&'b') {
                    atoms.push(Atom::Boundary);
                    i += 2;
                } else {
                    atoms.push(Atom::Lit(chars[i]));
                    i += 1;
                }
            }
            '[' => {
                let mut set = Vec::new();
                i += 1;
                while i < chars.len() && chars[i] != ']' {
                    set.push(chars[i]);
                    i += 1;
                }
                i += 1; // ']'
                let quant = match chars.get(i) {
                    Some('+') => {
                        i += 1;
                        Quant::Plus
                    }
                    Some('*') => {
                        i += 1;
                        Quant::Star
                    }
                    _ => Quant::One,
                };
                atoms.push(Atom::Class(set, quant));
            }
            '(' => {
                // (?:alt|alt|...) — alternatives are atom sequences.
                i += 1;
                if chars.get(i) == Some(&'?') && chars.get(i + 1) == Some(&':') {
                    i += 2;
                }
                let mut alts = Vec::new();
                loop {
                    let (alt, ni) = parse_seq(chars, i, true);
                    alts.push(alt);
                    i = ni;
                    match chars.get(i) {
                        Some('|') => i += 1,
                        Some(')') => {
                            i += 1;
                            break;
                        }
                        _ => break,
                    }
                }
                atoms.push(Atom::Alt(alts));
            }
            c => {
                atoms.push(Atom::Lit(c));
                i += 1;
            }
        }
    }
    (atoms, i)
}

/// JS `\w` is exactly [A-Za-z0-9_]; `\b` is the transition test.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn at_boundary(text: &[char], pos: usize) -> bool {
    let before = pos > 0 && is_word_char(text[pos - 1]);
    let after = pos < text.len() && is_word_char(text[pos]);
    before != after
}

/// Backtracking existence match of `atoms` starting exactly at
/// `pos` (the match may end anywhere — RegExp semantics).
fn matches_from(atoms: &[Atom], text: &[char], pos: usize) -> bool {
    if atoms.is_empty() {
        return true;
    }
    match &atoms[0] {
        Atom::Lit(c) => {
            pos < text.len() && text[pos] == *c && matches_from(&atoms[1..], text, pos + 1)
        }
        Atom::Boundary => at_boundary(text, pos) && matches_from(&atoms[1..], text, pos),
        Atom::Class(set, quant) => {
            let mut run = 0;
            while pos + run < text.len() && set.contains(&text[pos + run]) {
                run += 1;
            }
            let min = match quant {
                Quant::One => {
                    return pos < text.len()
                        && set.contains(&text[pos])
                        && matches_from(&atoms[1..], text, pos + 1);
                }
                Quant::Plus => 1,
                Quant::Star => 0,
            };
            let mut k = run;
            loop {
                if k >= min && matches_from(&atoms[1..], text, pos + k) {
                    return true;
                }
                if k == min || k == 0 {
                    return false;
                }
                k -= 1;
            }
        }
        Atom::Alt(alts) => {
            for alt in alts {
                let mut combined = alt.clone();
                combined.extend_from_slice(&atoms[1..]);
                if matches_from(&combined, text, pos) {
                    return true;
                }
            }
            false
        }
    }
}

/// Unanchored search, like JS `String.match`.
fn pattern_matches(atoms: &[Atom], text: &[char]) -> bool {
    (0..=text.len()).any(|start| matches_from(atoms, text, start))
}

// ── The English processor ──────────────────────────────────────

struct CompiledRule {
    atoms: Vec<Atom>,
    move_by: usize,
    visemes: Vec<&'static str>,
}

fn compiled_rules() -> &'static Vec<(char, Vec<CompiledRule>)> {
    static RULES_COMPILED: OnceLock<Vec<(char, Vec<CompiledRule>)>> = OnceLock::new();
    RULES_COMPILED.get_or_init(|| {
        RULES
            .iter()
            .map(|(letter, rules)| {
                (
                    letter.chars().next().unwrap_or('?'),
                    rules
                        .iter()
                        .map(|(pattern, move_by, visemes)| CompiledRule {
                            atoms: parse_pattern(pattern),
                            move_by: *move_by,
                            visemes: visemes.to_vec(),
                        })
                        .collect(),
                )
            })
            .collect()
    })
}

fn rules_for(c: char) -> Option<&'static Vec<CompiledRule>> {
    compiled_rules()
        .iter()
        .find(|(letter, _)| *letter == c)
        .map(|(_, rules)| rules)
}

/// Viseme durations in relative units (JS `visemeDurations`;
/// a viseme absent here — CH, EE, OO — lasts 1, as in the JS).
fn viseme_duration(viseme: &str) -> f64 {
    match viseme {
        "aa" => 0.95,
        "E" => 0.90,
        "I" => 0.92,
        "O" => 0.96,
        "U" => 0.95,
        "PP" => 1.08,
        "SS" => 1.23,
        "TH" => 1.0,
        "DD" => 1.05,
        "FF" => 1.00,
        "kk" => 1.21,
        "nn" => 0.88,
        "RR" => 0.88,
        "sil" => 1.0,
        _ => 1.0,
    }
}

/// Pause lengths in relative units (JS `specialDurations`).
fn special_duration(c: char) -> f64 {
    match c {
        ' ' => 1.0,
        ',' => 3.0,
        '-' => 0.5,
        '\'' => 0.5,
        _ => 0.0,
    }
}

/// The English lip-sync processor: a faithful port of `LipsyncEn`.
pub struct LipsyncEn;

impl LipsyncEn {
    /// JS `wordsToVisemes`: convert text to Oculus visemes with
    /// relative times/durations. Characters with no rule set
    /// (spaces, punctuation, emoji, CJK, …) are skipped, adding
    /// their `specialDurations` pause (0 for most) — the JS
    /// behaviour, matched by the differential gate.
    pub fn words_to_visemes(&self, w: &str) -> VisemeTimeline {
        let upper: Vec<char> = w.chars().flat_map(char::to_uppercase).collect();
        // The JS iterates code points ([...o.words]) but builds
        // each test string with String.substring, whose indices
        // are UTF-16 code units. After an astral character the
        // two index spaces drift by one — a quirk of the oracle
        // that the differential gate pins, so the test string
        // below is built in code units exactly as the JS builds
        // it (lone surrogates become a placeholder char that no
        // literal or class can match and that is not a word char).
        let upper_units: Vec<u16> = upper.iter().collect::<String>().encode_utf16().collect();
        let mut out = VisemeTimeline {
            visemes: Vec::new(),
            times: Vec::new(),
            durations: Vec::new(),
        };
        let mut t = 0.0f64;
        let mut i = 0usize;
        while i < upper.len() {
            let c = upper[i];
            match rules_for(c) {
                Some(ruleset) => {
                    let mut matched = false;
                    for rule in ruleset {
                        // The JS test string: substring(0, i) +
                        // c.toLowerCase() + substring(i + 1), in
                        // UTF-16 code units (see above).
                        let mut test_units: Vec<u16> =
                            upper_units[..i.min(upper_units.len())].to_vec();
                        test_units.extend(c.to_lowercase().collect::<String>().encode_utf16());
                        test_units.extend_from_slice(
                            &upper_units[(i + 1).min(upper_units.len())..],
                        );
                        let test: Vec<char> = test_units
                            .iter()
                            .map(|&u| {
                                if (0xD800..0xE000).contains(&u) {
                                    '\u{E001}'
                                } else {
                                    char::from_u32(u32::from(u)).unwrap_or('\u{E001}')
                                }
                            })
                            .collect();
                        if pattern_matches(&rule.atoms, &test) {
                            matched = true;
                            for viseme in &rule.visemes {
                                if out.visemes.last().map(String::as_str) == Some(viseme) {
                                    // Duplicate-viseme merge: the
                                    // repeated viseme extends the
                                    // previous one by 0.7×.
                                    let d = 0.7 * viseme_duration(viseme);
                                    *out.durations.last_mut().unwrap() += d;
                                    t += d;
                                } else {
                                    let d = viseme_duration(viseme);
                                    out.visemes.push((*viseme).to_string());
                                    out.times.push(t);
                                    out.durations.push(d);
                                    t += d;
                                }
                            }
                            i += rule.move_by;
                            break;
                        }
                    }
                    if !matched {
                        // Unreachable with the shipped tables
                        // (every letter's last rule is an
                        // unconditional single-letter rule, and
                        // the test string always contains that
                        // letter). The JS would spin here; advance
                        // instead of hanging — named divergence,
                        // dead by construction.
                        i += 1;
                    }
                }
                None => {
                    i += 1;
                    t += special_duration(c);
                }
            }
        }
        out
    }

    /// JS `preProcessText`: symbols → words, numbers → words
    /// (decades, ordinals, mixed alphanumeric, plain), repeated
    /// characters collapsed to two, diacritics stripped.
    pub fn pre_process_text(&self, s: &str) -> String {
        pre_process_text(s)
    }
}

// ── Number-to-words (JS convert* family) ───────────────────────

const DIGITS: [&str; 10] = [
    "oh", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];
const ONES: [&str; 10] = [
    "", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const TEENS: [&str; 10] = [
    "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen",
    "eighteen", "nineteen",
];

fn decade_word(tens: i64) -> Option<&'static str> {
    match tens {
        20 => Some("twenties"),
        30 => Some("thirties"),
        40 => Some("forties"),
        50 => Some("fifties"),
        60 => Some("sixties"),
        70 => Some("seventies"),
        80 => Some("eighties"),
        90 => Some("nineties"),
        _ => None,
    }
}

fn ordinal_word(n: i64) -> Option<&'static str> {
    match n {
        1 => Some("first"),
        2 => Some("second"),
        3 => Some("third"),
        4 => Some("fourth"),
        5 => Some("fifth"),
        6 => Some("sixth"),
        7 => Some("seventh"),
        8 => Some("eighth"),
        9 => Some("ninth"),
        10 => Some("tenth"),
        11 => Some("eleventh"),
        12 => Some("twelfth"),
        13 => Some("thirteenth"),
        14 => Some("fourteenth"),
        15 => Some("fifteenth"),
        16 => Some("sixteenth"),
        17 => Some("seventeeth"),
        18 => Some("eighteenth"),
        19 => Some("nineteenth"),
        20 => Some("twentieth"),
        30 => Some("thirtieth"),
        40 => Some("fortieth"),
        50 => Some("fiftieth"),
        60 => Some("sixtieth"),
        70 => Some("seventieth"),
        80 => Some("eightieth"),
        90 => Some("ninetieth"),
        _ => None,
    }
}

/// JS `Number.prototype.toString` for the values this code meets:
/// integral values print without a fraction.
fn js_num_string(n: f64) -> String {
    if n == n.trunc() && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn convert_digit_by_digit(num: &str) -> String {
    let mut out = String::new();
    for c in num.chars() {
        if let Some(d) = c.to_digit(10) {
            out.push_str(DIGITS[d as usize]);
            out.push(' ');
        }
    }
    out.pop();
    out
}

fn convert_sets_of_two(num: &str) -> String {
    let first = &num[..2.min(num.len())];
    let rest = if num.len() > 2 { &num[2..4.min(num.len())] } else { "" };
    format!("{} {}", convert_tens_str(first), convert_tens_str(rest))
}

fn convert_millions(num: i64) -> String {
    if num >= 1_000_000 {
        format!(
            "{} million {}",
            convert_millions(num / 1_000_000),
            convert_thousands(num % 1_000_000)
        )
    } else {
        convert_thousands(num)
    }
}

fn convert_thousands(num: i64) -> String {
    if num >= 1000 {
        format!(
            "{} thousand {}",
            convert_hundreds(num / 1000),
            convert_hundreds(num % 1000)
        )
    } else {
        convert_hundreds(num)
    }
}

fn convert_hundreds(num: i64) -> String {
    if num > 99 {
        format!(
            "{} hundred {}",
            ONES[(num / 100) as usize],
            convert_tens_num(num % 100)
        )
    } else {
        convert_tens_num(num)
    }
}

fn convert_tens_num(num: i64) -> String {
    convert_tens_str(&num.to_string())
}

/// JS `convert_tens`, which accepts a number or a numeric string
/// (a leading zero reads as "oh …").
fn convert_tens_str(num: &str) -> String {
    let n: i64 = num.parse().unwrap_or(0);
    if n < 10 {
        let oh = n != 0 && num.starts_with('0');
        format!("{}{}", if oh { "oh " } else { "" }, ONES[n as usize])
    } else if n < 20 {
        TEENS[(n - 10) as usize].to_string()
    } else {
        format!("{} {}", TENS[(n / 10) as usize], ONES[(n % 10) as usize])
            .trim()
            .to_string()
    }
}

/// JS `convertNumberToWords(num, isNotSpecial)`. `num` is the
/// matched numeric string, sign included.
fn convert_number_to_words(num: &str, is_not_special: bool) -> String {
    if num == "0" {
        return "zero".to_string();
    }
    let n: f64 = num.parse().unwrap_or(0.0);
    if n < 0.0 {
        let abs = js_num_string(n.abs());
        return format!(
            " minus {}",
            convert_number_to_words(&abs, is_not_special).trim()
        );
    }
    if n != 0.0 && n.fract() != 0.0 {
        let s = js_num_string(n);
        let mut parts = s.split('.');
        let int_part = parts.next().unwrap_or("");
        let frac_part = parts.next().unwrap_or("");
        return format!(
            "{} point {}",
            convert_number_to_words(int_part, is_not_special).trim(),
            convert_digit_by_digit(frac_part).trim()
        );
    }
    if num.starts_with('0') {
        return convert_digit_by_digit(num).trim().to_string();
    }
    let ni = n as i64;
    if !is_not_special
        && ((ni < 1000 && ni > 99 && ni % 100 != 0) || (ni > 10000 && ni < 1_000_000))
    {
        // Area and zip codes read digit by digit.
        return convert_digit_by_digit(num).trim().to_string();
    }
    if !is_not_special && ((ni > 1000 && ni < 2000) || (ni > 2009 && ni < 3000)) {
        // Years read as two sets of two digits.
        if ni % 100 != 0 {
            return convert_sets_of_two(num).trim().to_string();
        }
        return format!("{} hundred", convert_tens_str(&num[..2]).trim());
    }
    convert_millions(ni).trim().to_string()
}

/// JS `convertDecade`.
fn convert_decade(decade: &str) -> String {
    let parsed = decade.parse::<i64>();
    let parses = parsed.is_ok();
    let num = parsed.unwrap_or(0);
    let is_short = parses && decade.len() == 2;
    let is_long = parses && decade.len() > 2 && num > 0 && num <= 3000;
    let thousands = if is_long && num % 1000 == 0 { num / 1000 } else { 0 };
    let hundreds = if is_long && thousands == 0 { num / 100 } else { 0 };
    let tens = if is_short || is_long {
        (num % 100) / 10 * 10
    } else {
        0
    };
    let mut s: Vec<String> = Vec::new();
    if thousands != 0 {
        s.push(convert_number_to_words(&thousands.to_string(), false).trim().to_string());
        s.push("thousands".to_string());
    } else {
        if hundreds != 0 {
            s.push(convert_number_to_words(&hundreds.to_string(), false).trim().to_string());
        }
        if tens != 0 {
            s.push(match decade_word(tens) {
                Some(w) => w.to_string(),
                None => format!(
                    "{}s",
                    convert_number_to_words(&tens.to_string(), false).trim()
                ),
            });
        } else if hundreds != 0 {
            s.push("hundreds".to_string());
        } else {
            s.push(decade.to_string());
        }
    }
    s.join(" ")
}

/// JS `convertOrdinal`.
fn convert_ordinal(num: i64) -> String {
    if let Some(w) = ordinal_word(num) {
        return w.to_string();
    }
    let hundreds = num / 100;
    let tens = (num % 100) / 10 * 10;
    let ones = num % 10;
    let mut s: Vec<String> = Vec::new();
    if hundreds != 0 {
        s.push(convert_number_to_words(&hundreds.to_string(), false).trim().to_string());
        if tens != 0 || ones != 0 {
            s.push("hundred".to_string());
        } else {
            s.push("hundredth".to_string());
        }
    }
    if tens != 0 {
        if ones != 0 {
            s.push(convert_number_to_words(&tens.to_string(), false).trim().to_string());
        } else if let Some(w) = ordinal_word(tens) {
            s.push(w.to_string());
        }
    }
    if ones != 0 {
        if let Some(w) = ordinal_word(ones) {
            s.push(w.to_string());
        }
    }
    s.join(" ")
}

// ── preProcessText helpers (hand-rolled JS regex replacements) ──

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// JS decades replacement: `\b(\d{2,4})[''']?\s?[sS](?=\s|[.,!?;:]|$)`.
fn replace_decades(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if is_digit(chars[i]) && (i == 0 || !is_word_char(chars[i - 1])) {
            let mut j = i;
            while j < chars.len() && is_digit(chars[j]) {
                j += 1;
            }
            let run = j - i;
            let mut replaced = false;
            if (2..=4).contains(&run) {
                let mut k = j;
                if k < chars.len() && matches!(chars[k], '\'' | '\u{2018}' | '\u{2019}') {
                    k += 1;
                }
                if k < chars.len() && chars[k].is_whitespace() {
                    k += 1;
                }
                if k < chars.len() && (chars[k] == 's' || chars[k] == 'S') {
                    let after = k + 1;
                    let look_ok = after >= chars.len()
                        || chars[after].is_whitespace()
                        || ".,!?;:".contains(chars[after]);
                    if look_ok {
                        let decade: String = chars[i..j].iter().collect();
                        let result = convert_decade(&decade);
                        if result != decade {
                            out.push_str(&result);
                            i = after;
                            replaced = true;
                        }
                    }
                }
            }
            if !replaced {
                out.extend(&chars[i..j]);
                i = j;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// JS ordinals replacement: `\b(\d+)\s*(st|nd|rd|th)(?=\s|[.,!?;:]|$)` (i).
fn replace_ordinals(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if is_digit(chars[i]) && (i == 0 || !is_word_char(chars[i - 1])) {
            let mut j = i;
            while j < chars.len() && is_digit(chars[j]) {
                j += 1;
            }
            let mut replaced = false;
            let mut k = j;
            while k < chars.len() && chars[k].is_whitespace() {
                k += 1;
            }
            if k + 2 <= chars.len() {
                let suffix: String = chars[k..k + 2].iter().collect::<String>().to_lowercase();
                if ["st", "nd", "rd", "th"].contains(&suffix.as_str()) {
                    let after = k + 2;
                    let look_ok = after >= chars.len()
                        || chars[after].is_whitespace()
                        || ".,!?;:".contains(chars[after]);
                    if look_ok {
                        let digits: String = chars[i..j].iter().collect();
                        if let Ok(num) = digits.parse::<i64>() {
                            out.push_str(&convert_ordinal(num));
                            i = after;
                            replaced = true;
                        }
                    }
                }
            }
            if !replaced {
                out.extend(&chars[i..j]);
                i = j;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Split text into maximal `\w` runs and the gaps between them,
/// applying `f` to each run (returning its replacement).
fn map_word_runs(text: &str, f: impl Fn(&str) -> String) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if is_word_char(chars[i]) {
            let mut j = i;
            while j < chars.len() && is_word_char(chars[j]) {
                j += 1;
            }
            let run: String = chars[i..j].iter().collect();
            out.push_str(&f(&run));
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// JS mixed-alphanumeric replacement (a):
/// `\b(\w*?)(\d+)([A-Za-z]+)\b` → `${prefix}${number} ${letters}`.
/// Within one word run the decomposition is unique: the trailing
/// letter run is the letters group, the digit run before it is the
/// number, and everything before that is the lazy prefix.
fn replace_mixed_a(text: &str) -> String {
    map_word_runs(text, |run| {
        let chars: Vec<char> = run.chars().collect();
        let mut s = chars.len();
        while s > 0 && chars[s - 1].is_ascii_alphabetic() {
            s -= 1;
        }
        if s == chars.len() || s == 0 {
            return run.to_string();
        }
        let mut d = s;
        while d > 0 && is_digit(chars[d - 1]) {
            d -= 1;
        }
        if d == s {
            return run.to_string();
        }
        let prefix: String = chars[..d].iter().collect();
        let digits: String = chars[d..s].iter().collect();
        let letters: String = chars[s..].iter().collect();
        format!(
            "{}{} {}",
            prefix,
            convert_number_to_words(&digits, false),
            letters
        )
    })
}

/// JS mixed-alphanumeric replacement (b):
/// `\b([A-Za-z]+)(\d+)(\w*?)\b` → `${letters} ${number}${suffix}`.
fn replace_mixed_b(text: &str) -> String {
    map_word_runs(text, |run| {
        let chars: Vec<char> = run.chars().collect();
        let mut l = 0;
        while l < chars.len() && chars[l].is_ascii_alphabetic() {
            l += 1;
        }
        if l == 0 {
            return run.to_string();
        }
        let mut d = l;
        while d < chars.len() && is_digit(chars[d]) {
            d += 1;
        }
        if d == l {
            return run.to_string();
        }
        let letters: String = chars[..l].iter().collect();
        let digits: String = chars[l..d].iter().collect();
        let suffix: String = chars[d..].iter().collect();
        format!(
            "{} {}{}",
            letters,
            convert_number_to_words(&digits, false),
            suffix
        )
    })
}

/// Match the JS number body `\d{1,3}(?:,\d{3})+|\d+` plus the
/// optional `(\.\d+)?` at `p`. Returns (end, has_decimal, has_comma).
fn match_number_body(chars: &[char], p: usize) -> Option<(usize, bool, bool)> {
    let mut avail = 0;
    while p + avail < chars.len() && is_digit(chars[p + avail]) {
        avail += 1;
    }
    if avail == 0 {
        return None;
    }
    // Comma form first (alternation order), \d{1,3} greedy then
    // backtracking, exactly as the JS regex tries it.
    for first_len in (1..=3.min(avail)).rev() {
        let mut q = p + first_len;
        if q >= chars.len() || chars[q] != ',' {
            continue;
        }
        let mut groups = 0;
        while q < chars.len()
            && chars[q] == ','
            && q + 3 < chars.len()
            && is_digit(chars[q + 1])
            && is_digit(chars[q + 2])
            && is_digit(chars[q + 3])
        {
            q += 4;
            groups += 1;
        }
        if groups >= 1 {
            let (end, dec) = match_decimal(chars, q);
            return Some((end, dec, true));
        }
    }
    let (end, dec) = match_decimal(chars, p + avail);
    Some((end, dec, false))
}

fn match_decimal(chars: &[char], q: usize) -> (usize, bool) {
    if q < chars.len()
        && chars[q] == '.'
        && q + 1 < chars.len()
        && is_digit(chars[q + 1])
    {
        let mut e = q + 1;
        while e < chars.len() && is_digit(chars[e]) {
            e += 1;
        }
        (e, true)
    } else {
        (q, false)
    }
}

/// JS remaining-numbers replacement:
/// `-?(?:\d{1,3}(?:,\d{3})+|\d+)(\.\d+)?` (global).
fn replace_numbers(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let body_at = if chars[i] == '-' { i + 1 } else { i };
        if body_at < chars.len() && is_digit(chars[body_at]) {
            if let Some((end, has_decimal, _)) = match_number_body(&chars, body_at) {
                let matched: String = chars[i..end].iter().collect();
                let mut s = matched.clone();
                let mut is_not_special = false;
                if s.contains(',') {
                    s = s.replace(',', "");
                    is_not_special = true;
                }
                if has_decimal {
                    is_not_special = true;
                }
                out.push_str(&convert_number_to_words(&s, is_not_special));
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Strip one Latin diacritic: the base letter for a precomposed
/// character whose NFD form is base + combining mark, else None.
/// (Combining marks U+0300–U+036F themselves are dropped by the
/// caller, which covers already-decomposed input.)
fn diacritic_base(c: char) -> Option<char> {
    Some(match c {
        '\u{00C0}'..='\u{00C5}' => 'A',
        '\u{00C8}'..='\u{00CB}' => 'E',
        '\u{00CC}'..='\u{00CF}' => 'I',
        '\u{00D2}'..='\u{00D6}' => 'O',
        '\u{00D9}'..='\u{00DC}' => 'U',
        '\u{00DD}' => 'Y',
        '\u{00D1}' => 'N',
        '\u{00C7}' => 'C',
        '\u{00E0}'..='\u{00E5}' => 'a',
        '\u{00E8}'..='\u{00EB}' => 'e',
        '\u{00EC}'..='\u{00EF}' => 'i',
        '\u{00F2}'..='\u{00F6}' => 'o',
        '\u{00F9}'..='\u{00FC}' => 'u',
        '\u{00FD}' | '\u{00FF}' => 'y',
        '\u{00F1}' => 'n',
        '\u{00E7}' => 'c',
        '\u{0100}' | '\u{0102}' | '\u{0104}' => 'A',
        '\u{0101}' | '\u{0103}' | '\u{0105}' => 'a',
        '\u{0106}' | '\u{0108}' | '\u{010A}' | '\u{010C}' => 'C',
        '\u{0107}' | '\u{0109}' | '\u{010B}' | '\u{010D}' => 'c',
        '\u{010E}' => 'D',
        '\u{010F}' => 'd',
        '\u{0112}' | '\u{0116}' | '\u{0118}' | '\u{011A}' => 'E',
        '\u{0113}' | '\u{0117}' | '\u{0119}' | '\u{011B}' => 'e',
        '\u{011C}' | '\u{011E}' | '\u{0120}' | '\u{0122}' => 'G',
        '\u{011D}' | '\u{011F}' | '\u{0121}' | '\u{0123}' => 'g',
        '\u{0124}' => 'H',
        '\u{0125}' => 'h',
        '\u{0128}' | '\u{012A}' | '\u{012C}' | '\u{012E}' => 'I',
        '\u{0129}' | '\u{012B}' | '\u{012D}' | '\u{012F}' => 'i',
        '\u{0130}' => 'I',
        '\u{0134}' => 'J',
        '\u{0135}' => 'j',
        '\u{0136}' => 'K',
        '\u{0137}' => 'k',
        '\u{0139}' | '\u{013B}' | '\u{013D}' | '\u{013F}' => 'L',
        '\u{013A}' | '\u{013C}' | '\u{013E}' | '\u{0140}' => 'l',
        '\u{0143}' | '\u{0145}' | '\u{0147}' => 'N',
        '\u{0144}' | '\u{0146}' | '\u{0148}' => 'n',
        '\u{014C}' | '\u{0150}' => 'O',
        '\u{014D}' | '\u{0151}' => 'o',
        '\u{0154}' | '\u{0156}' | '\u{0158}' => 'R',
        '\u{0155}' | '\u{0157}' | '\u{0159}' => 'r',
        '\u{015A}' | '\u{015C}' | '\u{015E}' | '\u{0160}' => 'S',
        '\u{015B}' | '\u{015D}' | '\u{015F}' | '\u{0161}' => 's',
        '\u{0162}' | '\u{0164}' => 'T',
        '\u{0163}' | '\u{0165}' => 't',
        '\u{0168}' | '\u{016A}' | '\u{016C}' | '\u{016E}' | '\u{0170}' | '\u{0172}' => 'U',
        '\u{0169}' | '\u{016B}' | '\u{016D}' | '\u{016F}' | '\u{0171}' | '\u{0173}' => 'u',
        '\u{0174}' => 'W',
        '\u{0175}' => 'w',
        '\u{0176}' => 'Y',
        '\u{0177}' => 'y',
        '\u{0179}' | '\u{017B}' | '\u{017D}' => 'Z',
        '\u{017A}' | '\u{017C}' | '\u{017E}' => 'z',
        _ => return None,
    })
}

fn pre_process_text(s: &str) -> String {
    // JS: s.replace('/[#_*\":;]/g', '') — the first argument is a
    // STRING, not a RegExp, so this replaces the first occurrence
    // of that literal text (in practice never present). Ported
    // as-is, quirk included, so behaviour matches the oracle.
    let mut r = s.to_string();
    const LITERAL: &str = "/[#_*\":;]/g";
    if let Some(pos) = r.find(LITERAL) {
        r.replace_range(pos..pos + LITERAL.len(), "");
    }

    // Symbols → words.
    let mut sym = String::with_capacity(r.len());
    for c in r.chars() {
        match c {
            '%' => sym.push_str(" percent "),
            '€' => sym.push_str(" euros "),
            '&' => sym.push_str(" and "),
            '+' => sym.push_str(" plus "),
            '$' => sym.push_str(" dollars "),
            _ => sym.push(c),
        }
    }
    r = sym;

    if r.chars().any(is_digit) {
        r = replace_decades(&r);
        r = replace_ordinals(&r);
        r = replace_mixed_a(&r);
        r = replace_mixed_b(&r);
        r = replace_numbers(&r);
    }

    // Max 2 repeating non-digit characters: (\D)\1\1+ → $1$1.
    let chars: Vec<char> = r.chars().collect();
    let mut collapsed = String::new();
    let mut i = 0;
    while i < chars.len() {
        let mut j = i;
        while j < chars.len() && chars[j] == chars[i] {
            j += 1;
        }
        let run = j - i;
        if run >= 3 && !is_digit(chars[i]) {
            collapsed.push(chars[i]);
            collapsed.push(chars[i]);
        } else {
            collapsed.extend(&chars[i..j]);
        }
        i = j;
    }
    // Only one repeating space (JS replaceAll('  ', ' '), a single
    // non-overlapping pass — str::replace has the same semantics).
    let collapsed = collapsed.replace("  ", " ");
    // Remove diacritics (NFD → drop U+0300–U+036F → NFC, via the
    // precomposed-base table above).
    let stripped: String = collapsed
        .chars()
        .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
        .map(|c| diacritic_base(c).unwrap_or(c))
        .collect();
    stripped.trim().to_string()
}

// ── Language registry ──────────────────────────────────────────

/// Language codes with an implemented processor. Only "en" is
/// implemented in this item; the other eight TalkingHead language
/// modules (fi, fr, de, it, es, nl, pl, lt in the upstream tree)
/// are a named follow-on, refused by name until ported.
pub const IMPLEMENTED_LANGUAGES: &[&str] = &["en"];

fn processor_for(language: &str) -> TororiResult<LipsyncEn> {
    match language {
        "en" => Ok(LipsyncEn),
        other => Err(TororiError::new(
            "lipsync_language_unsupported",
            format!(
                "lipsync language '{other}' is not implemented; implemented languages: {}",
                IMPLEMENTED_LANGUAGES.join(", ")
            ),
        )),
    }
}

/// Relative timeline for `text` in `language` (pre-processing
/// included). Unknown languages refuse by name.
pub fn relative_timeline(language: &str, text: &str) -> TororiResult<VisemeTimeline> {
    let processor = processor_for(language)?;
    let processed = processor.pre_process_text(text);
    Ok(processor.words_to_visemes(&processed))
}

// ── Scaling + estate parameter-track emission ──────────────────

/// Scale per-word relative timelines onto real word timings:
/// each word's relative times/durations scale by
/// `duration_ms / word_relative_total` and offset by `start_ms`.
/// Inter-word gaps stay silent — no viseme is emitted for them.
/// Words with a zero relative total emit nothing.
/// Caller guarantees `words.len() == timelines.len()`.
pub fn scale(words: &[WordTime], timelines: &[VisemeTimeline]) -> Vec<TimedViseme> {
    let mut out = Vec::new();
    for (word, timeline) in words.iter().zip(timelines.iter()) {
        let total = timeline.total();
        if total <= 0.0 {
            continue;
        }
        let factor = word.duration_ms / total;
        for ((viseme, time), duration) in timeline
            .visemes
            .iter()
            .zip(timeline.times.iter())
            .zip(timeline.durations.iter())
        {
            out.push(TimedViseme {
                viseme: viseme.clone(),
                start_ms: word.start_ms + time * factor,
                duration_ms: duration * factor,
            });
        }
    }
    out
}

/// Emit an absolute timeline as the estate parameter track:
/// `{"format": "viseme-track/1", "events": [{viseme, start_ms,
/// duration_ms, peak: 1.0}]}`. The viseme codes are the parameter
/// ids at this seam (see the module doc).
pub fn track_json(events: &[TimedViseme]) -> Value {
    json!({
        "format": "viseme-track/1",
        "events": events.iter().map(|e| json!({
            "viseme": e.viseme,
            "start_ms": e.start_ms,
            "duration_ms": e.duration_ms,
            "peak": 1.0,
        })).collect::<Vec<_>>(),
    })
}

// ── The torori_lipsync_timeline tool ───────────────────────────

/// `torori_lipsync_timeline`: text (+ timing) → viseme-track/1.
///
/// Timing contract (GAP-TS cure): `word_times` supplied →
/// `timing_source: "engine"`, scaled exactly. Else
/// `total_duration_ms` supplied → `timing_source: "estimated"`:
/// the total is allocated across words proportionally to each
/// word's relative timeline length, with the inter-word space
/// pause (`specialDurations[' '] = 1`) charged to the preceding
/// word's slot as silence after it. Else a named refusal —
/// untimed text is never silently defaulted.
pub fn lipsync_timeline(args: &Value) -> TororiResult<Value> {
    // arg_str refuses empty strings; an empty text is a valid
    // empty timeline here, so only presence/type are required.
    let text = match args.get("text") {
        Some(Value::String(s)) => s.clone(),
        _ => return Err(TororiError::invalid_input("text is required (string)")),
    };
    let text = text.as_str();
    let language = args
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("en");
    let processor = processor_for(language)?;
    let processed = processor.pre_process_text(text);
    let words: Vec<&str> = processed.split_whitespace().collect();
    if words.is_empty() {
        return Ok(json!({
            "format": "viseme-track/1",
            "timing_source": "empty",
            "events": [],
            "word_totals": [],
        }));
    }
    let timelines: Vec<VisemeTimeline> =
        words.iter().map(|w| processor.words_to_visemes(w)).collect();
    let totals: Vec<f64> = timelines.iter().map(VisemeTimeline::total).collect();

    let (word_times, timing_source) = match args.get("word_times") {
        Some(value) if !value.is_null() => {
            let parsed: Vec<WordTime> = serde_json::from_value(value.clone()).map_err(|e| {
                TororiError::invalid_input(format!("word_times does not parse: {e}"))
            })?;
            if parsed.len() != words.len() {
                return Err(TororiError::new(
                    "lipsync_word_mismatch",
                    format!(
                        "word_times carries {} words but the text has {} words",
                        parsed.len(),
                        words.len()
                    ),
                ));
            }
            (parsed, "engine")
        }
        _ => match args.get("total_duration_ms").and_then(Value::as_f64) {
            Some(total_ms) => {
                let weights: Vec<f64> = totals
                    .iter()
                    .enumerate()
                    .map(|(idx, t)| t + if idx + 1 < totals.len() { 1.0 } else { 0.0 })
                    .collect();
                let weight_sum: f64 = weights.iter().sum();
                if weight_sum <= 0.0 {
                    return Err(TororiError::new(
                        "lipsync_unallocatable",
                        "the text produced no timed visemes; total_duration_ms cannot be allocated",
                    ));
                }
                let mut start = 0.0f64;
                let mut allocated = Vec::with_capacity(words.len());
                for (idx, word) in words.iter().enumerate() {
                    let duration = total_ms * totals[idx] / weight_sum;
                    allocated.push(WordTime {
                        word: (*word).to_string(),
                        start_ms: start,
                        duration_ms: duration,
                    });
                    start += total_ms * weights[idx] / weight_sum;
                }
                (allocated, "estimated")
            }
            None => {
                return Err(TororiError::new(
                    "lipsync_timing_required",
                    "word timestamps or a total duration are required: pass word_times (engine timing) or total_duration_ms (estimated timing); untimed text is refused, never silently defaulted",
                ));
            }
        },
    };

    let events = scale(&word_times, &timelines);
    let mut out = track_json(&events);
    out["timing_source"] = json!(timing_source);
    out["word_totals"] = json!(totals);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> LipsyncEn {
        LipsyncEn
    }

    #[test]
    fn validation_hello_world_relative_shape() {
        let tl = en().words_to_visemes("HELLO");
        assert_eq!(tl.visemes.first().map(String::as_str), Some("I"));
        assert_eq!(tl.times[0], 0.0);
        assert_eq!(tl.total(), tl.times.last().unwrap() + tl.durations.last().unwrap());
    }

    #[test]
    fn validation_scale_is_exact() {
        let words = vec![
            WordTime { word: "hello".into(), start_ms: 0.0, duration_ms: 500.0 },
            WordTime { word: "world".into(), start_ms: 550.0, duration_ms: 500.0 },
        ];
        let timelines = vec![
            en().words_to_visemes("HELLO"),
            en().words_to_visemes("WORLD"),
        ];
        let events = scale(&words, &timelines);
        let split = timelines[0].visemes.len();
        assert!(events.len() > split);
        for e in &events[..split] {
            assert!(e.start_ms >= 0.0 && e.start_ms + e.duration_ms <= 500.0 + 1e-9, "{e:?}");
        }
        for e in &events[split..] {
            assert!(e.start_ms >= 550.0 && e.start_ms + e.duration_ms <= 1050.0 + 1e-9, "{e:?}");
        }
        assert_eq!(events[0].start_ms, 0.0);
        assert_eq!(events[split].start_ms, 550.0);
    }

    #[test]
    fn validation_estimated_allocation_sums_to_total() {
        let out = lipsync_timeline(&json!({
            "text": "hello world", "total_duration_ms": 1000.0
        }))
        .unwrap();
        assert_eq!(out["timing_source"], "estimated");
        let events = out["events"].as_array().unwrap();
        let end = events
            .iter()
            .map(|e| e["start_ms"].as_f64().unwrap() + e["duration_ms"].as_f64().unwrap())
            .fold(0.0f64, f64::max);
        assert!(end <= 1000.0 + 1e-9, "end {end}");
        assert!(end > 900.0, "allocation uses the total: end {end}");
    }

    #[test]
    fn adversarial_empty_text_is_an_empty_timeline() {
        let out = lipsync_timeline(&json!({"text": ""})).unwrap();
        assert_eq!(out["events"], json!([]));
        let tl = en().words_to_visemes("");
        assert!(tl.visemes.is_empty() && tl.total() == 0.0);
    }

    #[test]
    fn adversarial_untimed_text_refuses_by_name() {
        let err = lipsync_timeline(&json!({"text": "hello"})).unwrap_err();
        assert_eq!(err.code, "lipsync_timing_required");
    }

    #[test]
    fn adversarial_unknown_language_refuses_by_name() {
        let err = lipsync_timeline(&json!({
            "text": "hallo", "language": "de", "total_duration_ms": 100.0
        }))
        .unwrap_err();
        assert_eq!(err.code, "lipsync_language_unsupported");
        assert!(err.message.contains("en"), "{}", err.message);
    }

    #[test]
    fn adversarial_word_count_mismatch_refuses() {
        let err = lipsync_timeline(&json!({
            "text": "hello world",
            "word_times": [{"word": "hello", "start_ms": 0.0, "duration_ms": 100.0}]
        }))
        .unwrap_err();
        assert_eq!(err.code, "lipsync_word_mismatch");
    }

    #[test]
    fn adversarial_unknown_graphemes_are_skipped_like_the_js() {
        // Emoji and CJK have no rule set and no special duration:
        // the JS skips them at zero cost.
        for input in ["🙂", "你好"] {
            let tl = en().words_to_visemes(input);
            assert!(tl.visemes.is_empty(), "{input}: {tl:?}");
            assert_eq!(tl.total(), 0.0);
        }
        let out = lipsync_timeline(&json!({
            "text": "hello 🙂 world",
            "word_times": [
                {"word": "hello", "start_ms": 0.0, "duration_ms": 500.0},
                {"word": "🙂", "start_ms": 500.0, "duration_ms": 10.0},
                {"word": "world", "start_ms": 550.0, "duration_ms": 500.0}
            ]
        }))
        .unwrap();
        assert_eq!(out["timing_source"], "engine");
        assert!(!out["events"].as_array().unwrap().is_empty());
    }
}
