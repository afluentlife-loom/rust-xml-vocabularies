//! What a generated production MEANS: a port of the CL reader's
//! src/xquery/peg.lisp, the one interpreter of the 239 productions in
//! [`grammar31`](super::grammar31) — and, when a reading is XQuery 4.0's,
//! of those composed with [`grammar40`](super::grammar40)'s by
//! BASE-PRODUCTION's rule ([`production_40`]; cl plan-0353). Everything a recogniser cannot get from
//! the productions alone is next door in [`notes`](super::notes), one
//! function per named grammar note, as in notes.lisp.
//!
//! The semantics are peg.lisp's, kept on purpose so the two parses agree
//! node for node:
//! - a production's result is memoised by (production, position), the
//!   position taken AFTER the ignorable whitespace in front of it is
//!   skipped (unless the caller is inside a ws:explicit production), which
//!   is all the caller's context can change;
//! - ws:explicit is NOT inherited: each production binds its own lexical
//!   flag ([`notes::production_lexical`]);
//! - ALTERNATION IS UNORDERED, SO IT TAKES THE LONGEST MATCH (the first of
//!   equals): the REC's `|' is unordered, and a first-wins choice reads
//!   `2.5' as `2' (peg.lisp measured it, 2026-08-29);
//! - `A - B' has exactly two shapes, SINGLE (one item A that B does not
//!   start) and SPAN (the longest run of A holding no S, matched lexically);
//!   a third is refused, not approximated;
//! - a repetition stops at a match that consumes nothing.

use super::grammar31::PRODUCTIONS;
use super::grammar40;
use super::grammar_xpath40;
use super::notes;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;
use std::sync::OnceLock;

/// A character class as the REC writes it, compiled by the generator.
#[derive(Debug)]
pub struct Class {
    pub source: &'static str,
    pub negate: bool,
    pub ranges: &'static [(char, char)],
}

impl Class {
    pub fn matches(&self, c: char) -> bool {
        self.ranges.iter().any(|(lo, hi)| *lo <= c && c <= *hi) != self.negate
    }
}

/// The six productions XQuery imports (xgc:xml-version), matched by hand
/// in [`notes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Xml {
    Char,
    S,
    NCName,
    QName,
    PITarget,
    CharRef,
}

