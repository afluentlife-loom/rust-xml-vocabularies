//! Unicode Normalization Form C, over the tables `xdm-generated` emits
//! from the engine's own Unicode data.
//!
//! WHY IT IS HERE AT ALL. Serialization 3.1 §6.1.13 / §7.4.12 escape the
//! non-ASCII characters of a URI attribute value, and HTML 4.01 B.2.1's
//! recipe — which the XSLT30TS catalogue's expected results follow — puts
//! the value in NFC first. A decomposed `å` is `%C3%A5`, not `a%CC%8A`.
//! That one character was six ratchet DIFFs the moment the html output
//! method opened.
//!
//! THE ALGORITHM (UAX #15, the three steps):
//!   1. canonical decomposition — the emitted mapping is already the NFD
//!      fixed point, so one pass suffices; Hangul is algorithmic;
//!   2. canonical ordering — a stable sort of each run of combining
//!      marks by combining class;
//!   3. canonical composition — repeatedly compose a starter with a
//!      following combining mark when nothing blocks it.

use xdm_generated::normalization::{CANONICAL_DECOMPOSITION, COMBINING_CLASS, COMPOSITION};

// Hangul (UAX #15, the algorithmic part — no table can be smaller than
// the arithmetic).
const S_BASE: u32 = 0xAC00;
const L_BASE: u32 = 0x1100;
const V_BASE: u32 = 0x1161;
const T_BASE: u32 = 0x11A7;
const L_COUNT: u32 = 19;
const V_COUNT: u32 = 21;
const T_COUNT: u32 = 28;
const N_COUNT: u32 = V_COUNT * T_COUNT;
const S_COUNT: u32 = L_COUNT * N_COUNT;

fn combining_class(c: u32) -> u8 {
    COMBINING_CLASS
        .binary_search_by_key(&c, |(k, _)| *k)
        .map(|i| COMBINING_CLASS[i].1)
        .unwrap_or(0)
}

fn decompose_into(c: u32, out: &mut Vec<u32>) {
    // Hangul syllable: L, V and optionally T.
    let s = c.wrapping_sub(S_BASE);
    if s < S_COUNT {
        out.push(L_BASE + s / N_COUNT);
        out.push(V_BASE + (s % N_COUNT) / T_COUNT);
        let t = s % T_COUNT;
        if t != 0 {
            out.push(T_BASE + t);
        }
        return;
    }
    match CANONICAL_DECOMPOSITION.binary_search_by_key(&c, |(k, _)| *k) {
        Ok(i) => out.extend_from_slice(CANONICAL_DECOMPOSITION[i].1),
        Err(_) => out.push(c),
    }
}

fn compose(starter: u32, combining: u32) -> Option<u32> {
    // Hangul: L + V, then LV + T.
    let l = starter.wrapping_sub(L_BASE);
    let v = combining.wrapping_sub(V_BASE);
    if l < L_COUNT && v < V_COUNT {
        return Some(S_BASE + (l * V_COUNT + v) * T_COUNT);
    }
    let s = starter.wrapping_sub(S_BASE);
    let t = combining.wrapping_sub(T_BASE);
    if s < S_COUNT && s % T_COUNT == 0 && t > 0 && t < T_COUNT {
        return Some(starter + t);
    }
    COMPOSITION
        .binary_search_by(|(a, b, _)| (*a, *b).cmp(&(starter, combining)))
        .map(|i| COMPOSITION[i].2)
        .ok()
}

