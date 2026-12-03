//! XPath regular expressions (F&O 3.1 §5.6): the dialect TRANSLATED into
//! the syntax `fancy-regex` reads, and the functions over it — fn:matches,
//! fn:replace, fn:tokenize, xsl:analyze-string's segmentation and
//! fn:regex-group with its dynamically scoped captured substrings.
//!
//! WHY A TRANSLATOR AND NOT A PASS-THROUGH. The two languages overlap
//! without either containing the other:
//!
//! - XPath has what the crate lacks: `\i` `\c` (XML name characters),
//!   class SUBTRACTION `[a-z-[aeiou]]`, and a case-insensitive mode that
//!   leaves `\p{Lu}` alone ("All other constructs are unaffected by the i
//!   flag", F&O 3.1 §5.6.2) — the crate's `(?i)` would fold it.
//! - The crate has what XPath refuses: `\b`, `\A`, `\x41`, `[[:alpha:]]`,
//!   `(?i)`, lookaround. Each is FORX0002, so every pattern is PARSED here
//!   by XPath's grammar first — the port of the engine's
//!   `src/regex/parser.lisp`, its rules and its refusals.
//! - Shared syntax means different things: `.` excludes CR as well as LF
//!   without the s flag; `\s` is exactly space, tab, LF, CR; `\w` is
//!   `[^\p{P}\p{Z}\p{C}]`; the x flag strips white space but has no `#`
//!   comments and keeps white space inside a character class.
//!
//! So the output is conservative crate syntax: every literal a `\x{..}`
//! escape or a class of its case variants, every construct explicit, no
//! inline flags but `(?s:.)` and `(?m:$)` (multi-line `^` a look-around
//! that skips a final newline), and back-references as
//! `(?:\N)` — NEVER `\g<N>`, which fancy-regex reads as a subroutine call.
//!
//! WHY FANCY-REGEX. It parses the crate syntax plus back-references, and a
//! pattern without one it hands wholesale to the `regex` crate (linear
//! time); one with a back-reference runs on its backtracking VM, which
//! still delegates the non-fancy sub-expressions (docs.rs fancy-regex).
//! That is the engine's own routing (heddle's `regex-routing-info`), one
//! level finer. [`Compiled::has_backrefs`] says which the pattern needed.

use std::cell::RefCell;
use crate::rt::coerce;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::error::{XdmError, XdmResult};
use crate::rt::{boolean, string, string_arg, string_arg_one, Item, Seq};
use crate::value::AtomicValue;

// ---- flags ------------------------------------------------------------

#[derive(Clone, Copy, Default, Debug)]
struct Flags {
    i: bool,
    m: bool,
    s: bool,
    x: bool,
    q: bool,
}

/// F&O 3.1 §5.6.2: the flags string, any of `smixq`; anything else is
/// FORX0001.
fn parse_flags(flags: &str) -> XdmResult<Flags> {
    let mut f = Flags::default();
    for c in flags.chars() {
        match c {
            'i' => f.i = true,
            'm' => f.m = true,
            's' => f.s = true,
            'x' => f.x = true,
            'q' => f.q = true,
            _ => return Err(XdmError::new("FORX0001", format!("invalid regular expression flag '{c}'"))),
        }
    }
    Ok(f)
}

fn bad(msg: impl Into<String>) -> XdmError {
    XdmError::new("FORX0002", msg.into())
}

// ---- case variants (the i flag) ---------------------------------------

/// C2 is a case-variant of C1 when `lower-case(C1) eq lower-case(C2)` or
/// `upper-case(C1) eq upper-case(C2)` (F&O 3.1 §5.6.2), over the kernel's
/// own case tables — the ones fn:lower-case and fn:upper-case use.
fn variant_index() -> &'static (HashMap<String, Vec<char>>, HashMap<String, Vec<char>>) {
    static INDEX: OnceLock<(HashMap<String, Vec<char>>, HashMap<String, Vec<char>>)> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut lower: HashMap<String, Vec<char>> = HashMap::new();
        let mut upper: HashMap<String, Vec<char>> = HashMap::new();
        for cp in 0..=0x10FFFFu32 {
            let Some(c) = char::from_u32(cp) else { continue };
            let s = c.to_string();
            let l = crate::unicode::lower_case(&s);
            let u = crate::unicode::upper_case(&s);
            if l != s || u != s {
                lower.entry(l).or_default().push(c);
                upper.entry(u).or_default().push(c);
            }
        }
        (lower, upper)
    })
}

fn case_variants(c: char) -> Vec<char> {
    let (lower, upper) = variant_index();
    let s = c.to_string();
    let mut out = vec![c];
    for key in [crate::unicode::lower_case(&s), crate::unicode::upper_case(&s)] {
        if let Some(k) = key.chars().next() {
            if key.chars().count() == 1 && !out.contains(&k) {
                out.push(k);
            }
        }
    }
    for list in [lower.get(&crate::unicode::lower_case(&s)), upper.get(&crate::unicode::upper_case(&s))]
        .into_iter()
        .flatten()
    {
        for d in list {
            if !out.contains(d) {
                out.push(*d);
            }
        }
    }
    out
}

// ---- output helpers ---------------------------------------------------

fn hex(c: char) -> String {
    format!("\\x{{{:X}}}", c as u32)
}

/// A literal: its own escape, or under the i flag the class of its case
/// variants.
fn literal(c: char, i: bool) -> String {
    if !i {
        return hex(c);
    }
    let v = case_variants(c);
    if v.len() == 1 {
        hex(c)
    } else {
        format!("[{}]", v.iter().map(|c| hex(*c)).collect::<String>())
    }
}

/// XML NameStartChar (XML 1.0 5th ed.) — `\i`, from the engine's
/// `+name-start-char-ranges+`.
const NAME_START: &[(u32, u32)] = &[
    (0x3A, 0x3A), (0x41, 0x5A), (0x5F, 0x5F), (0x61, 0x7A), (0xC0, 0xD6), (0xD8, 0xF6),
    (0xF8, 0x2FF), (0x370, 0x37D), (0x37F, 0x1FFF), (0x200C, 0x200D), (0x2070, 0x218F),
    (0x2C00, 0x2FEF), (0x3001, 0xD7FF), (0xF900, 0xFDCF), (0xFDF0, 0xFFFD), (0x10000, 0xEFFFF),
];
/// What NameChar adds — `\c` is both.
const NAME_EXTRA: &[(u32, u32)] = &[(0x2D, 0x2E), (0x30, 0x39), (0xB7, 0xB7), (0x300, 0x36F), (0x203F, 0x2040)];

