//! CLDR rule-based number format (RBNF): number words for
//! fn:format-integer's $language (and xsl:number's lang=), interpreted
//! over CLDR's own rules (crate::rbnf_data, generated from the CL
//! engine's vendored data/cldr by tools/emit-cldr-rbnf.py) rather than
//! written by hand per language (plan-0025 S3).
//!
//! A port of the CL engine's src/fn/rbnf.lisp, function by function, so
//! the two spell alike: ICU's RuleBasedNumberFormat semantics, which the
//! LDML specification defers to (ICU 78's nfrule.cpp / nfsubs.cpp /
//! nfrs.cpp where its documentation is silent). Integers only: the
//! consumers format integers. The rule-set choice is the engine's too
//! (RBNF-RULE-SET-FOR, Saxon's defaults and `-x-` codes).

use crate::rbnf_data::{LOCALES, NUMBER_SYMBOLS, PLURALS};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

// ---- plural rules (CLDR supplemental plurals.xml / ordinals.xml) ------

/// Is VALUE in LIST, comma-separated integers and A..B ranges?
fn in_range_list(value: i128, list: &str) -> bool {
    list.split(',').any(|item| match item.find("..") {
        Some(dots) => {
            let (a, b) = (item[..dots].parse::<i128>(), item[dots + 2..].parse::<i128>());
            matches!((a, b), (Ok(a), Ok(b)) if a <= value && value <= b)
        }
        None => item.parse::<i128>().is_ok_and(|v| v == value),
    })
}

/// Operand NAME of the integer N: n and i its magnitude; v, w, f, t, c
/// and e are 0 for an integer (LDML Part 3, "Plural Operand Meanings").
fn operand(name: &str, n: i128) -> i128 {
    match name {
        "n" | "i" => n.abs(),
        _ => 0,
    }
}

/// Does the relation TOKENS (OPERAND [% M] (= | !=) LIST) hold for N?
fn relation(tokens: &[&str], n: i128) -> bool {
    let Some((op_name, mut rest)) = tokens.split_first() else { return false };
    let mut value = operand(op_name, n);
    if rest.first() == Some(&"%") && rest.len() >= 2 {
        let m: i128 = rest[1].parse().unwrap_or(1);
        value = value.rem_euclid(m);
        rest = &rest[2..];
    }
    match rest {
        [op, list] => {
            let inside = in_range_list(value, list);
            if *op == "=" { inside } else { !inside }
        }
        _ => false,
    }
}

/// Does CONDITION hold for N? `or` binds looser than `and`; the empty
/// condition (the `other` category's) always holds.
fn condition(text: &str, n: i128) -> bool {
    let tokens: Vec<&str> = text.split(' ').filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return true;
    }
    tokens.split(|t| *t == "or").any(|conj| conj.split(|t| *t == "and").all(|rel| relation(rel, n)))
}

fn language(locale: &str) -> &str {
    locale.split('_').next().unwrap_or(locale)
}

/// The CLDR plural category of the integer N for KIND ("cardinal" or
/// "ordinal") in LOCALE, falling back to its language, then root.
pub fn plural_category(n: i128, kind: &str, locale: &str) -> &'static str {
    let rules = |loc: &str| PLURALS.iter().rev().find(|(k, l, _)| *k == kind && *l == loc).map(|(_, _, r)| *r);
    let Some(rules) = rules(locale).or_else(|| rules(language(locale))).or_else(|| rules("root")) else { return "other" };
    rules.iter().find(|(_, c)| condition(c, n)).map(|(cat, _)| *cat).unwrap_or("other")
}