/// TEXT in Normalization Form C.
///
/// ASCII is its own normal form, so the common case costs one scan and
/// no allocation of the table path.
pub fn nfc(text: &str) -> String {
    if text.is_ascii() {
        return text.to_string();
    }
    // 1. decompose
    let mut chars: Vec<u32> = Vec::with_capacity(text.len());
    for ch in text.chars() {
        decompose_into(ch as u32, &mut chars);
    }
    // 2. canonical ordering: each run of combining marks sorted by class,
    //    stably — two marks of the SAME class must keep their order.
    let mut i = 0;
    while i < chars.len() {
        if combining_class(chars[i]) == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && combining_class(chars[i]) != 0 {
            i += 1;
        }
        chars[start..i].sort_by_key(|c| combining_class(*c));
    }
    // 3. canonical composition: a starter absorbs a later combining mark
    //    unless a mark of greater-or-equal class stands between them
    //    (UAX #15's blocking rule).
    let mut out: Vec<u32> = Vec::with_capacity(chars.len());
    let mut starter: Option<usize> = None;
    let mut last_class: Option<u8> = None;
    for c in chars {
        let class = combining_class(c);
        if let Some(si) = starter {
            let blocked = match last_class {
                Some(prev) => prev >= class && class != 0,
                None => false,
            };
            if !blocked && last_class.map(|p| p < class || class == 0).unwrap_or(true) {
                if let Some(composed) = compose(out[si], c) {
                    out[si] = composed;
                    continue;
                }
            }
        }
        if class == 0 {
            starter = Some(out.len());
            last_class = None;
        } else {
            last_class = Some(class);
        }
        out.push(c);
    }
    out.into_iter().filter_map(char::from_u32).collect()
}

// ---- full case mapping (fn:upper-case, fn:lower-case) ------------------
//
// Over the tables `xdm-generated::case_mapping` ASKS the engine for, one
// character at a time, not over `str::to_uppercase`: F&O leaves the Unicode
// version implementation-defined, and std and the engine were measured 55
// characters apart in each direction (Unicode 16's additions). On std the
// kernel's answers would move with the toolchain.

use xdm_generated::case_mapping::{CASED, CASE_IGNORABLE, LOWERCASE, UPPERCASE};