fn ranges_body(ranges: &[(u32, u32)]) -> String {
    ranges
        .iter()
        .map(|(lo, hi)| if lo == hi { format!("\\x{{{lo:X}}}") } else { format!("\\x{{{lo:X}}}-\\x{{{hi:X}}}") })
        .collect()
}

/// XSD 1.0 Appendix F's names for blocks Unicode has since renamed or
/// split, by loose name — consulted only when Blocks.txt has none of the
/// name (the CL engine's +XSD10-BLOCK-NAMES+): IsGreek is Greek and Coptic,
/// IsCombiningMarksforSymbols Combining Diacritical Marks for Symbols,
/// IsPrivateUse all three private-use ranges.
const XSD10_BLOCKS: &[(&str, &[(u32, u32)])] = &[
    ("greek", &[(0x370, 0x3FF)]),
    ("combiningmarksforsymbols", &[(0x20D0, 0x20FF)]),
    ("privateuse", &[(0xE000, 0xF8FF), (0xF0000, 0xFFFFD), (0x100000, 0x10FFFD)]),
];

/// A name compared loosely (UAX #44 LM3): case, spaces, `-` and `_` ignored.
fn loose(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, ' ' | '-' | '_')).flat_map(char::to_lowercase).collect()
}

/// The ranges of the block NAME (without `Is`), or None.
fn block_ranges(name: &str) -> Option<Vec<(u32, u32)>> {
    let key = loose(name);
    let own: Vec<(u32, u32)> = crate::blocks::BLOCKS.iter().filter(|(_, _, n)| loose(n) == key).map(|(a, b, _)| (*a, *b)).collect();
    if !own.is_empty() {
        return Some(own);
    }
    XSD10_BLOCKS.iter().find(|(n, _)| *n == key).map(|(_, r)| r.to_vec())
}

/// The XSD general categories XPath admits for `\p{…}`.
const CATEGORIES: &[&str] = &[
    "L", "Lu", "Ll", "Lt", "Lm", "Lo", "M", "Mn", "Mc", "Me", "N", "Nd", "Nl", "No", "P", "Pc",
    "Pd", "Ps", "Pe", "Pi", "Pf", "Po", "Z", "Zs", "Zl", "Zp", "S", "Sm", "Sc", "Sk", "So", "C",
    "Cc", "Cf", "Co", "Cn",
];

/// A multi-character escape, as a class ITEM (usable inside `[…]`, or
/// wrapped in one outside): `\d \s \w \i \c \p{…}` and their negations.
/// Unaffected by the i flag.
fn escape_item(kind: char, name: Option<&str>) -> XdmResult<String> {
    Ok(match kind {
        'd' => "\\p{Nd}".into(),
        'D' => "\\P{Nd}".into(),
        's' => "\\x{20}\\x{9}\\x{A}\\x{D}".into(),
        'S' => "[^\\x{20}\\x{9}\\x{A}\\x{D}]".into(),
        'w' => "[^\\p{P}\\p{Z}\\p{C}]".into(),
        'W' => "\\p{P}\\p{Z}\\p{C}".into(),
        'i' => ranges_body(NAME_START),
        'I' => format!("[^{}]", ranges_body(NAME_START)),
        'c' => format!("{}{}", ranges_body(NAME_START), ranges_body(NAME_EXTRA)),
        'C' => format!("[^{}{}]", ranges_body(NAME_START), ranges_body(NAME_EXTRA)),
        'p' | 'P' => {
            let name = name.expect("a property name");
            if let Some(block) = name.strip_prefix("Is") {
                // XSD's block escapes (\p{IsBasicLatin}): the CL engine's
                // Blocks.txt rows (crate::blocks, generated), names compared
                // loosely, then XSD 1.0's renamed ones; no such block is
                // FORX0002, as the CL engine answers
                let ranges = block_ranges(block).ok_or_else(|| bad(format!("no such Unicode block \\p{{{name}}}")))?;
                // a Rust string holds no surrogate code point: those ranges
                // match nothing here, as nothing can be matched in them
                let scalar: Vec<(u32, u32)> = ranges.into_iter().filter(|(lo, _)| !(0xD800..=0xDFFF).contains(lo)).collect();
                let body = ranges_body(&scalar);
                return Ok(match (kind, body.is_empty()) {
                    ('p', false) => body,
                    ('p', true) => "[^\\x{0}-\\x{10FFFF}]".into(),
                    (_, false) => format!("[^{body}]"),
                    (_, true) => "\\x{0}-\\x{10FFFF}".into(),
                });
            }
            if !CATEGORIES.contains(&name) {
                return Err(bad(format!("no such Unicode property \\p{{{name}}}")));
            }
            format!("\\{kind}{{{name}}}")
        }
        _ => unreachable!("an escape kind"),
    })
}

// ---- the translator -----------------------------------------------------

/// The complete set of single-character escapes (XSD Part 2 Appendix F
/// SingleCharEsc, plus `\$`).
const SINGLE_CHAR_ESCAPES: &str = "nrt\\|.?*+(){}-[]^$";

struct Translator {
    chars: Vec<char>,
    pos: usize,
    flags: Flags,
    groups: usize,
    closed: Vec<usize>,
    backrefs: bool,
    /// Counted repetitions go to fancy-regex's own VM, which counts
    /// (RepeatGr), not to its delegate, which unrolls: see `compile`.
    counting: bool,
    /// Inside a lookbehind assertion (spec:fn-40#regex-positive-lookbehind “Positive Lookbehind Assertions”): each alternative
    /// single-character constructs alone — no quantifier, no parentheses,
    /// no anchor, no back-reference — else FORX0002 (cl plan-0666).
    lookbehind: bool,
}

/// The x flag: white space (#x9 #xA #xD #x20) removed, except inside a
/// character class expression (F&O 3.1 §5.6.2). No comments.
fn strip_x(pattern: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut escaped = false;
    for c in pattern.chars() {
        let space = matches!(c, ' ' | '\t' | '\n' | '\r');
        if space && depth == 0 {
            continue;
        }
        out.push(c);
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '[' {
            depth += 1;
        } else if c == ']' && depth > 0 {
            depth -= 1;
        }
    }
    out
}