/// A grammar term, `[op, …]` in the JSON.
#[derive(Debug)]
pub enum T {
    Lit(&'static str),
    Class(&'static Class),
    /// A production by index; true when the REC's markup did not link this
    /// mention (`{"unlinked": true}`).
    Nt(u16, bool),
    XmlNt(Xml),
    Opt(&'static T),
    Star(&'static T),
    Plus(&'static T),
    Seq(&'static [T]),
    Alt(&'static [T]),
    Diff(&'static T, &'static T),
}

#[derive(Debug)]
pub struct Production {
    pub number: u32,
    pub name: &'static str,
    pub id: &'static str,
    /// The REC marks it /* ws: explicit */.
    pub lexical: bool,
    pub notes: &'static [&'static str],
    pub rhs: &'static str,
    pub term: T,
}

/// One node of the parse tree: a production that matched, its span (in
/// characters), and what it matched — productions and literal terminals.
#[derive(Debug)]
pub struct Node {
    pub prod: u16,
    pub start: usize,
    pub end: usize,
    pub kids: Vec<Kid>,
}

#[derive(Clone, Debug)]
pub enum Kid {
    N(Rc<Node>),
    /// A terminal matched directly under the node: its span.
    T(usize, usize),
}

impl Node {
    pub fn name(&self) -> &'static str {
        grammar_xpath40::KEY_NAMES[self.prod as usize]
    }
    /// The production's number: the REC's for a 3.1 name, the draft's
    /// ordinal for a name only the draft defines, the XPath grammar's for a
    /// name only XPath defines (cl plan-0360).
    pub fn number(&self) -> u32 {
        match PRODUCTIONS.get(self.prod as usize) {
            Some(p) => p.number,
            None => draft_production(self.prod).or_else(|| xpath_production_31(self.prod)).or_else(|| xpath_production_40(self.prod)).map_or(0, |p| p.number),
        }
    }
    /// The production nodes under this one (peg.lisp SUB-NODES).
    pub fn subs(&self) -> impl Iterator<Item = &Rc<Node>> {
        self.kids.iter().filter_map(|k| match k {
            Kid::N(n) => Some(n),
            Kid::T(..) => None,
        })
    }
    /// The first child production with index P (CHILD).
    pub fn child(&self, p: u16) -> Option<&Rc<Node>> {
        self.subs().find(|n| n.prod == p)
    }
    /// Every child production with index P (CHILDREN).
    pub fn children(&self, p: u16) -> Vec<&Rc<Node>> {
        self.subs().filter(|n| n.prod == p).collect()
    }
}

/// What a failure expected, for the message.
#[derive(Clone, Debug, PartialEq)]
pub enum Expect {
    Lit(&'static str),
    Class(&'static str),
    What(&'static str),
}

/// FxHash's step, for the memo (no crate).
#[derive(Default)]
pub struct Fx(u64);

impl Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn write_u16(&mut self, i: u16) {
        self.write_u64(i as u64)
    }
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64)
    }
}

/// The language a text is read as (plan-0027 R1's switch).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    XQuery,
    XPath,
}

/// An override: a production matched by hand (notes.rs), called with the
/// production and the position after the skip; it appends its children to
/// the vector and answers the end.
pub type Override = fn(&mut Peg<'_>, u16, usize, &mut Vec<Kid>) -> Option<usize>;

/// The technique: spec:doc-rust-grammar#memoised-descent (implements) “Each production is tried once at each place”.
type Memo = HashMap<(u16, usize), Option<(usize, Rc<Node>)>, BuildHasherDefault<Fx>>;

/// The parser state of one parse (peg.lisp's specials).
pub struct Peg<'s> {
    pub src: &'s [char],
    pub mode: Mode,
    /// The 4.0 generation (CK:*LANGUAGE-VERSION* :4.0): a host's v40, or an
    /// XQuery module that declares version "4.0". Alone it changes the
    /// draft's Axis ([`notes::forward_axis`], cl plan-0347); an XQuery
    /// reading under it also reads the 4.0 grammar ([`Peg::read_40`]).
    pub v40: bool,
    /// The productions are XQuery 4.0's composed with 3.1's
    /// ([`production_40`]) rather than 3.1's alone (cl plan-0353).
    pub grammar40: bool,
    /// The productions are the XPath 4.0 draft's composed with the XPath
    /// 3.1 REC's ([`production_xpath40`]): the XPath mode under 4.0 (cl
    /// plan-0360).
    pub xpath40: bool,
    memo: Memo,
    /// True while matching a production whose whitespace is explicit.
    pub lexical: bool,
    pub furthest: usize,
    pub expecting: Vec<Expect>,
    lexical_of: &'static [bool],
    overrides: &'static [Option<Override>],
    /// The production depth past which the descent refuses the text: the
    /// host's recursion strategy's bound (xdm::host::descent_bound), None
    /// where the descent has a thread's stack of its own (cl plan-0559).
    pub bound: Option<usize>,
    depth: usize,
    /// The descent passed BOUND: every production fails from then on, so
    /// no shallower alternative stands in for the one refused, and the
    /// parse is refused by the bound's name (lib.rs read_here).
    pub too_deep: bool,
}

/// XPST0003, with where and what was expected.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntaxError {
    pub position: usize,
    pub expecting: Vec<Expect>,
}

impl<'s> Peg<'s> {
    pub fn new(src: &'s [char], mode: Mode) -> Peg<'s> {
        Peg {
            src,
            mode,
            v40: false,
            grammar40: false,
            xpath40: false,
            memo: Memo::default(),
            lexical: false,
            furthest: 0,
            expecting: Vec::new(),
            lexical_of: notes::lexical_table(),
            overrides: notes::override_table(mode),
            bound: xdm::host::descent_bound(),
            depth: 0,
            too_deep: false,
        }
    }

    /// Read the composed XQuery 4.0 grammar (and the 4.0 generation) from
    /// here on: its productions, their lexical flags and the overrides of
    /// both grammars' names.
    pub fn read_40(&mut self) {
        self.v40 = true;
        self.grammar40 = true;
        self.lexical_of = notes::lexical_table_40();
        self.overrides = notes::override_table_40(self.mode);
    }

    /// Read the composed XPath 4.0 grammar (and the 4.0 generation) from
    /// here on, as the CL reader's XPath mode does under :4.0
    /// (PARSE-XPATH-40): its productions, their lexical flags and the
    /// overrides notes.lisp installs by name (cl plan-0360).
    pub fn read_xpath_40(&mut self) {
        self.v40 = true;
        self.xpath40 = true;
        self.lexical_of = notes::lexical_table_xpath40();
        self.overrides = notes::override_table_xpath40();
    }

    /// The production KEY names in the grammar this parse reads.
    pub fn production(&self, key: u16) -> &'static Production {
        if self.xpath40 {
            production_xpath40(key)
        } else if self.grammar40 {
            production_40(key)
        } else {
            &PRODUCTIONS[key as usize]
        }
    }

    /// Its term.
    pub fn term(&self, key: u16) -> &'static T {
        &self.production(key).term
    }

    pub fn len(&self) -> usize {
        self.src.len()
    }

    pub fn at(&self, i: usize) -> Option<char> {
        self.src.get(i).copied()
    }

    /// Does the source hold TEXT at I?
    pub fn looking_at(&self, i: usize, text: &str) -> bool {
        let mut j = i;
        for c in text.chars() {
            if self.at(j) != Some(c) {
                return false;
            }
            j += 1;
        }
        true
    }

    pub fn text(&self, start: usize, end: usize) -> String {
        self.src[start..end].iter().collect()
    }

    pub fn note_failure(&mut self, pos: usize, what: Expect) {
        if pos > self.furthest {
            self.furthest = pos;
            self.expecting.clear();
            self.expecting.push(what);
        } else if pos == self.furthest && self.expecting.len() < 32 {
            self.expecting.push(what);
        }
    }

    /// Ignorable whitespace and comments, unless the whitespace is explicit.
    pub fn skip_ignorable(&mut self, pos: usize) -> usize {
        if self.lexical {
            pos
        } else {
            notes::skip_whitespace_and_comments(self, pos)
        }
    }

    pub fn match_literal(&mut self, text: &'static str, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
        let p = self.skip_ignorable(pos);
        let n = text.chars().count();
        if self.looking_at(p, text) && notes::keyword_boundary_ok(self, text, p, p + n) {
            out.push(Kid::T(p, p + n));
            Some(p + n)
        } else {
            self.note_failure(p, Expect::Lit(text));
            None
        }
    }

    fn match_class(&mut self, cc: &'static Class, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
        let p = self.skip_ignorable(pos);
        match self.at(p) {
            Some(c) if cc.matches(c) => {
                out.push(Kid::T(p, p + 1));
                Some(p + 1)
            }
            _ => {
                self.note_failure(p, Expect::Class(cc.source));
                None
            }
        }
    }

    /// Match T at POS, appending its children to OUT; OUT is left as it
    /// was when T fails.
    pub fn match_term(&mut self, t: &'static T, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
        let mark = out.len();
        let r = match t {
            T::Lit(text) => self.match_literal(text, pos, out),
            T::Class(cc) => self.match_class(cc, pos, out),
            T::Nt(p, _) => self.match_production(*p, pos, out),
            T::XmlNt(x) => notes::match_xml_production(self, *x, pos, out),
            T::Opt(sub) => Some(self.match_term(sub, pos, out).unwrap_or(pos)),
            T::Star(sub) => Some(self.match_star(sub, pos, out)),
            T::Plus(sub) => self.match_term(sub, pos, out).map(|e| self.match_star(sub, e, out)),
            T::Seq(subs) => {
                let mut p = pos;
                for sub in subs.iter() {
                    match self.match_term(sub, p, out) {
                        Some(e) => p = e,
                        None => {
                            out.truncate(mark);
                            return None;
                        }
                    }
                }
                Some(p)
            }
            T::Alt(subs) => {
                let mut best: Option<usize> = None;
                let mut best_kids: Vec<Kid> = Vec::new();
                for sub in subs.iter() {
                    if let Some(e) = self.match_term(sub, pos, out) {
                        if best.is_none_or(|b| e > b) {
                            best = Some(e);
                            best_kids.clear();
                            best_kids.extend(out.drain(mark..));
                        }
                    }
                    out.truncate(mark);
                }
                out.extend(best_kids);
                best
            }
            T::Diff(a, b) => self.match_diff(t, a, b, pos, out),
        };
        if r.is_none() {
            out.truncate(mark);
        }
        r
    }

    fn match_star(&mut self, sub: &'static T, pos: usize, out: &mut Vec<Kid>) -> usize {
        let mut p = pos;
        loop {
            let mark = out.len();
            match self.match_term(sub, p, out) {
                Some(e) if e > p => p = e,
                _ => {
                    out.truncate(mark);
                    return p;
                }
            }
        }
    }

    /// Does T match at POS (its children discarded)?
    pub fn matches(&mut self, t: &'static T, pos: usize) -> bool {
        let mut scratch = Vec::new();
        self.match_term(t, pos, &mut scratch).is_some()
    }

    /// peg.lisp's DIFF-SHAPE and EXPAND-DIFF, matched directly.
    fn match_diff(&mut self, whole: &'static T, a: &'static T, b: &'static T, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
        match (a, b) {
            // SPAN: (X* | X+) - (X* S X*), as (!S X)* or (!S X)+, lexical
            (T::Star(x) | T::Plus(x), T::Seq([T::Star(x1), sep, T::Star(x2)])) if same_item(x, x1) && same_item(x, x2) => {
                let saved = self.lexical;
                self.lexical = true;
                let mut p = pos;
                let mut count = 0;
                loop {
                    if self.matches(sep, p) {
                        break;
                    }
                    let mark = out.len();
                    match self.match_term(x, p, out) {
                        Some(e) if e > p => {
                            p = e;
                            count += 1;
                        }
                        _ => {
                            out.truncate(mark);
                            break;
                        }
                    }
                }
                self.lexical = saved;
                if matches!(a, T::Plus(_)) && count == 0 {
                    None
                } else {
                    Some(p)
                }
            }
            // SINGLE: one item A that B does not start here
            (T::Nt(..) | T::Class(_) | T::XmlNt(_) | T::Lit(_), _) => {
                if self.matches(b, pos) {
                    None
                } else {
                    self.match_term(a, pos, out)
                }
            }
            _ => panic!("unsupported difference shape in the grammar: {whole:?}"),
        }
    }

    /// A production at POS: skipped into (unless lexical), memoised,
    /// matched by its override or its term, with its own lexical flag; none
    /// once the descent has passed its bound.
    pub fn match_production(&mut self, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
        if self.too_deep {
            return None;
        }
        if self.bound.is_some_and(|b| self.depth >= b) {
            self.too_deep = true;
            return None;
        }
        self.depth += 1;
        let end = self.match_production_at(prod, pos, out);
        self.depth -= 1;
        end
    }

    fn match_production_at(&mut self, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
        let pos = if self.lexical { pos } else { notes::skip_whitespace_and_comments(self, pos) };
        let key = (prod, pos);
        if let Some(hit) = self.memo.get(&key) {
            return hit.as_ref().map(|(end, node)| {
                out.push(Kid::N(node.clone()));
                *end
            });
        }
        let saved = self.lexical;
        self.lexical = self.lexical_of[prod as usize];
        let mut kids = Vec::new();
        let end = match self.overrides[prod as usize] {
            Some(f) => f(self, prod, pos, &mut kids),
            None => self.match_term(self.term(prod), pos, &mut kids),
        };
        self.lexical = saved;
        let result = end.map(|end| (end, Rc::new(Node { prod, start: pos, end, kids })));
        if let Some((end, node)) = &result {
            out.push(Kid::N(node.clone()));
            self.memo.insert(key, result.clone());
            return Some(*end);
        }
        self.memo.insert(key, None);
        None
    }

    /// Parse the whole source against PROD (peg.lisp PARSE-PRODUCTION).
    pub fn parse(&mut self, prod: u16) -> Result<Rc<Node>, SyntaxError> {
        let mut kids = Vec::new();
        let end = self.match_production(prod, 0, &mut kids);
        // A.2.4.1: whitespace is allowed after the last terminal
        let end = end.map(|e| notes::skip_whitespace_and_comments(self, e));
        match (end, kids.pop()) {
            (Some(e), Some(Kid::N(n))) if e == self.len() => Ok(n),
            _ => Err(SyntaxError { position: self.furthest.max(end.unwrap_or(0)), expecting: std::mem::take(&mut self.expecting) }),
        }
    }
}

/// peg.lisp SAME-GRAMMAR-ITEM-P: the same item whatever its markup said.
fn same_item(x: &T, y: &T) -> bool {
    match (x, y) {
        (T::Nt(a, _), T::Nt(b, _)) => a == b,
        (T::Lit(a), T::Lit(b)) => a == b,
        (T::Class(a), T::Class(b)) => a.source == b.source,
        (T::XmlNt(a), T::XmlNt(b)) => a == b,
        _ => false,
    }
}

/// A production's index by name.
pub fn production_index(name: &str) -> Option<u16> {
    PRODUCTIONS.iter().position(|p| p.name == name).map(|i| i as u16)
}

/// The draft's production of the name KEY names, if the draft defines it.
pub fn draft_production(key: u16) -> Option<&'static Production> {
    static BY_KEY: OnceLock<Vec<Option<u16>>> = OnceLock::new();
    let by_key = BY_KEY.get_or_init(|| {
        let mut v = vec![None; grammar40::KEY_COUNT];
        for (i, k) in grammar40::KEYS.iter().enumerate() {
            v[*k as usize] = Some(i as u16);
        }
        v
    });
    by_key.get(key as usize).copied().flatten().map(|i| &grammar40::PRODUCTIONS[i as usize])
}

/// peg.lisp BASE-PRODUCTION under :4.0, for the XQuery grammar: a name the
/// reader has ADOPTED (actions.lisp ADOPT-40-PRODUCTIONS, the export's
/// "adopted") answers the draft's production, a 3.1 name every other
/// time, and a name only the draft defines the draft's — `no 3.1
/// production refers to such a name, so it is reachable only from an
/// adopted production'. One production per key, composed once.
pub fn production_40(key: u16) -> &'static Production {
    static MODE: OnceLock<Vec<&'static Production>> = OnceLock::new();
    MODE.get_or_init(|| {
        (0..grammar40::KEY_COUNT as u16)
            .map(|k| {
                let draft = draft_production(k);
                match (draft, PRODUCTIONS.get(k as usize)) {
                    (Some(d), _) if grammar40::ADOPTED.contains(&d.name) => d,
                    (_, Some(p)) => p,
                    (Some(d), None) => d,
                    (None, None) => unreachable!("a key names a production of one grammar"),
                }
            })
            .collect()
    })[key as usize]
}