fn mapped(table: &[(u32, &'static [u32])], c: char, out: &mut String) {
    match table.binary_search_by_key(&(c as u32), |(k, _)| *k) {
        Ok(i) => out.extend(table[i].1.iter().filter_map(|u| char::from_u32(*u))),
        Err(_) => out.push(c),
    }
}

fn in_ranges(ranges: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    match ranges.binary_search_by(|(lo, hi)| {
        if *hi < c {
            std::cmp::Ordering::Less
        } else if *lo > c {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(_) => true,
        Err(_) => false,
    }
}

/// The full uppercase (F&O 3.1 §5.4.7): Unicode's default mapping with
/// its expansions — ß is SS. No locale-insensitive uppercase mapping has
/// a context, so it is character by character.
pub fn upper_case(text: &str) -> String {
    upper_case_in(text, false).expect("an unmetered case mapping is never refused")
}

/// [`upper_case`] as fn:upper-case runs it: the deadline read every
/// [`crate::metered::STRIDE`] characters (cl plan-0469, decision 752).
pub fn upper_case_metered(text: &str) -> crate::error::XdmResult<String> {
    upper_case_in(text, true)
}

fn upper_case_in(text: &str, metered: bool) -> crate::error::XdmResult<String> {
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.chars().enumerate() {
        if metered && i % crate::metered::STRIDE == 0 {
            crate::metered::due_running(crate::metered::STRIDE, "fn:upper-case")?;
        }
        mapped(UPPERCASE, c, &mut out);
    }
    Ok(out)
}

/// The full lowercase (F&O 3.1 §5.4.8), including its one
/// locale-insensitive context, Final_Sigma (Unicode §3.13): Σ is ς when a
/// CASED character precedes it with only CASE-IGNORABLE ones between, and
/// no cased character follows it the same way. Cased is asked first on
/// each side, as the engine's delegate (SB-UNICODE:LOWERCASE) asks it.
pub fn lower_case(text: &str) -> String {
    lower_case_in(text, false).expect("an unmetered case mapping is never refused")
}

/// [`lower_case`] as fn:lower-case runs it: the deadline read every
/// [`crate::metered::STRIDE`] characters (cl plan-0469, decision 752).
pub fn lower_case_metered(text: &str) -> crate::error::XdmResult<String> {
    lower_case_in(text, true)
}

fn lower_case_in(text: &str, metered: bool) -> crate::error::XdmResult<String> {
    let mut chars: Vec<char> = Vec::with_capacity(if metered { text.len() } else { 0 });
    for (i, c) in text.chars().enumerate() {
        if metered && i % crate::metered::STRIDE == 0 {
            crate::metered::due_running(crate::metered::STRIDE, "fn:lower-case")?;
        }
        chars.push(c);
    }
    let cased = |c: char| in_ranges(CASED, c);
    let ignorable = |c: char| in_ranges(CASE_IGNORABLE, c);
    let final_sigma = |i: usize| {
        let before = chars[..i]
            .iter()
            .rev()
            .find(|c| cased(**c) || !ignorable(**c))
            .map(|c| cased(*c))
            .unwrap_or(false);
        let after = chars[i + 1..]
            .iter()
            .find(|c| cased(**c) || !ignorable(**c))
            .map(|c| !cased(*c))
            .unwrap_or(true);
        before && after
    };
    let mut out = String::with_capacity(text.len());
    for (i, c) in chars.iter().enumerate() {
        if metered && i % crate::metered::STRIDE == 0 {
            crate::metered::due_running(crate::metered::STRIDE, "fn:lower-case")?;
        }
        if *c == '\u{03A3}' && final_sigma(i) {
            out.push('\u{03C2}');
        } else {
            mapped(LOWERCASE, *c, &mut out);
        }
    }
    Ok(out)
}

/// A Unicode normalization form (UAX #15), and fn:normalize-unicode's
/// FULLY-NORMALIZED.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Nfc,
    Nfd,
    Nfkc,
    Nfkd,
    /// OPTIONAL in both versions, and supported in both, as the CL engine
    /// supports it (cl plan-0057; src/text/unicode-database.lisp
    /// FULLY-NORMALIZE). The algorithm is stated in the same words in each:
    ///   spec:fn-31#func-normalize-unicode — XPath and XQuery Functions and
    ///   Operators 3.1 (F&O 3.1 §5.4.6) fn:normalize-unicode: “Conforming
    ///   implementations must support normalization form "NFC" and may
    ///   support normalization forms "NFD", "NFKC", "NFKD", and
    ///   "FULLY-NORMALIZED".” and “A string is converted to FULLY-NORMALIZED
    ///   form as follows: if the first character in the string is a
    ///   composing character, prepend a single space (x20); convert the
    ///   resulting string to normalization form NFC.”
    ///   spec:fn-40#func-normalize-unicode — XPath and XQuery Functions and
    ///   Operators 4.0 (QT4 CG editor's draft), fn:normalize-unicode:
    ///   “Conforming implementations must support normalization form NFC
    ///   and may support normalization forms NFD, NFKC, NFKD, and
    ///   FULLY-NORMALIZED.” and the same conversion, word for word.
    /// The port has no 4.0 static context; this one path answers for both.
    FullyNormalized,
}

/// The composing characters' second clause, derived as the CL engine
/// derives it (DERIVE-COMPOSITIONS's composing seconds): the second
/// character of every two-code-point canonical mapping of a character not
/// in the listed Composition Exclusions. Both specs: “A composing
/// character is a character that is one or both of the following: the
/// second character in the canonical decomposition mapping of some
/// character that is not listed in the Composition Exclusion Table defined
/// in [UAX #15]; of non-zero canonical combining class”.
fn composing_seconds() -> &'static std::collections::HashSet<u32> {
    static TABLE: std::sync::OnceLock<std::collections::HashSet<u32>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        use crate::ucd_norm::{COMPOSITION_EXCLUSIONS, DECOMPOSITIONS};
        DECOMPOSITIONS
            .iter()
            .filter(|(code, compat, d)| !compat && d.len() == 2 && COMPOSITION_EXCLUSIONS.binary_search(code).is_err())
            .map(|(_, _, d)| d[1])
            .collect()
    })
}