impl Translator {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn peek_at(&self, k: usize) -> Option<char> {
        self.chars.get(self.pos + k).copied()
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }
    fn expect(&mut self, c: char) -> XdmResult<()> {
        if self.next() == Some(c) {
            Ok(())
        } else {
            Err(bad(format!("expected '{c}' at position {}", self.pos)))
        }
    }

    fn alternation(&mut self) -> XdmResult<String> {
        let mut out = self.branch()?;
        while self.peek() == Some('|') {
            self.pos += 1;
            out.push('|');
            out.push_str(&self.branch()?);
        }
        Ok(out)
    }

    fn branch(&mut self) -> XdmResult<String> {
        let mut out = String::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            out.push_str(&self.piece()?);
        }
        Ok(out)
    }

    fn piece(&mut self) -> XdmResult<String> {
        let atom = self.atom()?;
        if self.lookbehind && matches!(self.peek(), Some('*' | '+' | '?' | '{')) {
            return Err(bad("a lookbehind assertion's alternatives are fixed-length: no quantifier (F&O 4.0, Positive Lookbehind Assertions)"));
        }
        let (min, max) = match self.peek() {
            Some('*') => { self.pos += 1; (0, None) }
            Some('+') => { self.pos += 1; (1, None) }
            Some('?') => { self.pos += 1; (0, Some(1)) }
            Some('{') => {
                self.pos += 1;
                let min = self.integer()?;
                let max = match self.next() {
                    Some('}') => Some(min),
                    Some(',') => {
                        if self.peek().map_or(false, |c| c.is_ascii_digit()) {
                            let m = self.integer()?;
                            self.expect('}')?;
                            Some(m)
                        } else {
                            self.expect('}')?;
                            None
                        }
                    }
                    _ => return Err(bad("malformed quantifier")),
                };
                if let Some(m) = max {
                    if m < min {
                        return Err(bad(format!("quantifier {{{min},{m}}} has its bounds reversed")));
                    }
                }
                (min, max)
            }
            _ => return Ok(atom),
        };
        let counted = self.chars[self.pos - 1] == '}';
        let lazy = if self.peek() == Some('?') { self.pos += 1; "?" } else { "" };
        let quant = match (min, max) {
            (0, None) => "*".to_string(),
            (1, None) => "+".to_string(),
            (0, Some(1)) => "?".to_string(),
            (n, None) => format!("{{{n},}}"),
            (n, Some(m)) if n == m => format!("{{{n}}}"),
            (n, Some(m)) => format!("{{{n},{m}}}"),
        };
        // an always-true empty lookahead makes the atom one the VM runs
        // itself (fancy-regex's "hard" expressions): the same language
        if self.counting && counted {
            return Ok(format!("(?:(?=){atom}){quant}{lazy}"));
        }
        Ok(format!("(?:{atom}){quant}{lazy}"))
    }

    fn integer(&mut self) -> XdmResult<u32> {
        let start = self.pos;
        while self.peek().map_or(false, |c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        if start == self.pos {
            return Err(bad("expected an integer in a quantifier"));
        }
        self.chars[start..self.pos]
            .iter()
            .collect::<String>()
            .parse()
            .map_err(|_| bad("quantifier bound out of range"))
    }

    fn atom(&mut self) -> XdmResult<String> {
        let c = self.peek().ok_or_else(|| bad("unexpected end of pattern"))?;
        if self.lookbehind && (matches!(c, '(' | '^' | '$') || (c == '\\' && self.chars.get(self.pos + 1).is_some_and(|d| d.is_ascii_digit() || *d == 'k'))) {
            return Err(bad("a lookbehind assertion's alternatives are single characters: no group, anchor or back-reference (F&O 4.0, Positive Lookbehind Assertions)"));
        }
        match c {
            '.' => {
                self.pos += 1;
                Ok(if self.flags.s { "(?s:.)".into() } else { "[^\\x{A}\\x{D}]".into() })
            }
            '^' => {
                self.pos += 1;
                // F&O 3.1 §5.6.1: in multi-line mode `^` matches at the
                // start of the string and after a newline "other than a
                // newline that is the last character in the string" — not
                // after a final newline, where `(?m:^)` would (fn-matches-26)
                Ok(if self.flags.m { "(?:\\A|(?<=\\n)(?!\\z))".into() } else { "^".into() })
            }
            '$' => {
                self.pos += 1;
                Ok(if self.flags.m { "(?m:$)".into() } else { "$".into() })
            }
            '\\' => self.escape(),
            '[' => self.class(),
            '(' => {
                self.pos += 1;
                if self.peek() == Some('?') {
                    self.pos += 1;
                    // F&O 4.0's lookahead and lookbehind assertions (`(?='
                    // `(?!' `(?<=' `(?<!'; cl plan-0666, the CL engine's
                    // plan-0421), under 4.0 alone: 3.1 has only (?:
                    if XPATH40.with(|v| v.get()) {
                        let assertion = match (self.peek(), self.chars.get(self.pos + 1).copied()) {
                            (Some('='), _) => Some("?="),
                            (Some('!'), _) => Some("?!"),
                            (Some('<'), Some('=')) => Some("?<="),
                            (Some('<'), Some('!')) => Some("?<!"),
                            _ => None,
                        };
                        if let Some(a) = assertion {
                            self.pos += a.len() - 1;
                            let outer = self.lookbehind;
                            self.lookbehind = a.starts_with("?<");
                            let body = self.alternation();
                            self.lookbehind = outer;
                            let body = body?;
                            self.expect(')')?;
                            return Ok(format!("({a}{body})"));
                        }
                    }
                    if self.peek() != Some(':') {
                        return Err(bad("'(?' is not a valid group; XPath has only (?:"));
                    }
                    self.pos += 1;
                    let body = self.alternation()?;
                    self.expect(')')?;
                    Ok(format!("(?:{body})"))
                } else {
                    self.groups += 1;
                    let idx = self.groups;
                    let body = self.alternation()?;
                    self.expect(')')?;
                    self.closed.push(idx);
                    Ok(format!("({body})"))
                }
            }
            ')' | '|' | '{' | '}' | ']' | '*' | '+' | '?' => Err(bad(format!("unexpected '{c}'"))),
            _ => {
                self.pos += 1;
                Ok(literal(c, self.flags.i))
            }
        }
    }

    /// `\p{NAME}` after the `p`/`P`: the name, white space removed.
    fn property_name(&mut self) -> XdmResult<String> {
        self.expect('{')?;
        let mut name = String::new();
        loop {
            match self.next() {
                None => return Err(bad("unterminated \\p{…}")),
                Some('}') => break,
                // white space inside \p{…} is the x flag's to remove; without
                // it the name has none (K2-MatchesFunc-7: \p{ IsBasicLatin}
                // is FORX0002)
                Some(c) if c.is_whitespace() && self.flags.x => {}
                Some(c) if c.is_whitespace() => return Err(bad("white space inside \\p{…}")),
                Some(c) => name.push(c),
            }
        }
        Ok(name)
    }

    fn escape(&mut self) -> XdmResult<String> {
        self.pos += 1; // the backslash
        let c = self.next().ok_or_else(|| bad("pattern ends with a backslash"))?;
        match c {
            'n' => Ok(literal('\n', false)),
            'r' => Ok(literal('\r', false)),
            't' => Ok(literal('\t', false)),
            'd' | 'D' | 's' | 'S' | 'w' | 'W' | 'i' | 'I' | 'c' | 'C' => Ok(format!("[{}]", escape_item(c, None)?)),
            'p' | 'P' => {
                let name = self.property_name()?;
                Ok(format!("[{}]", escape_item(c, Some(&name))?))
            }
            d if d.is_ascii_digit() => {
                // The digits taken greedily while they still name a group
                // OPENED before this point (`\176` with two groups is \1
                // then "76"); the group they name must be CLOSED — one still
                // open, as `(k\11)`'s eleventh, is FORX0002 (F&O 3.1 §5.6.1;
                // QT3 fn-matches-37, re00997)
                let mut idx = d.to_digit(10).expect("a digit") as usize;
                while let Some(n) = self.peek().and_then(|c| c.to_digit(10)) {
                    let wider = idx * 10 + n as usize;
                    if wider > self.groups {
                        break;
                    }
                    idx = wider;
                    self.pos += 1;
                }
                if !self.closed.contains(&idx) {
                    return Err(bad(format!("\\{idx} does not refer to a completed group")));
                }
                self.backrefs = true;
                // Case-blind under the i flag (F&O 3.1 §5.6.2). A group that
                // captured nothing is matched as the zero-length string
                // (F&O 3.1 §5.6.1: `If no string has been matched by the nth
                // capturing subexpression, the back-reference is interpreted
                // as matching a zero-length string'; cl plan-0666, the CL
                // engine's plan-0421) where the backtracker's own \N fails:
                // fancy-regex's conditional on the group.
                Ok(if self.flags.i { format!("(?({idx})(?i:\\{idx})|)") } else { format!("(?({idx})\\{idx}|)") })
            }
            c if SINGLE_CHAR_ESCAPES.contains(c) => Ok(literal(c, self.flags.i)),
            c => Err(bad(format!("'\\{c}' is not an escape XPath regex has"))),
        }
    }

    /// One class atom: a character, or a multi-character escape's ITEM.
    fn class_atom(&mut self) -> XdmResult<Result<char, String>> {
        let c = self.next().ok_or_else(|| bad("unterminated character class"))?;
        if c != '\\' {
            return Ok(Ok(c));
        }
        let e = self.next().ok_or_else(|| bad("class ends with a backslash"))?;
        Ok(match e {
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            'd' | 'D' | 's' | 'S' | 'w' | 'W' | 'i' | 'I' | 'c' | 'C' => Err(escape_item(e, None)?),
            'p' | 'P' => {
                let name = self.property_name()?;
                Err(escape_item(e, Some(&name))?)
            }
            e if SINGLE_CHAR_ESCAPES.contains(e) => Ok(e),
            e => return Err(bad(format!("'\\{e}' is not an escape XPath regex has"))),
        })
    }

    /// `[…]`, `[^…]`, with an optional subtraction `-[…]`.
    fn class(&mut self) -> XdmResult<String> {
        self.pos += 1; // [
        let negated = if self.peek() == Some('^') { self.pos += 1; true } else { false };
        let mut ranges: Vec<(u32, u32)> = Vec::new();
        let mut items = String::new();
        let mut members = 0;
        loop {
            match self.peek() {
                None => return Err(bad("unterminated character class")),
                Some(']') => break,
                Some('-') if self.peek_at(1) == Some('[') => break,
                Some('[') => return Err(bad("unescaped '[' inside a character class")),
                _ => {}
            }
            members += 1;
            match self.class_atom()? {
                Err(item) => items.push_str(&item),
                Ok(first) => {
                    let range = self.peek() == Some('-')
                        && !matches!(self.peek_at(1), Some('[') | Some(']') | None);
                    if range {
                        self.pos += 1;
                        match self.class_atom()? {
                            Err(_) => return Err(bad("a multi-character escape cannot end a range")),
                            Ok(last) if last < first => {
                                return Err(bad(format!("range {first}-{last} runs backwards")))
                            }
                            Ok(last) => ranges.push((first as u32, last as u32)),
                        }
                    } else {
                        ranges.push((first as u32, first as u32));
                    }
                }
            }
        }
        let mut subtracted = None;
        if self.peek() == Some('-') {
            if members == 0 {
                return Err(bad("nothing to subtract from"));
            }
            self.pos += 1;
            subtracted = Some(self.class()?);
        }
        if members == 0 {
            return Err(bad("empty character class"));
        }
        self.expect(']')?;
        if self.flags.i {
            ranges = with_case_variants(&ranges);
        }
        let body = format!("{}{}", ranges_body(&ranges), items);
        let base = format!("[{}{}]", if negated { "^" } else { "" }, body);
        Ok(match subtracted {
            Some(sub) => format!("[{base}--{sub}]"),
            None => base,
        })
    }
}