/// The production of the name KEY names in TABLE, whose keys are KEYS.
fn by_key(table: &'static [Production], keys: &'static [u16], key: u16, index: &'static OnceLock<Vec<Option<u16>>>) -> Option<&'static Production> {
    let by_key = index.get_or_init(|| {
        let mut v = vec![None; grammar_xpath40::KEY_COUNT];
        for (i, k) in keys.iter().enumerate() {
            v[*k as usize] = Some(i as u16);
        }
        v
    });
    by_key.get(key as usize).copied().flatten().map(|i| &table[i as usize])
}

/// The XPath 3.1 REC's production of the name KEY names, if it defines it.
pub fn xpath_production_31(key: u16) -> Option<&'static Production> {
    static INDEX: OnceLock<Vec<Option<u16>>> = OnceLock::new();
    by_key(&grammar_xpath40::PRODUCTIONS_31, &grammar_xpath40::KEYS_31, key, &INDEX)
}

/// The XPath 4.0 draft's production of the name KEY names, if it defines it.
pub fn xpath_production_40(key: u16) -> Option<&'static Production> {
    static INDEX: OnceLock<Vec<Option<u16>>> = OnceLock::new();
    by_key(&grammar_xpath40::PRODUCTIONS_40, &grammar_xpath40::KEYS_40, key, &INDEX)
}