/// Is C a composing character (FULLY-NORMALIZED's test of a string's first)?
fn composing_character(c: u32) -> bool {
    ucd_ccc(c) != 0 || composing_seconds().contains(&c)
}

/// The primary composites, derived as the CL engine derives them
/// (src/text/unicode-database.lisp DERIVE-COMPOSITIONS): a canonical
/// mapping of two code points composes unless it is a listed exclusion, a
/// non-starter, or its first is one.
fn composites() -> &'static std::collections::HashMap<(u32, u32), u32> {
    static TABLE: std::sync::OnceLock<std::collections::HashMap<(u32, u32), u32>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        use crate::ucd_norm::{COMPOSITION_EXCLUSIONS, DECOMPOSITIONS};
        DECOMPOSITIONS
            .iter()
            .filter(|(code, compat, d)| !compat && d.len() == 2 && COMPOSITION_EXCLUSIONS.binary_search(code).is_err() && ucd_ccc(*code) == 0 && ucd_ccc(d[0]) == 0)
            .map(|(code, _, d)| ((d[0], d[1]), *code))
            .collect()
    })
}

fn ucd_ccc(c: u32) -> u8 {
    use crate::ucd_norm::COMBINING_CLASSES;
    COMBINING_CLASSES.binary_search_by_key(&c, |(k, _)| *k).map(|i| COMBINING_CLASSES[i].1).unwrap_or(0)
}

/// C's full decomposition, canonical or (COMPAT) compatibility, recursively.
fn ucd_decompose(c: u32, compat: bool, out: &mut Vec<u32>) {
    let s = c.wrapping_sub(S_BASE);
    if s < S_COUNT {
        out.push(L_BASE + s / N_COUNT);
        out.push(V_BASE + (s % N_COUNT) / T_COUNT);
        let t = s % T_COUNT;
        if t != 0 {
            out.push(T_BASE + t);
        }
        return;
    }
    use crate::ucd_norm::DECOMPOSITIONS;
    match DECOMPOSITIONS.binary_search_by_key(&c, |(k, _, _)| *k) {
        Ok(i) if compat || !DECOMPOSITIONS[i].1 => {
            for d in DECOMPOSITIONS[i].2 {
                ucd_decompose(*d, compat, out);
            }
        }
        _ => out.push(c),
    }
}

/// TEXT in FORM (UAX #15) over the CL engine's Unicode 15.1.0 data
/// ([`crate::ucd_norm`]) — what fn:normalize-unicode answers.
pub fn normalize(text: &str, form: Form) -> String {
    normalize_in(text, form, false).expect("an unmetered normalization is never refused")
}

/// [`normalize`] as fn:normalize-unicode runs it (cl plan-0469, decisions
/// 751 and 752): each growth of its code points asked for before it is
/// made — U+FDFA is eighteen characters in NFKD — and the deadline read
/// at every character, in the name of the builtin running.
pub fn normalize_metered(text: &str, form: Form) -> crate::error::XdmResult<String> {
    normalize_in(text, form, true)
}

const NORMALIZE: &str = "fn:normalize-unicode";