/// RANGES with every character's case variants added (a range under the i
/// flag "represents the set containing all the characters that it would
/// match in the absence of the i flag, together with their case-variants").
fn with_case_variants(ranges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut chars: Vec<u32> = Vec::new();
    for (lo, hi) in ranges {
        for cp in *lo..=*hi {
            if let Some(c) = char::from_u32(cp) {
                for v in case_variants(c) {
                    chars.push(v as u32);
                }
            }
        }
    }
    chars.sort_unstable();
    chars.dedup();
    let mut out: Vec<(u32, u32)> = Vec::new();
    for cp in chars {
        match out.last_mut() {
            Some((_, hi)) if *hi + 1 == cp => *hi = cp,
            _ => out.push((cp, cp)),
        }
    }
    out
}

/// A pattern and its flags, translated: (crate syntax, group count,
/// has back-references).
///
/// The technique: spec:doc-rust-regular-expressions#translation (implements) “XPath's dialect is translated”.
fn translate(pattern: &str, flags: Flags, counting: bool) -> XdmResult<(String, usize, bool)> {
    if flags.q {
        // q: every character literal; only i still applies.
        return Ok((pattern.chars().map(|c| literal(c, flags.i)).collect(), 0, false));
    }
    let pattern = if flags.x { strip_x(pattern) } else { pattern.to_string() };
    let mut t = Translator { chars: pattern.chars().collect(), pos: 0, flags, groups: 0, closed: Vec::new(), backrefs: false, counting, lookbehind: false };
    let out = t.alternation()?;
    if t.pos < t.chars.len() {
        return Err(bad(format!("unexpected '{}'", t.chars[t.pos])));
    }
    Ok((out, t.groups, t.backrefs))
}