/// peg.lisp BASE-PRODUCTION under *GRAMMAR* :XPATH-31 and :4.0, the XPath
/// mode's 4.0: a name the reader has adopted — the XQuery reader's
/// (ADOPT-40-PRODUCTIONS) or the XPath mode's own (ADOPT-XPATH-40-
/// PRODUCTIONS: ForExpr, LetExpr, QuantifiedExpr, XPath) — that the XPath 4.0
/// draft defines answers the draft's production, every other name the XPath
/// 3.1 REC's, a name only the draft defines the draft's; `that grammar is
/// read whole, never mixed with XQuery's'. A key no XPath grammar defines
/// (an XQuery name) is never reached from one; it answers XQuery's, so the
/// table has a production for every key. One production per key, composed
/// once (cl plan-0360).
pub fn production_xpath40(key: u16) -> &'static Production {
    static XPATH: OnceLock<Vec<&'static Production>> = OnceLock::new();
    XPATH.get_or_init(|| {
        (0..grammar_xpath40::KEY_COUNT as u16)
            .map(|k| {
                let adopted = |d: &Production| grammar_xpath40::ADOPTED.contains(&d.name) || grammar_xpath40::ADOPTED_XPATH.contains(&d.name);
                match (xpath_production_40(k), xpath_production_31(k)) {
                    (Some(d), _) if adopted(d) => d,
                    (_, Some(p)) => p,
                    (Some(d), None) => d,
                    (None, None) => production_40(k),
                }
            })
            .collect()
    })[key as usize]
}