fn normalize_in(text: &str, form: Form, metered: bool) -> crate::error::XdmResult<String> {
    // the longest full decomposition in the data (U+FDFA's)
    const MOST: usize = 18;
    let ask = |bytes: usize| if metered { crate::metered::ask_running(bytes, NORMALIZE) } else { Ok(()) };
    let due = |units: usize| if metered { crate::metered::due_running(units, NORMALIZE) } else { Ok(()) };
    if form == Form::FullyNormalized {
        return match text.chars().next() {
            Some(first) if composing_character(first as u32) => normalize_in(&format!(" {text}"), Form::Nfc, metered),
            _ => normalize_in(text, Form::Nfc, metered),
        };
    }
    let compat = matches!(form, Form::Nfkc | Form::Nfkd);
    ask(4 * text.len())?;
    let mut cps: Vec<u32> = Vec::with_capacity(text.len());
    for (i, ch) in text.chars().enumerate() {
        if cps.len() + MOST > cps.capacity() {
            ask(4 * cps.capacity().max(MOST))?;
            cps.reserve(cps.capacity().max(MOST));
        }
        if i % crate::metered::STRIDE == 0 {
            due(crate::metered::STRIDE)?;
        }
        ucd_decompose(ch as u32, compat, &mut cps);
    }
    // canonical ordering: each run of non-starters by combining class
    let mut i = 0;
    while i < cps.len() {
        if ucd_ccc(cps[i]) == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < cps.len() && ucd_ccc(cps[i]) != 0 {
            i += 1;
        }
        due(i - start)?;
        cps[start..i].sort_by_key(|c| ucd_ccc(*c));
    }
    if matches!(form, Form::Nfc | Form::Nfkc) {
        let table = composites();
        ask(4 * cps.len())?;
        let mut out: Vec<u32> = Vec::with_capacity(cps.len());
        let mut starter: Option<usize> = None;
        let mut last_ccc: i32 = -1;
        for (i, c) in cps.into_iter().enumerate() {
            if i % crate::metered::STRIDE == 0 {
                due(crate::metered::STRIDE)?;
            }
            let cc = ucd_ccc(c) as i32;
            if let Some(si) = starter {
                // blocked when an intervening character has a class as high
                // or is a starter
                let blocked = last_ccc != -1 && (last_ccc >= cc || last_ccc == 0);
                if !blocked || (last_ccc == -1) {
                    let s = out[si];
                    let hangul = {
                        let l = s.wrapping_sub(L_BASE);
                        let v = c.wrapping_sub(V_BASE);
                        let sv = s.wrapping_sub(S_BASE);
                        let t = c.wrapping_sub(T_BASE);
                        if l < L_COUNT && v < V_COUNT {
                            Some(S_BASE + (l * V_COUNT + v) * T_COUNT)
                        } else if sv < S_COUNT && sv % T_COUNT == 0 && t > 0 && t < T_COUNT {
                            Some(s + t)
                        } else {
                            None
                        }
                    };
                    if let Some(comp) = hangul.or_else(|| table.get(&(s, c)).copied()) {
                        out[si] = comp;
                        continue;
                    }
                }
            }
            if cc == 0 {
                starter = Some(out.len());
                last_ccc = -1;
            } else {
                last_ccc = cc;
            }
            out.push(c);
        }
        cps = out;
    }
    ask(4 * cps.len())?;
    Ok(cps.into_iter().filter_map(char::from_u32).collect())
}

#[cfg(test)]
mod normalize_tests {
    use super::{normalize, Form};

    #[test]
    fn the_four_forms() {
        // é composed and decomposed; ﬁ's compatibility decomposition; Hangul
        assert_eq!(normalize("e\u{301}", Form::Nfc), "\u{e9}");
        assert_eq!(normalize("\u{e9}", Form::Nfd), "e\u{301}");
        assert_eq!(normalize("\u{fb01}", Form::Nfkc), "fi");
        assert_eq!(normalize("\u{fb01}", Form::Nfc), "\u{fb01}");
        assert_eq!(normalize("\u{ac00}", Form::Nfd), "\u{1100}\u{1161}");
        assert_eq!(normalize("\u{1100}\u{1161}", Form::Nfc), "\u{ac00}");
        // canonical ordering, then composition past a lower class
        assert_eq!(normalize("a\u{323}\u{302}", Form::Nfc), normalize("a\u{302}\u{323}", Form::Nfc));
    }
}