// ---- compiled patterns ------------------------------------------------

/// A translated, compiled pattern.
///
/// The technique: spec:doc-rust-regular-expressions#automaton (implements) “Matching in linear time where possible”.
pub struct Compiled {
    pub regex: fancy_regex::Regex,
    pub groups: usize,
    /// Whether the pattern needed the backtracker (a back-reference) —
    /// the routing, reported.
    pub has_backrefs: bool,
}

thread_local! {
    static CACHE: RefCell<HashMap<(String, String), Rc<Compiled>>> = RefCell::new(HashMap::new());
    /// Patterns are read as F&O 4.0's (cl plan-0666: its lookaround), set
    /// by [`with_xpath40`].
    static XPATH40: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// BODY with patterns read as F&O 4.0's grammar has them when ON (a 4.0
/// static context's fn:matches, fn:replace, fn:tokenize and
/// fn:analyze-string), as 3.1's otherwise.
pub fn with_xpath40<T>(on: bool, body: impl FnOnce() -> T) -> T {
    let prev = XPATH40.with(|v| v.replace(on));
    let r = body();
    XPATH40.with(|v| v.set(prev));
    r
}

/// PATTERN under FLAGS, compiled once per thread.
pub fn compile(pattern: &str, flags: &str) -> XdmResult<Rc<Compiled>> {
    // a pattern read by 4.0's grammar is another compiled pattern
    let key = (pattern.to_string(), if XPATH40.with(|v| v.get()) { format!("{flags}\u{0}4.0") } else { flags.to_string() });
    if let Some(c) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(c);
    }
    let f = parse_flags(flags)?;
    let (syntax, groups, has_backrefs) = translate(pattern, f, false)?;
    let too_big = |e: &fancy_regex::Error| {
        let m = e.to_string();
        m.contains("NFA") || m.contains("size limit") || m.contains("too big")
    };
    let regex = match fancy_regex::Regex::new(&syntax) {
        Ok(r) => r,
        // The delegate (regex-automata) UNROLLS a counted repetition, about
        // 94 bytes a count: a{2147483647} would take some 190 GB, and no
        // size limit makes it fit (plan-0025 S4, measured). fancy-regex's
        // own backtracking VM COUNTS (RepeatGr), so a pattern the delegate
        // refuses for its size is compiled again with its counted
        // repetitions routed there — the CL engine's rule, which sends an
        // unrolling-sized count to an engine that counts (cl-ppcre; its
        // discipline-guards guard18 :EXPANSION). cbcl-matches-038.
        Err(e) if too_big(&e) => {
            let (counted, _, _) = translate(pattern, f, true)?;
            fancy_regex::Regex::new(&counted).map_err(|e| {
                if too_big(&e) {
                    XdmError::new("XTDE0000", format!("the regular expression {pattern:?} is past the crate's size limit: not implemented by the compiled tier"))
                } else {
                    bad(format!("regular expression {pattern:?} cannot be compiled: {e}"))
                }
            })?
        }
        Err(e) => return Err(bad(format!("regular expression {pattern:?} cannot be compiled: {e}"))),
    };
    let c = Rc::new(Compiled { regex, groups, has_backrefs });
    CACHE.with(|cache| cache.borrow_mut().insert(key, Rc::clone(&c)));
    Ok(c)
}

fn run_error(e: fancy_regex::Error) -> XdmError {
    XdmError::new("FORX0002", format!("regular expression evaluation failed: {e}"))
}

impl Compiled {
    pub fn is_match(&self, s: &str) -> XdmResult<bool> {
        self.regex.is_match(s).map_err(run_error)
    }

    /// Every non-overlapping match, left to right: (start, end, groups),
    /// offsets in bytes, groups[0] the whole match, None where a group did
    /// not participate.
    pub fn matches(&self, s: &str) -> XdmResult<Vec<Vec<Option<(usize, usize)>>>> {
        self.matches_for(s, "a regular expression's matches")
    }

    /// [`Compiled::matches`], each match's record asked for before it is
    /// kept, for WHAT (the builtin matching: every match is listed before
    /// the builtin reads the first; cl plan-0458).
    pub fn matches_for(&self, s: &str, what: &str) -> XdmResult<Vec<Vec<Option<(usize, usize)>>>> {
        let record = 2 * std::mem::size_of::<Vec<Option<(usize, usize)>>>() + (self.groups + 1) * std::mem::size_of::<Option<(usize, usize)>>();
        let mut out = Vec::new();
        for caps in self.regex.captures_iter(s) {
            let caps = caps.map_err(run_error)?;
            crate::metered::ask(record, what)?;
            // each match against the deadline (cl plan-0469, decision 752);
            // one attempt is bounded by the crate's own backtracking limit
            crate::metered::due(what)?;
            out.push((0..=self.groups).map(|g| caps.get(g).map(|m| (m.start(), m.end()))).collect());
        }
        Ok(out)
    }
}

// ---- the functions ----------------------------------------------------

fn flags_arg(flags: Option<&[Item<'_>]>, what: &str) -> XdmResult<String> {
    match flags {
        None => Ok(String::new()),
        Some(f) => string_arg_one(f, false, what).map(|s| s.to_string()),
    }
}

/// fn:matches (F&O 3.1 §5.6.3).
pub fn fn_matches<'d>(input: &[Item<'_>], pattern: &[Item<'_>], flags: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:matches#3");
    let input = coerce::entry_arg(sig, 0, input, compat)?;
    let pattern = coerce::entry_arg(sig, 1, pattern, compat)?;
    let flags = coerce::entry_opt(sig, 2, flags, compat)?;
    fn_matches_body(&input, &pattern, flags.as_deref(), compat)
}