// ---- rules -------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Target {
    /// The owning rule set (an empty descriptor).
    Own,
    RuleSet(String),
    /// A decimal pattern (`#,##0`).
    Pattern(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Seg {
    Text(String),
    /// ←…← : the quotient by the rule's divisor.
    Multiplier(Target),
    /// →…→ : the remainder.
    Modulus(Target),
    /// =…= : the number itself.
    Same(Target),
    /// →→→ : the remainder through the preceding rule (ICU's >>>).
    Predecessor,
    /// $(type,cat{text}…)$ : the plural form of the quotient.
    Plural(String, Vec<(String, String)>),
}

#[derive(Debug)]
struct Rule {
    base: i128,
    divisor: i128,
    body: Vec<Seg>,
    predecessor: Option<usize>,
}

#[derive(Debug)]
struct RuleSet {
    name: &'static str,
    rules: Vec<Rule>,
    negative: Option<Rule>,
    private: bool,
}

/// The highest power RADIX can be raised to and stay at or below BASE
/// (ICU's NFRule::expectedExponent, in integers).
fn exponent(base: i128, radix: i128) -> u32 {
    if base < 1 {
        return 0;
    }
    let mut e = 0u32;
    while radix.checked_pow(e + 1).is_some_and(|p| p <= base) {
        e += 1;
    }
    e
}

fn target(descriptor: &str) -> Target {
    if descriptor.is_empty() {
        Target::Own
    } else if descriptor.starts_with('%') {
        Target::RuleSet(descriptor.trim_start_matches('%').to_string())
    } else {
        Target::Pattern(descriptor.to_string())
    }
}

fn position(text: &[char], c: char, from: usize) -> Option<usize> {
    text.get(from..)?.iter().position(|&x| x == c).map(|p| p + from)
}

/// The `$(type,cat{…}cat{…})$` at START of TEXT: (segment, end).
fn parse_plural(text: &[char], start: usize) -> (Seg, usize) {
    let comma = position(text, ',', start).unwrap_or(text.len());
    let close = (start..text.len().saturating_sub(1)).find(|&i| text[i] == ')' && text[i + 1] == '$').unwrap_or(text.len());
    let kind: String = text[(start + 2).min(comma)..comma].iter().collect();
    let mut forms = Vec::new();
    let mut i = comma + 1;
    while i < close {
        let (Some(open), Some(end)) = (position(text, '{', i), position(text, '}', i)) else { break };
        let end = position(text, '}', open).unwrap_or(end);
        let cat: String = text[i..open].iter().collect();
        forms.push((cat.trim_matches(' ').to_string(), text[open + 1..end].iter().collect()));
        i = end + 1;
    }
    (Seg::Plural(kind, forms), close + 2)
}

/// A rule body (its leading apostrophe and trailing `;` gone) as
/// segments. ← and → are CLDR's spelling of ICU's < and >.
fn parse_body(text: &str) -> Vec<Seg> {
    let t: Vec<char> = text.chars().collect();
    let n = t.len();
    let mut segs = Vec::new();
    let mut lit = String::new();
    let mut i = 0;
    while i < n {
        let c = t[i];
        if c == '$' && i + 1 < n && t[i + 1] == '(' {
            if !lit.is_empty() {
                segs.push(Seg::Text(std::mem::take(&mut lit)));
            }
            let (seg, end) = parse_plural(&t, i);
            segs.push(seg);
            i = end;
        } else if matches!(c, '←' | '→' | '=') {
            if !lit.is_empty() {
                segs.push(Seg::Text(std::mem::take(&mut lit)));
            }
            let close = position(&t, c, i + 1).unwrap_or(n);
            let descriptor: String = t[i + 1..close].iter().collect();
            let triple = c == '→' && descriptor.is_empty() && close + 1 < n && t[close + 1] == '→';
            segs.push(match c {
                '←' => Seg::Multiplier(target(&descriptor)),
                '→' if triple => Seg::Predecessor,
                '→' => Seg::Modulus(target(&descriptor)),
                _ => Seg::Same(target(&descriptor)),
            });
            // ICU reads a doubled closing mark as part of the token for
            // `>>>' and a numerator's `<%name<<' only: `=a==b=' is two
            // substitutions side by side (it.xml)
            let doubled = triple || (c == '←' && close + 1 < n && t[close + 1] == '←');
            i = close + if doubled { 2 } else { 1 };
        } else {
            lit.push(c);
            i += 1;
        }
    }
    if !lit.is_empty() {
        segs.push(Seg::Text(lit));
    }
    segs
}

/// The rule text: its trailing `;` dropped, then one leading apostrophe
/// (' or ‘, U+2018, as the structured files spell it).
fn strip_body(text: &str) -> &str {
    let t = text.trim_end_matches([' ', '\n', '\t']);
    let t = t.strip_suffix(';').unwrap_or(t);
    t.strip_prefix(['\'', '\u{2018}']).unwrap_or(t)
}

/// (without, with) for a body holding `[…]` — the text omitting the
/// bracketed part (or using what follows `|` inside it) and the text
/// including it (ICU's NFRule::makeRules).
fn split_brackets(body: &str) -> Option<(String, String)> {
    let (open, close) = (body.find('[')?, body.find(']')?);
    if open >= close {
        return None;
    }
    let inside = &body[open + 1..close];
    let (before, after) = (&body[..open], &body[close + 1..]);
    let (with, without) = match inside.find('|') {
        Some(bar) => (&inside[..bar], &inside[bar + 1..]),
        None => (inside, ""),
    };
    Some((format!("{before}{without}{after}"), format!("{before}{with}{after}")))
}

fn read_rule_set(name: &'static str, private: bool, rules: &[(&str, u32, &str)]) -> RuleSet {
    let mut out: Vec<Rule> = Vec::new();
    let mut negative = None;
    let mut previous: Option<usize> = None;
    for &(value, radix, text) in rules {
        let body = strip_body(text);
        if value == "-x" {
            // ICU: a negative rule's `>>' is the number's magnitude, so it
            // reads as the number itself, which format hands it negated
            let body = parse_body(body)
                .into_iter()
                .map(|s| match s {
                    Seg::Modulus(t) => Seg::Same(t),
                    s => s,
                })
                .collect();
            negative = Some(Rule { base: -1, divisor: 1, body, predecessor: None });
            continue;
        }
        let Ok(base) = value.parse::<i128>() else { continue };
        let radix = radix as i128;
        let divisor = radix.pow(exponent(base, radix));
        let mut add = |base: i128, text: &str| out.push(Rule { base, divisor, body: parse_body(text), predecessor: previous });
        // ICU: split only when BASE is positive and a multiple of the
        // divisor; the rule without the bracket text keeps BASE, the one
        // with it takes BASE+1. At base 0 the bracket text is there.
        match split_brackets(body) {
            Some((without, with)) if base > 0 && base % divisor == 0 => {
                add(base, &without);
                add(base + 1, &with);
            }
            Some((_, with)) => add(base, &with),
            None => add(base, body),
        }
        previous = Some(out.len() - 1);
    }
    RuleSet { name, rules: out, negative, private }
}

/// A locale's rule sets, in CLDR's document order.
struct Locale {
    sets: Vec<RuleSet>,
}

impl Locale {
    fn set(&self, name: &str) -> Option<&RuleSet> {
        self.sets.iter().find(|s| s.name == name)
    }
}

thread_local! {
    static READ: RefCell<HashMap<&'static str, Rc<Locale>>> = RefCell::new(HashMap::new());
}

/// LOCALE's rule sets, read once; None where CLDR has no rbnf file for
/// it. A file with none (nb) is a locale with no sets, not None.
fn locale(name: &str) -> Option<Rc<Locale>> {
    let (key, sets) = LOCALES.iter().find(|(l, _)| *l == name)?;
    Some(READ.with(|r| {
        r.borrow_mut()
            .entry(key)
            .or_insert_with(|| Rc::new(Locale { sets: sets.iter().map(|(n, p, rules)| read_rule_set(n, *p, rules)).collect() }))
            .clone()
    }))
}

// ---- formatting --------------------------------------------------------

/// ICU's RECURSION_LIMIT.
const RECURSION_LIMIT: u32 = 64;

/// An error in the data or past the recursion limit.
#[derive(Debug, PartialEq)]
pub struct RbnfError(pub String);

/// The rule of SET that formats the non-negative N: the highest base at
/// or below N, or its predecessor where ICU rolls back
/// (NFRule::shouldRollBack: a modulus substitution, N a multiple of the
/// divisor, the base not).
fn find_rule(set: &RuleSet, n: i128) -> Result<&Rule, RbnfError> {
    let pos = set.rules.iter().rposition(|r| r.base <= n).ok_or_else(|| RbnfError(format!("rule set {} has no rule for {n}", set.name)))?;
    let rule = &set.rules[pos];
    let rolls_back = pos > 0
        && rule.body.iter().any(|s| matches!(s, Seg::Modulus(_) | Seg::Predecessor))
        && n % rule.divisor == 0
        && rule.base % rule.divisor != 0;
    Ok(if rolls_back { &set.rules[pos - 1] } else { rule })
}

fn number_symbols(locale: &str) -> (&'static str, &'static str) {
    let find = |l: &str| NUMBER_SYMBOLS.iter().find(|(n, _, _)| *n == l).map(|(_, g, d)| (*g, *d));
    find(locale).or_else(|| find(language(locale))).or_else(|| find("root")).unwrap_or((",", "0123456789"))
}

/// N by the decimal PATTERN a substitution names, in LOCALE's symbols:
/// at least as many digits as the integer part has zeros, grouped when
/// it has a `,` (the primary group after the last comma, the secondary
/// between the last two).
fn pattern(p: &str, n: i128, locale: &str) -> String {
    let (group, digits) = number_symbols(locale);
    let int: Vec<char> = p[..p.find('.').unwrap_or(p.len())].chars().collect();
    let commas: Vec<usize> = int.iter().enumerate().filter(|(_, c)| **c == ',').map(|(i, _)| i).collect();
    let primary = commas.last().map(|&last| int.len() - 1 - last);
    let secondary = if commas.len() > 1 { Some(commas[commas.len() - 1] - commas[commas.len() - 2] - 1) } else { primary };
    let zeros = int.iter().filter(|c| **c == '0').count().max(1);
    let plain = format!("{:0>zeros$}", n.unsigned_abs());
    let grouped = match (primary, secondary) {
        (Some(p), Some(s)) if p > 0 => {
            let mut groups = Vec::new();
            let mut end = plain.len();
            let mut size = p;
            while end > size {
                groups.push(&plain[end - size..end]);
                end -= size;
                size = s.max(1);
            }
            groups.push(&plain[..end]);
            groups.reverse();
            groups.join(group)
        }
        _ => plain,
    };
    let ds: Vec<char> = digits.chars().collect();
    let mapped: String = grouped.chars().map(|c| c.to_digit(10).and_then(|d| ds.get(d as usize).copied()).unwrap_or(c)).collect();
    format!("{}{mapped}", if n < 0 { "-" } else { "" })
}

fn format_with(t: &Target, n: i128, set: &RuleSet, loc: &Locale, name: &str, depth: u32) -> Result<String, RbnfError> {
    match t {
        Target::Own => format(n, set, loc, name, depth),
        Target::RuleSet(s) => format(n, loc.set(s).ok_or_else(|| RbnfError(format!("{name} has no rule set %{s}")))?, loc, name, depth),
        Target::Pattern(p) => Ok(pattern(p, n, name)),
    }
}

fn apply(rule: &Rule, n: i128, set: &RuleSet, loc: &Locale, name: &str, depth: u32) -> Result<String, RbnfError> {
    let mut out = String::new();
    let d = rule.divisor;
    for seg in &rule.body {
        match seg {
            Seg::Text(s) => out.push_str(s),
            Seg::Multiplier(t) => out.push_str(&format_with(t, n.div_euclid(d), set, loc, name, depth)?),
            Seg::Modulus(t) => out.push_str(&format_with(t, n.rem_euclid(d), set, loc, name, depth)?),
            Seg::Same(t) => out.push_str(&format_with(t, n, set, loc, name, depth)?),
            Seg::Predecessor => {
                let p = rule.predecessor.ok_or_else(|| RbnfError(format!("rule set {}: >>> with no preceding rule", set.name)))?;
                out.push_str(&apply(&set.rules[p], n.rem_euclid(d), set, loc, name, depth + 1)?);
            }
            Seg::Plural(kind, forms) => {
                let cat = plural_category(n.div_euclid(d), kind, name);
                let form = forms.iter().find(|(c, _)| c == cat).or_else(|| forms.iter().find(|(c, _)| c == "other"));
                out.push_str(form.map(|(_, t)| t.as_str()).unwrap_or(""));
            }
        }
    }
    Ok(out)
}

fn format(n: i128, set: &RuleSet, loc: &Locale, name: &str, depth: u32) -> Result<String, RbnfError> {
    if depth > RECURSION_LIMIT {
        return Err(RbnfError(format!("rule set {} recursed past {RECURSION_LIMIT} levels", set.name)));
    }
    match &set.negative {
        // a negative rule's `>>' is the magnitude: a SAME of -N
        Some(neg) if n < 0 => apply(neg, -n, set, loc, name, depth + 1),
        // with no `-x' rule ICU chooses the rule as if N were positive
        // and applies it to N itself
        _ => apply(find_rule(set, n.abs())?, n, set, loc, name, depth + 1),
    }
}

/// N spelled by LOCALE's public or private RULE_SET (a name without
/// `%`), or None when LOCALE has no such rule set.
pub fn rbnf_format(n: i128, locale_name: &str, rule_set: &str) -> Option<Result<String, RbnfError>> {
    let loc = locale(locale_name)?;
    let set = loc.set(rule_set)?;
    Some(format(n, set, &loc, locale_name, 0))
}

// ---- choosing a locale and a rule set ------------------------------------

/// The CLDR locale an xs:language falls back to — the tag (BCP 47 cased,
/// `de-CH` → de_CH), then its language — or None; and the code of a
/// Saxon-style private-use subtag (`ru-x-som` → "som").
pub fn rbnf_locale(lang: &str) -> (Option<&'static str>, Option<String>) {
    let mut subtags: Vec<String> = lang.replace('-', "_").split('_').map(str::to_string).collect();
    let mut code = None;
    if let Some(x) = subtags.iter().position(|s| s.eq_ignore_ascii_case("x")) {
        code = subtags.get(x + 1).map(|c| c.to_lowercase());
        subtags.truncate(x);
    }
    let mut parts = Vec::new();
    for (i, s) in subtags.iter().enumerate() {
        parts.push(if i == 0 {
            s.to_lowercase()
        } else if s.chars().count() == 4 {
            let mut cs = s.chars();
            cs.next().map(|c| c.to_uppercase().collect::<String>() + &cs.as_str().to_lowercase()).unwrap_or_default()
        } else {
            s.to_uppercase()
        });
    }
    let tag = parts.join("_");
    let found = [tag.as_str(), language(&tag)].into_iter().find_map(|t| LOCALES.iter().find(|(l, _)| *l == t).map(|(l, _)| *l));
    (found, code)
}

/// The public rule set DETAIL names: `%name` when the locale has it; an
/// ending `-a` (feminine), `-o` (masculine), or German's `-er` `-es`
/// `-en` `-em` (spellout-…-r / -s / -n / -m).
fn named_set(has: &dyn Fn(&str) -> Option<&'static str>, ordinal: bool, detail: &str) -> Option<&'static str> {
    if let Some(name) = detail.strip_prefix('%') {
        return has(name.trim_start_matches('%'));
    }
    let chars: Vec<char> = detail.chars().collect();
    if chars.len() > 1 && chars[0] == '-' {
        let kind = if ordinal { "spellout-ordinal" } else { "spellout-cardinal" };
        return match detail {
            "-a" => has(&format!("{kind}-feminine")),
            "-o" => has(&format!("{kind}-masculine")),
            _ if chars.len() > 2 => has(&format!("{kind}-{}", chars[chars.len() - 1])),
            _ => None,
        };
    }
    None
}

/// The public set a Saxon private-use CODE names: the first, in CLDR's
/// order, whose words' initials spell it.
fn code_set(has: &dyn Fn(&str) -> Option<&'static str>, loc: &Locale, code: &str) -> Option<&'static str> {
    loc.sets.iter().map(|s| s.name).find(|name| has(name).is_some() && name.split('-').filter_map(|w| w.chars().next()).collect::<String>() == code)
}

/// The default public set for a cardinal or an ordinal: Saxon's order,
/// spellout-numbering first for a cardinal.
fn default_set(has: &dyn Fn(&str) -> Option<&'static str>, ordinal: bool) -> Option<&'static str> {
    let ordinals = ["spellout-ordinal-verbose", "spellout-ordinal", "spellout-ordinal-native", "spellout-ordinal-neuter", "spellout-ordinal-feminine", "spellout-ordinal-masculine"];
    let cardinals = ["spellout-numbering", "spellout-cardinal-verbose", "spellout-cardinal", "spellout-cardinal-native", "spellout-cardinal-neuter", "spellout-cardinal-feminine", "spellout-cardinal-masculine"];
    (if ordinal { ordinals.iter().find_map(|n| has(n)) } else { None }).or_else(|| cardinals.iter().find_map(|n| has(n)))
}

/// The name of LOCALE's PUBLIC rule set for a cardinal or an ORDINAL:
/// DETAIL's (a c(…) / o(…) string), else CODE's, else the default — the
/// kind a `%name` the locale lacks says, not the modifier's.
pub fn rbnf_rule_set_for(locale_name: &str, ordinal: bool, detail: Option<&str>, code: Option<&str>) -> Option<&'static str> {
    let loc = locale(locale_name)?;
    let has = |name: &str| loc.set(name).filter(|s| !s.private).map(|s| s.name);
    let detail = detail.filter(|d| !d.is_empty());
    detail
        .and_then(|d| named_set(&has, ordinal, d))
        .or_else(|| code.and_then(|c| code_set(&has, &loc, c)))
        .or_else(|| default_set(&has, detail.filter(|d| d.starts_with('%')).map_or(ordinal, |d| d.contains("ordinal"))))
}

/// S upper-cased, ß as SS (Unicode's full mapping; German DREISSIG).
fn upcase_words(s: &str) -> String {
    s.replace('ß', "SS").chars().map(|c| { let mut u = c.to_uppercase(); match (u.next(), u.next()) { (Some(x), None) => x, _ => c } }).collect()
}

/// S with the first letter of each space-separated word upper-cased.
fn title_case_words(s: &str) -> String {
    let mut prev = ' ';
    s.chars()
        .map(|c| {
            let out = if prev == ' ' { let mut u = c.to_uppercase(); match (u.next(), u.next()) { (Some(x), None) => x, _ => c } } else { c };
            prev = c;
            out
        })
        .collect()
}

/// N in words in LANG cased by TOKEN (w, W, Ww), or None where the CL
/// engine falls back to its English hand table: English without a `-x-`
/// code, a language CLDR has no rules for, a locale with no spellout
/// set. ORDINAL is the o(…) string (or Some("") for a bare `o`), DETAIL a
/// c(…) string (the engine's INT-WORDS-IN-LANGUAGE).
pub fn words_in_language(n: i128, token: &str, lang: &str, ordinal: Option<&str>, detail: Option<&str>) -> Option<Result<String, RbnfError>> {
    if lang.is_empty() {
        return None;
    }
    let (locale_name, code) = rbnf_locale(lang);
    let locale_name = locale_name?;
    let english = lang.chars().take(2).collect::<String>().eq_ignore_ascii_case("en");
    if english && code.is_none() {
        return None;
    }
    // the o(…) string when there is one, else the c(…) one — for a bare
    // `o' too, as the engine passes it
    let detail = match ordinal {
        Some(o) if !o.is_empty() => Some(o),
        _ => detail,
    };
    let set = rbnf_rule_set_for(locale_name, ordinal.is_some(), detail, code.as_deref())?;
    let words = match rbnf_format(n, locale_name, set)? {
        Ok(w) => w,
        Err(e) => return Some(Err(e)),
    };
    Some(Ok(match token {
        "w" => words,
        "W" => upcase_words(&words),
        _ => title_case_words(&words),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(n: i128, token: &str, lang: &str, ordinal: Option<&str>, detail: Option<&str>) -> String {
        words_in_language(n, token, lang, ordinal, detail).expect("a CLDR language").unwrap()
    }

    /// QT3's five (format-integer-032, -032-fr, -032-it, -065, -066), the
    /// spellings the CL engine gives.
    #[test]
    fn the_five_qt3_spellings() {
        assert_eq!(w(1, "Ww", "de", Some("-er"), None), "Erster");
        assert_eq!(w(2, "Ww", "fr", Some(""), None), "Deuxième");
        assert_eq!(w(5, "Ww", "it", Some("-o"), None), "Quinto");
        assert_eq!(w(5, "Ww", "it", Some("-a"), None), "Quinta");
        assert_eq!(w(20, "Ww", "de", Some("%spellout-ordinal"), None), "Zwanzigste");
        assert_eq!(w(5, "Ww", "it", Some("%spellout-ordinal-masculine"), None), "Quinto");
        assert_eq!(w(5, "Ww", "it", Some("%spellout-ordinal-feminine"), None), "Quinta");
    }

    /// Rules the five do not reach: plural forms, the predecessor rule,
    /// brackets, negatives, a decimal pattern past the words, casing.
    #[test]
    fn the_interpreter_beyond_the_five() {
        // German cardinal default is spellout-numbering: eins, not ein
        assert_eq!(w(1, "w", "de", None, None), "eins");
        assert_eq!(w(21, "w", "de", None, None), "ein\u{ad}und\u{ad}zwanzig");
        assert_eq!(w(30, "W", "de", None, None), "DREISSIG");
        assert_eq!(w(1001, "w", "fr", None, None), "mille un");
        assert_eq!(w(80, "w", "fr", None, None), "quatre-vingts");
        assert_eq!(w(21, "w", "fr", None, None), "vingt-et-un");
        assert_eq!(w(-3, "w", "fr", None, None), "moins trois");
        // Russian plural forms of the thousands
        assert_eq!(w(2000, "w", "ru", None, None), "две тысячи");
        assert_eq!(w(5000, "w", "ru", None, None), "пять тысяч");
        // English by name only with a code: en-x-sc is spellout-cardinal
        assert_eq!(words_in_language(101, "w", "en", None, None), None);
        assert_eq!(w(101, "w", "en-x-sc", None, None), "one hundred one");
        // no rules: the English hand table's language
        assert_eq!(words_in_language(1, "w", "xx", None, None), None);
        assert_eq!(words_in_language(1, "w", "nb", None, None), None, "nb's file has no rule sets");
    }

    #[test]
    fn plural_categories_from_cldr() {
        assert_eq!(plural_category(1, "cardinal", "de"), "one");
        assert_eq!(plural_category(2, "cardinal", "de"), "other");
        assert_eq!(plural_category(22, "cardinal", "ru"), "few");
        assert_eq!(plural_category(11, "cardinal", "ru"), "many");
        assert_eq!(plural_category(2, "ordinal", "sv"), "one");
        assert_eq!(plural_category(12, "ordinal", "sv"), "other");
    }

    #[test]
    fn a_locale_tag_is_cased_and_falls_back() {
        assert_eq!(rbnf_locale("de-CH"), (Some("de_CH"), None));
        assert_eq!(rbnf_locale("DE"), (Some("de"), None));
        assert_eq!(rbnf_locale("de-AT"), (Some("de"), None));
        assert_eq!(rbnf_locale("ru-x-som"), (Some("ru"), Some("som".into())));
        assert_eq!(rbnf_locale("zz"), (None, None));
    }
}
