//! The collations of F&O 3.1 §5.3, ported from the CL engine
//! (src/collation/compare.lisp): the codepoint collation, the HTML ASCII
//! case-insensitive one, the two test suites' case-blind ones, and the UCA
//! family over CLDR root's elements ([`crate::ucatable`], generated from the
//! CL engine's tables) with F&O 3.1 §5.3.3's parameters — strength, alternate,
//! maxVariable, caseFirst, caseLevel, numeric, backwards, normalization,
//! fallback; `lang' and `reorder' accepted and not applied (no tailoring is
//! carried). A comparison is the codepoint order of two UTS #10 §7 sort
//! keys; substring matching (F&O 3.1 §5.3.6) is over collation units, a match on
//! character boundaries.

use crate::{XdmError, XdmResult};
use std::cmp::Ordering;

pub const CODEPOINT_URI: &str = "http://www.w3.org/2005/xpath-functions/collation/codepoint";
pub const HTML_ASCII_URI: &str = "http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive";
pub const UCA_URI: &str = "http://www.w3.org/2013/collation/UCA";
const CASEBLIND_URIS: [&str; 2] = ["http://www.w3.org/2010/09/qt-fots-catalog/collation/caseblind", "http://www.w3.org/xslts/collation/caseblind"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alternate {
    NonIgnorable,
    Shifted,
    Blanked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaxVariable {
    Space,
    Punct,
    Symbol,
    Currency,
}

/// A UCA collation's parameters, as the comparator applies them.
#[derive(Clone, Debug, PartialEq)]
pub struct Uca {
    /// 1 primary … 5 identical.
    pub strength: u8,
    pub alternate: Alternate,
    pub max_variable: MaxVariable,
    /// Some(true) upper first, Some(false) lower first.
    pub case_first: Option<bool>,
    pub case_level: bool,
    pub numeric: bool,
    pub backwards: bool,
    pub normalization: bool,
}

/// A collation other than the codepoint one.
#[derive(Clone, Debug, PartialEq)]
pub enum Collation {
    HtmlAscii,
    Uca(Uca),
}

fn unsupported(uri: &str, why: &str) -> XdmError {
    XdmError::new("FOCH0002", format!("unsupported collation \"{uri}\" ({why})"))
}

const VALUES: &[(&str, &[&str])] = &[
    ("fallback", &["yes", "no"]),
    ("lang", &[]),
    ("version", &[]),
    ("strength", &["primary", "secondary", "tertiary", "quaternary", "identical", "1", "2", "3", "4", "5"]),
    ("maxVariable", &["space", "punct", "symbol", "currency"]),
    ("alternate", &["non-ignorable", "shifted", "blanked"]),
    ("backwards", &["yes", "no"]),
    ("normalization", &["yes", "no"]),
    ("caseLevel", &["yes", "no"]),
    ("caseFirst", &["upper", "lower"]),
    ("numeric", &["yes", "no"]),
    ("reorder", &[]),
];
const HONOURED: &[&str] = &["strength", "fallback", "alternate", "maxVariable", "caseLevel", "caseFirst", "numeric", "backwards", "normalization"];

/// The collation URI names (already absolute): None for the codepoint
/// collation; FOCH0002 for one this processor cannot provide — an
/// unrecognised URI, or under fallback=no an unknown parameter or one not
/// honoured exactly (the CL engine's PARSE-COLLATION-URI).
pub fn parse_uri(uri: &str) -> XdmResult<Option<Collation>> {
    if uri.is_empty() || uri == CODEPOINT_URI {
        return Ok(None);
    }
    if uri == HTML_ASCII_URI {
        return Ok(Some(Collation::HtmlAscii));
    }
    if CASEBLIND_URIS.contains(&uri) {
        return Ok(Some(Collation::Uca(Uca { strength: 2, ..default_uca() })));
    }
    let rest = uri.strip_prefix(UCA_URI).ok_or_else(|| unsupported(uri, "unrecognised collation URI"))?;
    let query = match rest {
        "" => "",
        r => r.strip_prefix('?').ok_or_else(|| unsupported(uri, "unrecognised collation URI"))?,
    };
    let params: Vec<(&str, &str)> = query.split(';').filter_map(|p| p.split_once('=')).collect();
    let get = |k: &str| params.iter().rev().find(|(pk, _)| *pk == k).map(|(_, v)| *v);
    let unrecognised: Vec<String> = params
        .iter()
        .filter(|(k, v)| match VALUES.iter().find(|(n, _)| n == k) {
            Some((_, vals)) => !vals.is_empty() && !vals.contains(v),
            None => true,
        })
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let unhonoured: Vec<&str> = params
        .iter()
        .filter(|(k, v)| !HONOURED.contains(k) && !(*k == "version" && *v == crate::ucatable::UCA_VERSION))
        .map(|(k, _)| *k)
        .collect();
    if get("fallback") == Some("no") {
        if !unrecognised.is_empty() {
            return Err(unsupported(uri, &format!("fallback=no, and {} not defined by F&O §5.3.3", unrecognised.join(", "))));
        }
        if !unhonoured.is_empty() {
            return Err(unsupported(uri, &format!("fallback=no, and {} not honoured", unhonoured.join(", "))));
        }
    }
    let strength = match get("strength") {
        Some("primary" | "1") => 1,
        Some("secondary" | "2") => 2,
        Some("quaternary" | "4") => 4,
        Some("identical" | "5") => 5,
        _ => 3,
    };
    Ok(Some(Collation::Uca(Uca {
        strength,
        alternate: match get("alternate") {
            Some("shifted") => Alternate::Shifted,
            Some("blanked") => Alternate::Blanked,
            _ => Alternate::NonIgnorable,
        },
        max_variable: match get("maxVariable") {
            Some("space") => MaxVariable::Space,
            Some("symbol") => MaxVariable::Symbol,
            Some("currency") => MaxVariable::Currency,
            _ => MaxVariable::Punct,
        },
        case_first: match get("caseFirst") {
            Some("upper") => Some(true),
            Some("lower") => Some(false),
            _ => None,
        },
        case_level: get("caseLevel") == Some("yes"),
        numeric: get("numeric") == Some("yes"),
        backwards: get("backwards") == Some("yes"),
        normalization: get("normalization") == Some("yes"),
    })))
}

fn default_uca() -> Uca {
    Uca { strength: 3, alternate: Alternate::NonIgnorable, max_variable: MaxVariable::Punct, case_first: None, case_level: false, numeric: false, backwards: false, normalization: false }
}

/// UTS #10 §10.1.3's implicit elements for a code point the table lacks.
fn implicit(cp: u32) -> Vec<[u32; 4]> {
    let core = (0x4E00..=0x9FFF).contains(&cp) || (0xFA0E..=0xFA29).contains(&cp);
    let ext = (0x3400..=0x4DBF).contains(&cp) || (0x20000..=0x2A6DF).contains(&cp) || (0x2A700..=0x2EBEF).contains(&cp) || (0x30000..=0x323AF).contains(&cp);
    let base = if core { 0xFB40 } else if ext { 0xFB80 } else { 0xFBC0 };
    vec![[base + (cp >> 15), 0x20, 0x2, 0], [(cp & 0x7FFF) | 0x8000, 0, 0, 0]]
}

fn char_elements(c: char) -> Vec<[u32; 4]> {
    let t = crate::ucatable::ELEMENTS;
    match t.binary_search_by_key(&(c as u32), |(k, _)| *k) {
        Ok(i) => t[i].1.to_vec(),
        Err(_) => implicit(c as u32),
    }
}

/// (element, char index, ordinal among the char's elements, their count).
type Unit = ([u32; 4], usize, usize, usize);

/// The collation's work for a builtin that is long (cl plan-0469,
/// decisions 751 and 752; fn:collation-key, fn:compare, fn:contains and
/// its kin): METERED, BYTES asked for before they are allocated and UNITS
/// of work counted against the deadline, in the name of the builtin
/// running. Unmetered (a comparison inside another builtin's own loop,
/// which reads the deadline itself), nothing.
fn grow(metered: bool, bytes: usize, units: usize) -> XdmResult<()> {
    const WEIGHTS: &str = "a collation's weights";
    if !metered {
        return Ok(());
    }
    crate::metered::ask_running(bytes, WEIGHTS)?;
    crate::metered::due_running(units, WEIGHTS)
}

fn string_elements(s: &[char], u: &Uca) -> Vec<Unit> {
    string_elements_in(s, u, false).expect("an unmetered collation is never refused")
}

fn string_elements_in(s: &[char], u: &Uca, m: bool) -> XdmResult<Vec<Unit>> {
    let mut out: Vec<Unit> = Vec::new();
    let mut i = 0;
    while i < s.len() {
        // each character's elements, the vector's growth asked for first
        if out.len() + 32 > out.capacity() {
            grow(m, std::mem::size_of::<Unit>() * out.capacity().max(32), 0)?;
            out.reserve(out.capacity().max(32));
        }
        grow(m, 0, 1)?;
        if u.numeric && s[i].is_ascii_digit() {
            let mut j = i;
            while j < s.len() && s[j].is_ascii_digit() {
                j += 1;
            }
            let digits: String = s[i..j].iter().collect();
            let stripped = digits.trim_start_matches('0');
            let stripped = if stripped.is_empty() { "0" } else { stripped };
            let p0 = char_elements('0')[0][0];
            let mut els = vec![[p0, 0x20, 0x2, 0], [p0 + stripped.len().min(200) as u32, 0x20, 0x2, 0]];
            for d in stripped.chars() {
                els.extend(char_elements(d));
            }
            let n = els.len();
            for (k, e) in els.into_iter().enumerate() {
                out.push((e, i, k, n));
            }
            i = j;
        } else {
            let els = char_elements(s[i]);
            let n = els.len();
            for (k, e) in els.into_iter().enumerate() {
                out.push((e, i, k, n));
            }
            i += 1;
        }
    }
    Ok(out)
}

fn category_is(c: char, class: &str) -> bool {
    crate::regex::compile(&format!("^[{class}]$"), "").and_then(|r| r.is_match(c.encode_utf8(&mut [0; 4]))).unwrap_or(false)
}

fn variable(c: char, e: &[u32; 4], u: &Uca) -> bool {
    let flag = e[3] == 1;
    match u.max_variable {
        MaxVariable::Punct => flag,
        MaxVariable::Space => flag && category_is(c, "\\p{Zs}\\p{Zl}\\p{Zp}\\p{Cc}"),
        MaxVariable::Symbol => flag || category_is(c, "\\p{Sm}\\p{So}\\p{Sk}"),
        MaxVariable::Currency => flag || category_is(c, "\\p{Sm}\\p{So}\\p{Sk}\\p{Sc}"),
    }
}

/// (weights p s t q, upper?, char index, ordinal, count): UTS #10 §4's alternate
/// handling applied.
type Weighted = ([u32; 4], bool, usize, usize, usize);

fn weighted_in(s: &[char], u: &Uca, m: bool) -> XdmResult<Vec<Weighted>> {
    let shifted = u.alternate == Alternate::Shifted;
    let blanked = u.alternate == Alternate::Blanked;
    let mut after_variable = false;
    let units = string_elements_in(s, u, m)?;
    grow(m, std::mem::size_of::<Weighted>() * units.len(), units.len())?;
    let mut out = Vec::with_capacity(units.len());
    for (e, i, k, n) in units {
        let c = s[i.min(s.len().saturating_sub(1))];
        let var = (shifted || blanked) && variable(c, &e, u);
        let ignorable = e[0] == 0 && e[1] == 0 && e[2] == 0;
        if blanked && var {
            continue;
        }
        if shifted && var {
            after_variable = true;
            out.push(([0, 0, 0, e[0]], false, i, k, n));
        } else if shifted && after_variable && ignorable {
            out.push(([0, 0, 0, 0], false, i, k, n));
        } else {
            after_variable = false;
            out.push(([e[0], e[1], e[2], 0xFFFF], (0x08..0x10).contains(&e[2]), i, k, n));
        }
    }
    Ok(out)
}

fn prepared_in(s: &str, u: &Uca, m: bool) -> XdmResult<Vec<char>> {
    grow(m, 4 * s.len(), 0)?;
    Ok(if u.normalization {
        let nfd = if m { crate::unicode::normalize_metered(s, crate::unicode::Form::Nfd)? } else { crate::unicode::normalize(s, crate::unicode::Form::Nfd) };
        nfd.chars().collect()
    } else {
        s.chars().collect()
    })
}

/// The UTS #10 §7 sort key of S: each level's non-zero weights, levels
/// separated by 0 — secondary reversed under backwards, the case level
/// between secondary and tertiary, quaternary under shifted, and the NFD
/// code points (plus one) for identical.
pub fn sort_key(s: &str, c: &Collation) -> Vec<u32> {
    sort_key_in(s, c, false).expect("an unmetered collation is never refused")
}

fn sort_key_in(s: &str, c: &Collation, m: bool) -> XdmResult<Vec<u32>> {
    let u = match c {
        Collation::HtmlAscii => {
            grow(m, 4 * s.len(), s.len())?;
            return Ok(s.chars().map(|c| c.to_ascii_lowercase() as u32).collect());
        }
        Collation::Uca(u) => u,
    };
    let chars = prepared_in(s, u, m)?;
    let items = weighted_in(&chars, u, m)?;
    // a weight a level, five levels at most and their separators
    grow(m, 4 * 6 * (items.len() + 1), items.len())?;
    let level = |n: usize| items.iter().map(|w| w.0[n]).filter(|w| *w != 0).collect::<Vec<_>>();
    let mut key = level(0);
    if u.strength >= 2 {
        key.push(0);
        let mut l2 = level(1);
        if u.backwards {
            l2.reverse();
        }
        key.extend(l2);
    }
    if u.case_level || u.case_first.is_some() {
        key.push(0);
        let upper_first = u.case_first == Some(true);
        for w in &items {
            if w.0[0] != 0 {
                key.push(match (w.1, upper_first) {
                    (true, true) | (false, false) => 1,
                    _ => 2,
                });
            }
        }
    }
    if u.strength >= 3 {
        key.push(0);
        key.extend(level(2));
    }
    if u.strength >= 4 {
        key.push(0);
        key.extend(level(3));
    }
    if u.strength >= 5 {
        key.push(0);
        let nfd = if m { crate::unicode::normalize_metered(s, crate::unicode::Form::Nfd)? } else { crate::unicode::normalize(s, crate::unicode::Form::Nfd) };
        key.extend(nfd.chars().map(|c| c as u32 + 1));
    }
    Ok(key)
}

/// A and B in the collation's order.
pub fn compare(a: &str, b: &str, c: &Collation) -> Ordering {
    sort_key(a, c).cmp(&sort_key(b, c))
}

/// [`compare`] as fn:compare and the other long builtins run it, metered
/// (cl plan-0469).
pub fn compare_metered(a: &str, b: &str, c: &Collation) -> XdmResult<Ordering> {
    Ok(sort_key_in(a, c, true)?.cmp(&sort_key_in(b, c, true)?))
}

/// fn:collation-key's octets: the sort key, three big-endian octets a
/// weight (the CL engine's COLLATION-KEY-OCTETS).
pub fn key_octets(s: &str, c: Option<&Collation>) -> Vec<u8> {
    key_octets_in(s, c, false).expect("an unmetered collation is never refused")
}

/// [`key_octets`] as fn:collation-key runs it, metered (cl plan-0469).
pub fn key_octets_metered(s: &str, c: Option<&Collation>) -> XdmResult<Vec<u8>> {
    key_octets_in(s, c, true)
}

fn key_octets_in(s: &str, c: Option<&Collation>, m: bool) -> XdmResult<Vec<u8>> {
    let key: Vec<u32> = match c {
        None => {
            grow(m, 4 * s.len(), s.len())?;
            s.chars().map(|c| c as u32).collect()
        }
        Some(c) => sort_key_in(s, c, m)?,
    };
    grow(m, 3 * key.len(), key.len())?;
    Ok(key.iter().flat_map(|w| [(w >> 16) as u8, (w >> 8) as u8, *w as u8]).collect())
}

// ---- substring matching (F&O 3.1 §5.3.6) ------------------------------------------

/// (unit key, char index, ordinal, count): the weights to the strength's
/// levels, units ignorable at that strength dropped.
type MatchUnit = (Vec<u32>, usize, usize, usize);

/// Substring matching is metered: only the long builtins match (cl
/// plan-0469).
const M: bool = true;

fn match_units(s: &[char], u: &Uca) -> XdmResult<Vec<MatchUnit>> {
    let limit = (u.strength as usize).min(4);
    let w = weighted_in(s, u, M)?;
    // a unit's own vector of weights beside it
    grow(M, (std::mem::size_of::<MatchUnit>() + 4 * limit + 16) * w.len(), 0)?;
    Ok(w.into_iter().map(|(w, _, i, k, n)| (w[..limit].to_vec(), i, k, n)).filter(|(k, ..)| k.iter().any(|x| *x != 0)).collect())
}

fn find_units(hay: &[MatchUnit], needle: &[MatchUnit], from_end: bool) -> XdmResult<Option<(usize, usize)>> {
    let (n, m) = (needle.len(), hay.len());
    if n == 0 {
        return Ok(Some(if from_end { (m, m) } else { (0, 0) }));
    }
    if n > m {
        return Ok(None);
    }
    let at = |i: usize| hay[i].2 == 0 && hay[i + n - 1].2 == hay[i + n - 1].3 - 1 && (0..n).all(|k| hay[i + k].0 == needle[k].0);
    // each position tried is up to N comparisons against the deadline
    let mut tried = |i: usize| grow(M, 0, n).map(|()| at(i));
    let found = if from_end { first_true((0..=m - n).rev(), &mut tried)? } else { first_true(0..=m - n, &mut tried)? };
    Ok(found.map(|i| (i, i + n)))
}

/// The first position of POSITIONS whose TEST holds, a refusal answered.
fn first_true(positions: impl Iterator<Item = usize>, test: &mut impl FnMut(usize) -> XdmResult<bool>) -> XdmResult<Option<usize>> {
    for i in positions {
        if test(i)? {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

fn uca(c: &Collation) -> Option<&Uca> {
    match c {
        Collation::Uca(u) => Some(u),
        Collation::HtmlAscii => None,
    }
}

/// Substring matching under a UCA collation: Some(answer), None when C is
/// not one (the caller's codepoint or case-fold path).
/// (Each answers its refusal, metered, as the long builtin it is: cl
/// plan-0469.)
pub fn contains(hay: &str, needle: &str, c: &Collation) -> XdmResult<Option<bool>> {
    let Some(u) = uca(c) else { return Ok(None) };
    let (h, n) = (prepared_in(hay, u, M)?, prepared_in(needle, u, M)?);
    Ok(Some(find_units(&match_units(&h, u)?, &match_units(&n, u)?, false)?.is_some()))
}

pub fn starts_with(s: &str, prefix: &str, c: &Collation) -> XdmResult<Option<bool>> {
    let Some(u) = uca(c) else { return Ok(None) };
    let (h, n) = (prepared_in(s, u, M)?, prepared_in(prefix, u, M)?);
    Ok(Some(find_units(&match_units(&h, u)?, &match_units(&n, u)?, false)?.is_some_and(|(a, _)| a == 0)))
}

pub fn ends_with(s: &str, suffix: &str, c: &Collation) -> XdmResult<Option<bool>> {
    let Some(u) = uca(c) else { return Ok(None) };
    let (h, n) = (prepared_in(s, u, M)?, prepared_in(suffix, u, M)?);
    let hay = match_units(&h, u)?;
    Ok(Some(find_units(&hay, &match_units(&n, u)?, true)?.is_some_and(|(_, b)| b == hay.len())))
}

pub fn substring_before(s: &str, target: &str, c: &Collation) -> XdmResult<Option<String>> {
    let Some(u) = uca(c) else { return Ok(None) };
    let (h, n) = (prepared_in(s, u, M)?, prepared_in(target, u, M)?);
    let hay = match_units(&h, u)?;
    Ok(Some(match find_units(&hay, &match_units(&n, u)?, false)? {
        Some((a, _)) => {
            let from = if a < hay.len() { hay[a].1 } else { h.len() };
            h[..from].iter().collect()
        }
        None => String::new(),
    }))
}

pub fn substring_after(s: &str, target: &str, c: &Collation) -> XdmResult<Option<String>> {
    let Some(u) = uca(c) else { return Ok(None) };
    let (h, n) = (prepared_in(s, u, M)?, prepared_in(target, u, M)?);
    let hay = match_units(&h, u)?;
    Ok(Some(match find_units(&hay, &match_units(&n, u)?, false)? {
        Some((a, b)) if a == b => h.iter().collect(),
        Some((_, b)) => {
            // the minimal match ends with its last unit's character
            let last = hay[b - 1].1;
            let end = string_elements(&h, u).iter().map(|e| e.1).find(|i| *i > last).unwrap_or(h.len());
            h[end..].iter().collect()
        }
        None => String::new(),
    }))
}

/// F&O 4.0 fn:substring-before-last under a UCA collation: before the
/// LAST minimal match of TARGET ('' with none); a zero-length TARGET is the
/// caller's (cl plan-0346 G7).
pub fn substring_before_last(s: &str, target: &str, c: &Collation) -> XdmResult<Option<String>> {
    let Some(u) = uca(c) else { return Ok(None) };
    let (h, n) = (prepared_in(s, u, M)?, prepared_in(target, u, M)?);
    let hay = match_units(&h, u)?;
    Ok(Some(match find_units(&hay, &match_units(&n, u)?, true)? {
        Some((a, _)) => {
            let from = if a < hay.len() { hay[a].1 } else { h.len() };
            h[..from].iter().collect()
        }
        None => String::new(),
    }))
}

/// F&O 4.0 fn:substring-after-last under a UCA collation: after the LAST
/// minimal match of TARGET ('' with none).
pub fn substring_after_last(s: &str, target: &str, c: &Collation) -> XdmResult<Option<String>> {
    let Some(u) = uca(c) else { return Ok(None) };
    let (h, n) = (prepared_in(s, u, M)?, prepared_in(target, u, M)?);
    let hay = match_units(&h, u)?;
    Ok(Some(match find_units(&hay, &match_units(&n, u)?, true)? {
        Some((a, b)) if a == b => String::new(),
        Some((_, b)) => {
            let last = hay[b - 1].1;
            let end = string_elements(&h, u).iter().map(|e| e.1).find(|i| *i > last).unwrap_or(h.len());
            h[end..].iter().collect()
        }
        None => String::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strengths_and_parameters() {
        let p = |q: &str| parse_uri(&format!("{UCA_URI}?{q}")).unwrap().unwrap();
        assert_eq!(compare("a", "A", &p("strength=primary")), Ordering::Equal);
        assert_eq!(compare("a", "A", &p("strength=tertiary")), Ordering::Less);
        assert_eq!(compare("a", "\u{e1}", &p("strength=primary")), Ordering::Equal);
        assert_eq!(compare("a", "\u{e1}", &p("strength=secondary")), Ordering::Less);
        assert_eq!(compare("Chap2", "Chap10", &p("numeric=yes")), Ordering::Less);
        assert_eq!(compare("a", "A", &p("caseFirst=upper")), Ordering::Greater);
        assert!(parse_uri(&format!("{UCA_URI}?strength=unknown;fallback=no")).is_err());
        assert!(parse_uri("http://example.com/no-such-collation").is_err());
        assert_eq!(parse_uri(CODEPOINT_URI).unwrap(), None);
        // substring matching on collation units
        let b = p("lang=en;alternate=blanked;strength=primary");
        assert_eq!(substring_after("abc--d-e-fghi", "--d-e-", &b).unwrap().as_deref(), Some("-fghi"));
        assert_eq!(contains("Ab", "b", &p("strength=primary")).unwrap(), Some(true));
    }
}