/// [`fn_matches`]'s body: its arguments converted — the compiled tier's by [`fn_matches`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_matches_body<'d>(input: &[Item<'_>], pattern: &[Item<'_>], flags: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let s = string_arg(input, compat, "fn:matches argument 1")?;
    let p = string_arg_one(pattern, compat, "fn:matches argument 2")?;
    let c = compile(&p, &flags_arg(flags, "fn:matches argument 3")?)?;
    Ok(boolean(c.is_match(&s)?))
}

/// One part of a parsed replacement string: text, or a group's number.
enum Part {
    Text(String),
    Group(usize),
}

/// F&O 3.1 §5.6.4's replacement string: `\$` and `\\` escape, `$N` a group
/// — digits taken while they still name one; a `$N` naming none is the
/// zero-length string. Any other `$` or `\` is FORX0004.
fn replacement_parts(r: &str, groups: usize) -> XdmResult<Vec<Part>> {
    let chars: Vec<char> = r.chars().collect();
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' if matches!(chars.get(i + 1), Some('$') | Some('\\')) => {
                text.push(chars[i + 1]);
                i += 2;
            }
            '\\' => return Err(XdmError::new("FORX0004", format!("'\\' must be followed by '\\' or '$' in replacement {r:?}"))),
            '$' if chars.get(i + 1).map_or(false, |c| c.is_ascii_digit()) => {
                i += 1;
                let start = i;
                while chars.get(i).map_or(false, |c| c.is_ascii_digit()) {
                    i += 1;
                }
                let digits: String = chars[start..i].iter().collect();
                let used = (1..=digits.len()).rev().find(|n| digits[..*n].parse::<usize>().map_or(false, |g| g <= groups));
                if !text.is_empty() {
                    parts.push(Part::Text(std::mem::take(&mut text)));
                }
                match used {
                    Some(n) => {
                        parts.push(Part::Group(digits[..n].parse().expect("digits")));
                        text.push_str(&digits[n..]);
                    }
                    None => text.push_str(&digits[1..]),
                }
            }
            '$' => return Err(XdmError::new("FORX0004", format!("'$' must be followed by a digit in replacement {r:?}"))),
            c => {
                text.push(c);
                i += 1;
            }
        }
    }
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    Ok(parts)
}

/// fn:replace (F&O 3.1 §5.6.4). A pattern matching the zero-length string
/// is FORX0003; under the q flag the replacement is taken literally.
pub fn fn_replace<'d>(input: &[Item<'_>], pattern: &[Item<'_>], replacement: &[Item<'_>], flags: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:replace#4");
    let input = coerce::entry_arg(sig, 0, input, compat)?;
    let pattern = coerce::entry_arg(sig, 1, pattern, compat)?;
    let replacement = coerce::entry_arg(sig, 2, replacement, compat)?;
    let flags = coerce::entry_opt(sig, 3, flags, compat)?;
    fn_replace_body(&input, &pattern, &replacement, flags.as_deref(), compat)
}

/// [`fn_replace`]'s body: its arguments converted — the compiled tier's by [`fn_replace`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_replace_body<'d>(input: &[Item<'_>], pattern: &[Item<'_>], replacement: &[Item<'_>], flags: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let s = string_arg(input, compat, "fn:replace argument 1")?;
    let p = string_arg_one(pattern, compat, "fn:replace argument 2")?;
    let r = string_arg_one(replacement, compat, "fn:replace argument 3")?;
    let flags = flags_arg(flags, "fn:replace argument 4")?;
    let c = compile(&p, &flags)?;
    if c.is_match("")? {
        return Err(XdmError::new("FORX0003", format!("pattern {p:?} matches a zero-length string")));
    }
    let parts = if parse_flags(&flags)?.q { vec![Part::Text(r.to_string())] } else { replacement_parts(&r, c.groups)? };
    let mut out = String::new();
    let mut pos = 0;
    for m in c.matches_for(&s, "fn:replace")? {
        let (start, end) = m[0].expect("the whole match");
        // the replacement once per match, asked for as each is found
        // (cl plan-0458: the size is learned only by matching)
        let grows = start - pos + parts.iter().map(|p| match p {
            Part::Text(t) => t.len(),
            Part::Group(g) => m.get(*g).copied().flatten().map_or(0, |(a, b)| b - a),
        }).sum::<usize>();
        crate::metered::ask(grows, "fn:replace")?;
        crate::metered::due("fn:replace")?;
        out.push_str(&s[pos..start]);
        for part in &parts {
            match part {
                Part::Text(t) => out.push_str(t),
                Part::Group(g) => {
                    if let Some(Some((a, b))) = m.get(*g) {
                        out.push_str(&s[*a..*b]);
                    }
                }
            }
        }
        pos = end;
    }
    out.push_str(&s[pos..]);
    Ok(string(&out))
}

/// fn:tokenize (F&O 3.1 §5.6.5). With one argument, the whitespace-
/// separated words; with a pattern, the strings between its matches — an
/// empty token where a separator starts or ends the input or two are
/// adjacent; the zero-length input has no tokens; a pattern matching the
/// zero-length string is FORX0003.
pub fn fn_tokenize<'d>(input: &[Item<'_>], pattern: Option<&[Item<'_>]>, flags: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:tokenize#3");
    let input = coerce::entry_arg(sig, 0, input, compat)?;
    let pattern = coerce::entry_opt(sig, 1, pattern, compat)?;
    let flags = coerce::entry_opt(sig, 2, flags, compat)?;
    fn_tokenize_body(&input, pattern.as_deref(), flags.as_deref(), compat)
}

/// A token's cost beside its characters: its item, the string's shared
/// header, and the result's growth (cl plan-0458's ask).
const TOKEN: usize = 2 * std::mem::size_of::<Item<'static>>() + 16;

/// [`fn_tokenize`]'s body: its arguments converted — the compiled tier's by [`fn_tokenize`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_tokenize_body<'d>(input: &[Item<'_>], pattern: Option<&[Item<'_>]>, flags: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let s = string_arg(input, compat, "fn:tokenize argument 1")?;
    let Some(pattern) = pattern else {
        let mut out = Vec::new();
        for w in s.split([' ', '\t', '\n', '\r']).filter(|w| !w.is_empty()) {
            crate::metered::ask(TOKEN + w.len(), "fn:tokenize")?;
            crate::metered::due("fn:tokenize")?;
            out.push(Item::Atomic(AtomicValue::string(w)));
        }
        return Ok(out);
    };
    let p = string_arg_one(pattern, compat, "fn:tokenize argument 2")?;
    let c = compile(&p, &flags_arg(flags, "fn:tokenize argument 3")?)?;
    if c.is_match("")? {
        return Err(XdmError::new("FORX0003", format!("pattern {p:?} matches a zero-length string")));
    }
    if s.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut pos = 0;
    for m in c.matches_for(&s, "fn:tokenize")? {
        let (start, end) = m[0].expect("the whole match");
        // one item per token, asked for as each is found (cl plan-0458)
        crate::metered::ask(TOKEN + start - pos, "fn:tokenize")?;
        crate::metered::due("fn:tokenize")?;
        out.push(Item::Atomic(AtomicValue::string(&s[pos..start])));
        pos = end;
    }
    out.push(Item::Atomic(AtomicValue::string(&s[pos..])));
    Ok(out)
}

/// One segment of xsl:analyze-string's input: a match (with its captured
/// substrings, `groups[0]` the whole match) or the text between.
pub struct Segment {
    pub matched: bool,
    pub text: String,
    pub groups: Vec<String>,
}

/// xsl:analyze-string's segmentation — XSLT 3.0 §17.1's algorithm, step
/// for step: at the current position, a match (the leftmost from there,
/// which is the first position that matches) ends the pending non-matching
/// substring and is itself a MATCHING SUBSTRING — a zero-length one too:
/// "a matching substring may be zero-length". After a zero-length match
/// the next character joins the non-matching substring; at the end of the
/// input, the matcher is still asked once. So `a*` over `baaac` is
/// `[] (b) [aaa] [] (c) []` — SaxonJ-HE 13.0's answer, and the engine's
/// until 2026-09-24 skipped every zero-length match instead.
///
/// `captures_from_pos`, never a slice: `^` under the m flag must see the
/// character before the current position. The regex's and the flags'
/// errors are the instruction's own, XTDE1140 and XTDE1145; SELECT goes
/// through the function conversion rules to `xs:string?` (XPTY0004 for an
/// integer or for two items, as Saxon answers).
pub fn analyze_string(input: &[Item<'_>], regex: &str, flags: &str) -> XdmResult<Vec<Segment>> {
    let s = string_arg(input, false, "xsl:analyze-string select")?;
    let c = compile(regex, flags).map_err(|e| match e.code.as_str() {
        "FORX0002" => XdmError::new("XTDE1140", e.message),
        "FORX0001" => XdmError::new("XTDE1145", e.message),
        _ => e,
    })?;
    let mut out = Vec::new();
    let mut pending = 0; // where the current non-matching substring starts
    let mut pos = 0;
    loop {
        let caps = c.regex.captures_from_pos(&*s, pos).map_err(run_error)?;
        let Some(caps) = caps else {
            if pending < s.len() {
                out.push(Segment { matched: false, text: s[pending..].to_string(), groups: Vec::new() });
            }
            return Ok(out);
        };
        let whole = caps.get(0).expect("the whole match");
        let (start, end) = (whole.start(), whole.end());
        if pending < start {
            out.push(Segment { matched: false, text: s[pending..start].to_string(), groups: Vec::new() });
        }
        let groups = (0..=c.groups).map(|g| caps.get(g).map(|m| m.as_str().to_string()).unwrap_or_default()).collect();
        out.push(Segment { matched: true, text: s[start..end].to_string(), groups });
        if end > start {
            pos = end;
            pending = end;
        } else if end == s.len() {
            return Ok(out);
        } else {
            let next = end + s[end..].chars().next().expect("a character").len_utf8();
            pending = end;
            pos = next;
        }
    }
}

// ---- the current captured substrings ------------------------------------

thread_local! {
    static CAPTURES: RefCell<Vec<Rc<Vec<String>>>> = RefCell::new(Vec::new());
}

/// The current captured substrings set for as long as this value lives
/// (XSLT 3.0 §17.2: "a context variable with dynamic scope … On completion
/// of an instruction that changes the value, the variable reverts to its
/// previous value") — an early `?` return reverts it too.
pub struct CapturesScope(());

impl Drop for CapturesScope {
    fn drop(&mut self) {
        CAPTURES.with(|c| {
            c.borrow_mut().pop();
        });
    }
}

/// xsl:matching-substring's captured substrings.
pub fn captures_scope(groups: Vec<String>) -> CapturesScope {
    CAPTURES.with(|c| c.borrow_mut().push(Rc::new(groups)));
    CapturesScope(())
}

/// The empty sequence of captured substrings: xsl:non-matching-substring,
/// and a stylesheet function's body (XSLT 3.0 §17.2).
pub fn captures_cleared() -> CapturesScope {
    captures_scope(Vec::new())
}

/// fn:regex-group (XSLT 3.0 §17.2): the Nth current captured substring,
/// "" where there is none — no active match, N negative or past the last
/// group, or a group that did not participate.
pub fn fn_regex_group<'d>(n: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let n = match n {
        [one] => match one.atomize()? {
            // a group number past i64 names no group
            AtomicValue::Integer(i) => i.to_i64().unwrap_or(-1),
            a => return Err(XdmError::new("XPTY0004", format!("fn:regex-group: an {} is not an xs:integer", a.type_name()))),
        },
        [] => return Err(XdmError::new("XPTY0004", "fn:regex-group: the empty sequence is not an xs:integer")),
        _ => return Err(XdmError::new("XPTY0004", "fn:regex-group: a sequence of more than one item")),
    };
    let text = CAPTURES.with(|c| {
        c.borrow()
            .last()
            .and_then(|g| if n >= 0 { g.get(n as usize).cloned() } else { None })
            .unwrap_or_default()
    });
    Ok(string(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(p: &str, f: &str, s: &str) -> bool {
        compile(p, f).expect("compiles").is_match(s).expect("runs")
    }
    fn code(p: &str, f: &str) -> String {
        compile(p, f).err().map(|e| e.code).unwrap_or_default()
    }

    #[test]
    fn block_escapes_answer_from_the_blocks_table() {
        assert!(m(r"^\p{IsBasicLatin}+$", "", "hello"));
        assert!(!m(r"^\p{IsBasicLatin}+$", "", "h\u{e9}llo"));
        assert!(m(r"^\P{IsBasicLatin}$", "", "\u{e9}"));
        assert!(m(r"^[\p{IsGreek}a]+$", "", "\u{3b1}a"));
        // names loosely, XSD 1.0's renamed ones, surrogate blocks match nothing
        assert!(m(r"^\p{Isbasic_latin}$", "", "z"));
        assert!(m(r"^\p{IsPrivateUse}$", "", "\u{f0000}"));
        assert!(!m(r"\p{IsHighSurrogates}", "", "abc"));
        assert_eq!(code(r"\p{IsNoSuchBlock}", ""), "FORX0002");
        assert_eq!(code(r"\p{ IsBasicLatin}", ""), "FORX0002");
        assert!(m(r"^\p{ IsBasicLatin}$", "x", "q"));
    }

    #[test]
    fn dialect_differences_from_the_crate() {
        assert!(!m("^.$", "", "\r"), ". excludes CR without s");
        assert!(m("^.$", "s", "\r"));
        assert!(!m("\\s", "", "\u{c}"), "\\s is not form-feed");
        assert!(m("^\\w$", "", "a") && !m("^\\w$", "", "-"));
        assert!(m("^\\i\\c*$", "", "_a-1") && !m("^\\i$", "", "1"));
        assert!(m("^[a-z-[aeiou]]+$", "", "bcd") && !m("^[a-z-[aeiou]]$", "", "e"));
        assert!(m("hello world", "x", "helloworld") && !m("a#b", "x", "a"), "x has no comments");
        assert!(m("hello[ ]world", "x", "hello world"), "x keeps white space in a class");
        assert!(m("a.b", "q", "xa.by") && !m("a.b", "q", "acb"));
    }

    #[test]
    fn case_insensitivity_leaves_properties_alone() {
        assert!(m("^z$", "i", "Z"));
        assert!(m("^[A-Z]$", "i", "\u{212A}"), "KELVIN SIGN is a case-variant of k");
        assert!(!m("^\\p{Lu}$", "i", "a"), "\\p{{Lu}} is unaffected by i");
        assert!(!m("^[^Q]$", "i", "q"));
        assert!(m("^([md])[aeiou]\\1$", "i", "Mum") && m("^([md])[aeiou]\\1$", "i", "DUD"));
    }

    #[test]
    fn refusals() {
        for p in ["\\b", "\\A", "\\x41", "[[:alpha:]]", "(?i)a", "(?=a)", "a{2,1}", "[b-a]", "\\1(a)", "(a\\1)", "a[]b", "\\p{Greek}", "a**"] {
            assert_eq!(code(p, ""), "FORX0002", "{p}");
        }
        assert_eq!(code("a", "g"), "FORX0001");
    }

    #[test]
    fn back_references() {
        let c = compile("(a)(b)\\176", "").expect("compiles");
        assert!(c.has_backrefs && c.is_match("aba76").unwrap());
        assert!(!compile("(a)b", "").unwrap().has_backrefs);
    }

    #[test]
    fn replacement_strings() {
        let r = |p: &str, rep: &str, s: &str| fn_replace_body(&string(s), &string(p), &string(rep), None, false).map(|v| v[0].string_value().unwrap());
        assert_eq!(r("(a)(b)", "#$5#", "ab").unwrap(), "##");
        assert_eq!(r("(a)", "[$1\\$]", "xa").unwrap(), "x[a$]");
        assert_eq!(r("a", "$", "a").unwrap_err().code, "FORX0004");
        assert_eq!(r("a*", "x", "b").unwrap_err().code, "FORX0003");
    }

    #[test]
    fn tokenize_and_segments() {
        let t = |s: &str, p: &str| fn_tokenize_body(&string(s), Some(&string(p)), None, false).unwrap().iter().map(|i| i.string_value().unwrap()).collect::<Vec<_>>();
        assert_eq!(t(",a,,b,", ","), vec!["", "a", "", "b", ""]);
        let segs = analyze_string(&string("baaac"), "a*", "").unwrap();
        assert_eq!(
            segs.iter().map(|s| (s.matched, s.text.as_str())).collect::<Vec<_>>(),
            vec![(true, ""), (false, "b"), (true, "aaa"), (true, ""), (false, "c"), (true, "")]
        );
    }

    #[test]
    fn a_count_past_the_unroller_is_counted() {
        // cbcl-matches-038: the delegate refuses a{2147483647}; the VM counts
        assert!(fancy_regex::Regex::new(&translate("a{2147483647}", parse_flags("").unwrap(), false).unwrap().0).is_err());
        let c = compile("a{2147483647}", "").unwrap();
        assert_eq!(c.is_match("aaa").unwrap(), false);
        let c = compile("^b(a{3,2147483647})c$", "").unwrap();
        assert_eq!(c.is_match("baaac").unwrap(), true);
        assert_eq!(c.is_match("baac").unwrap(), false);
        assert_eq!(c.groups, 1);
        assert_eq!(c.matches("xbaaaacx").unwrap().len(), 0, "anchored");
        // a pattern the delegate builds is translated as before
        assert_eq!(translate("a{2,3}", parse_flags("").unwrap(), false).unwrap().0, "(?:\\x{61}){2,3}");
    }

    #[test]
    fn captured_substrings_are_scoped() {
        {
            let _outer = captures_scope(vec!["ab".into(), "a".into()]);
            assert_eq!(fn_regex_group(&vec![Item::Atomic(AtomicValue::Integer(1.into()))]).unwrap()[0].string_value().unwrap(), "a");
            {
                let _inner = captures_cleared();
                assert_eq!(fn_regex_group(&vec![Item::Atomic(AtomicValue::Integer(1.into()))]).unwrap()[0].string_value().unwrap(), "");
            }
            assert_eq!(fn_regex_group(&vec![Item::Atomic(AtomicValue::Integer(0.into()))]).unwrap()[0].string_value().unwrap(), "ab");
        }
        assert_eq!(fn_regex_group(&vec![Item::Atomic(AtomicValue::Integer(0.into()))]).unwrap()[0].string_value().unwrap(), "");
    }
}
