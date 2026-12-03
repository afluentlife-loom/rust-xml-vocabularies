//! The named grammar notes and the sections they hang off: a port of the
//! CL reader's src/xquery/notes.lisp, THE WHOLE HAND-WRITTEN PART OF THE
//! RECOGNISER. The productions came out of the REC's markup (via the
//! grammar JSON); [`peg`](super::peg) says once what a production means;
//! what is left is what a context-free grammar cannot state, and the REC
//! enumerates it: seven notes, `/* gn: … */', `/* xgc: … */' and `/* ws: …
//! */', attached to productions the JSON names. Each note here is one
//! entry of [`NOTES`], with the productions it `governs' — checked against
//! the JSON's own attachments (tests/grammar.rs) — and the function that
//! implements it.
//!
//! Two sections that are not named notes are here too, as in notes.lisp:
//! A.2.4.1 Default Whitespace Handling (the rule ws:explicit switches off)
//! and A.2.2 Terminal Delimitation (where the boundary rule is stated).
//!
//! THE OVERRIDES. The JSON lists 32 productions a port matches by hand
//! ([`OVERRIDE_DISPOSITIONS`]); under XQuery 3.1 four of them change what
//! is matched (the reserved-name guard on three, CommonContent's `{{'),
//! three are the numeric literals' A.2.2 boundary, which this parser held
//! before the CL reader did (cl edefa221; plan-0049 S2),
//! and the other 25 are XQuery 4.0's, inert under 3.1 exactly as
//! notes.lisp's are (each tests `*language-version*' first): here they are
//! installed in the 4.0 grammar's table alone ([`override_table_40`], cl
//! plan-0353), which only an XQuery reading under 4.0 reads. XPath mode
//! (plan-0027 R1) adds its own, listed in [`XPATH_MODE_OVERRIDES`].

use super::grammar31::{p, NON_DELIMITING, PRODUCTIONS, RESERVED_FUNCTION_NAMES};
use super::grammar40::{self, KEY_COUNT};
use super::grammar_xpath40;
use super::peg::{draft_production, production_40, production_xpath40, Expect, Kid, Mode, Node, Override, Peg, Production, Xml, T};
use std::collections::HashSet;
use std::sync::OnceLock;
use xdm::value::{is_name_char, is_name_start_char_nc};

/// One named grammar note: its REC anchor, the productions the REC
/// attaches it to, the function that implements it, and the decision.
pub struct Note {
    pub anchor: &'static str,
    pub governs: &'static [&'static str],
    pub implemented_by: &'static str,
    pub decision: &'static str,
}

pub static NOTES: &[Note] = &[
    Note {
        anchor: "id-terminal-delimitation",
        governs: &[],
        implemented_by: "keyword_boundary_ok",
        decision: "A.2.2: after a NON-DELIMITING terminal the next character may not be a name \
                   character (`:' excepted: `child::' is the axis keyword), so the literal `for' \
                   never matches inside `format'. And, as the REC says and the CL reader does not \
                   (plan-0027 H1 (d)), a non-delimiting literal may not directly FOLLOW one: \
                   `10div 3' is XPST0003.",
    },
    Note {
        anchor: "DefaultWhitespaceHandling",
        governs: &[],
        implemented_by: "skip_whitespace_and_comments",
        decision: "A.2.4.1: ignorable whitespace and comments are skipped before every terminal \
                   outside a ws:explicit production, on entry to every production, and once \
                   more at the end of input.",
    },
    Note {
        anchor: "parse-note-comments",
        governs: &["Comment"],
        implemented_by: "skip_comment",
        decision: "Comments are consumed by the whitespace skipper, nested and counted; an \
                   unbalanced `(:' opens no comment and is left to the terminal in front of it.",
    },
    Note {
        anchor: "ws-explicit",
        governs: &[
            "Pragma", "Wildcard", "DirElemConstructor", "DirAttributeList", "DirAttributeValue", "DirCommentConstructor", "DirCommentContents", "DirPIConstructor",
            "DirPIContents", "CDataSection", "CDataSectionContents", "StringConstructor", "StringConstructorContent", "StringConstructorChars", "DecimalLiteral",
            "DoubleLiteral", "StringLiteral", "URIQualifiedName", "BracedURILiteral", "PredefinedEntityRef", "Comment",
        ],
        implemented_by: "production_lexical",
        decision: "Each production binds its own lexical flag on entry, so the notation is not \
                   inherited; entering a marked production from unmarked context still skips \
                   the gap in front of it.",
    },
    Note {
        anchor: "parse-note-parens",
        governs: &["FunctionCall"],
        implemented_by: "skip_whitespace_and_comments",
        decision: "Realised by order: the skipper runs before an ArgumentList's `(' and eats a \
                   comment whole, so `address (: c :)' is no FunctionCall.",
    },
    Note {
        anchor: "parse-note-leading-lone-slash",
        governs: &["PathExpr"],
        implemented_by: "the longest-match alternation; actions::refuse_lone_slash_before_less_than",
        decision: "No recogniser code: PathExpr [108]'s greedy `?' takes the RelativePathExpr whenever one \
                   starts. Except `<' in XQuery, decided by the token in the PathExpr action.",
    },
    Note {
        anchor: "parse-note-occurrence-indicators",
        governs: &["OccurrenceIndicator"],
        implemented_by: "the greedy `?' of [184] SequenceType",
        decision: "No code: an indicator that can be read as an occurrence indicator is.",
    },
    Note {
        anchor: "parse-note-reserved-function-names",
        governs: &["FunctionDecl", "FunctionCall", "NamedFunctionRef"],
        implemented_by: "reserved_name_guard",
        decision: "A post-check on the three productions: one whose EQName child is an \
                   unprefixed name of A.3 (the JSON's list) fails, so `element(foo)' is left to \
                   ElementTest.",
    },
    Note {
        anchor: "parse-note-xml-version",
        governs: &["PITarget", "CharRef", "QName", "NCName", "S", "Char"],
        implemented_by: "match_xml_production",
        decision: "The six imported productions, matched by hand, with nothing skipped inside: \
                   `prefix : localname' is no QName.",
    },
];

/// The 29 overrides the JSON lists, and what each does under XQuery 3.1.
pub static OVERRIDE_DISPOSITIONS: &[(&str, &str)] = &[
    ("FunctionCall", "3.1: reserved_name_guard"),
    ("NamedFunctionRef", "3.1: reserved_name_guard"),
    ("FunctionDecl", "3.1: reserved_name_guard; 4.0: function_decl_40, ParamListWithDefaults and A.4's names (cl plan-0353)"),
    ("CommonContent", "3.1: match_common_content (`{{' is the escaped brace)"),
    ("IntegerLiteral", "3.1: A.2.2, a numeric literal and a following name are both non-delimiting — \
               keyword_boundary_ok's `before' check (`10div 3'), held here since plan-0027; cl edefa221 (plan-0031 H3)"),
    ("DecimalLiteral", "3.1: as IntegerLiteral"),
    ("DoubleLiteral", "3.1: as IntegerLiteral"),
    ("AnnotatedDecl", "4.0: ItemTypeDecl, LabeledRecordTypeDecl (draft_alternative, cl plan-0353)"),
    ("AnyFunctionTest", "4.0: AnyFunctionType (draft_alternative, cl plan-0353)"),
    ("AtomicOrUnionType", "4.0: EnumerationType (draft_alternative, cl plan-0353)"),
    ("AttributeTest", "4.0: AttributeNodeType (draft_alternative, cl plan-0353)"),
    ("BinaryDigits", "4.0: the digit run (digit_run, cl plan-0353)"),
    ("ContextItemDecl", "4.0: ContextValueDecl (draft_alternative, cl plan-0353)"),
    ("Digits", "4.0: the digit run with underscores (digit_run, cl plan-0353); 3.1's Digits is matched as written"),
    ("DocumentTest", "4.0: DocumentNodeType (draft_alternative, cl plan-0353)"),
    ("ElementTest", "4.0: ElementNodeType (draft_alternative, cl plan-0353)"),
    ("ForBinding", "4.0: ForMemberBinding, ForEntryBinding (draft_alternative, cl plan-0353)"),
    ("ForwardAxis", "4.0: the draft's Axis names, read since cl plan-0347 (forward_axis)"),
    ("HexDigits", "4.0: the digit run (digit_run, cl plan-0353)"),
    ("ItemType", "4.0: JNodeType, AnyXNodeType (draft_alternative, cl plan-0353)"),
    ("MapTest", "4.0: RecordType (draft_alternative, cl plan-0353)"),
    ("NodeTest", "4.0: JNodeType, AnyXNodeType, and after an axis UnionNodeTest, DynamicNodeTest (node_test_40, cl plan-0353)"),
    ("ParenthesizedItemType", "4.0: ChoiceItemType (draft_alternative, cl plan-0353)"),
    ("PositionalArguments", "4.0: stops before a keyword argument (positional_arguments, cl plan-0353)"),
    ("PostfixExpr", "4.0: MethodCall (draft_alternative, cl plan-0353)"),
    ("StringTemplate", "4.0: not at ``[ (string_template, cl plan-0353)"),
    ("StringTemplateVariablePart", "4.0: only at its own `{', not `{{' (string_template_variable_part, cl plan-0353)"),
    ("TypedFunctionTest", "4.0: TypedFunctionType (draft_alternative, cl plan-0353)"),
    ("TypedMapTest", "4.0: TypedMapType (draft_alternative, cl plan-0353)"),
    ("TypeswitchExpr", "4.0: BracedTypeswitchCases (typeswitch_40, cl plan-0353)"),
    ("UnreservedNCName", "4.0: the unreserved-name guard (unreserved_name_guard, cl plan-0353)"),
    ("UnreservedName", "4.0: the unreserved-name guard (unreserved_name_guard, cl plan-0353)"),
];

/// XPath mode's overrides (plan-0027 R1): what XPath 3.1's grammar says
/// where XQuery 3.1's differs.
pub static XPATH_MODE_OVERRIDES: &[(&str, &str)] = &[
    ("StringLiteral", "XPath 3.1 [116]: no references, so a bare `&' is a character"),
    ("BracedURILiteral", "XPath 3.1 [118]: \"Q\" \"{\" [^{}]* \"}\", no references"),
    ("ForwardAxis", "XPath 3.1 [42]: the namespace axis (forward_axis)"),
    ("DirectConstructor", "XQuery only"),
    ("ComputedConstructor", "XQuery only"),
    ("OrderedExpr", "XQuery only"),
    ("UnorderedExpr", "XQuery only"),
    ("StringConstructor", "XQuery only"),
    ("ExtensionExpr", "XQuery only"),
    ("ValidateExpr", "XQuery only"),
    ("TypeswitchExpr", "XQuery only"),
    ("SwitchExpr", "XQuery only"),
    ("TryCatchExpr", "XQuery only"),
    ("Annotation", "XQuery only (an inline function's annotations)"),
    ("FLWORExpr", "XPath 3.1 [8] ForExpr and [11] LetExpr: one simple for or let clause, then return"),
    ("QuantifiedExpr", "XPath 3.1 [16]: no TypeDeclaration"),
    ("KeySpecifier", "XPath 3.1 A.2.1's longest token: an NCName key directly followed by `:' and a name is a QName token, which no KeySpecifier is (`$m?a:true()')"),
];

// ---------------------------------------------------------------
// A.2.4.1 and gn:comments

/// S, from XML 1.0.
pub fn is_xml_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

pub fn skip_whitespace_and_comments(peg: &mut Peg<'_>, pos: usize) -> usize {
    let mut p = pos;
    loop {
        while peg.at(p).is_some_and(is_xml_space) {
            p += 1;
        }
        if peg.at(p) == Some('(') && peg.at(p + 1) == Some(':') {
            match skip_comment(peg, p) {
                Some(e) => p = e,
                None => return p,
            }
        } else {
            return p;
        }
    }
}

/// POS is at `(:'; the position after the `:)' that balances it, or None
/// when none does (then `(:' opens no comment).
pub fn skip_comment(peg: &mut Peg<'_>, pos: usize) -> Option<usize> {
    let (mut p, mut depth) = (pos + 2, 1);
    loop {
        if p + 1 >= peg.len() {
            peg.note_failure(pos, Expect::What("\":)\" closing a comment"));
            return None;
        }
        match (peg.at(p), peg.at(p + 1)) {
            (Some('('), Some(':')) => {
                depth += 1;
                p += 2;
            }
            (Some(':'), Some(')')) => {
                depth -= 1;
                p += 2;
                if depth == 0 {
                    return Some(p);
                }
            }
            _ => p += 1,
        }
    }
}

// ---------------------------------------------------------------
// A.2.2 Terminal Delimitation

fn non_delimiting() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| NON_DELIMITING.iter().filter(|(nt, _)| !nt).map(|(_, t)| *t).collect())
}

pub fn non_delimiting_literal(text: &str) -> bool {
    non_delimiting().contains(text)
}

/// May the literal TEXT, found at START..END, stand there? Not when it is
/// non-delimiting and a name character follows (`for' in `format'), the
/// colon excepted; and not when it is non-delimiting and directly follows
/// what can only have been another non-delimiting terminal — a name or a
/// number — as in `10div 3' (A.2.2: `One or more symbol separators are
/// required between two consecutive terminal symbols T and U … when … T and
/// U are both non-delimiting terminal symbols'). `.' and `-' are name
/// characters but delimiting terminals, so they do not count.
pub fn keyword_boundary_ok(peg: &Peg<'_>, text: &str, start: usize, end: usize) -> bool {
    if !non_delimiting_literal(text) {
        return true;
    }
    let after = match peg.at(end) {
        None => true,
        Some(c) => c == ':' || !is_name_char(c),
    };
    let before = start == 0 || peg.lexical || !matches!(peg.at(start - 1), Some(c) if is_name_char(c) && !matches!(c, ':' | '.' | '-'));
    after && before
}

// ---------------------------------------------------------------
// ws:explicit and xgc:xml-version: is a production lexical?

const DIRECT_CONTENT_PRODUCTIONS: &[&str] =
    &["DirElemContent", "DirectConstructor", "CommonContent", "ElementContentChar", "QuotAttrValueContent", "AposAttrValueContent", "QuotAttrContentChar", "AposAttrContentChar"];

/// Does A.2.4.1 NOT apply inside this production? notes.lisp's
/// PRODUCTION-LEXICAL-P: ws:explicit; the six xgc:xml-version
/// productions; the direct constructor's content productions, whose
/// terminals match whitespace; the A.2.1 terminal symbols defined by a
/// production but unmarked (IntegerLiteral, Digits, EscapeQuot,
/// EscapeApos), since a terminal is one symbol.
pub fn production_lexical(i: usize) -> bool {
    production_lexical_of(&PRODUCTIONS[i])
}

/// [`production_lexical`] of a production of either grammar.
pub fn production_lexical_of(pr: &Production) -> bool {
    pr.lexical
        || pr.notes.contains(&"parse-note-xml-version")
        || DIRECT_CONTENT_PRODUCTIONS.contains(&pr.name)
        || matches!(pr.name, "IntegerLiteral" | "Digits" | "EscapeQuot" | "EscapeApos")
}

pub fn lexical_table() -> &'static [bool] {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    T.get_or_init(|| (0..PRODUCTIONS.len()).map(production_lexical).collect())
}

/// [`lexical_table`] over the composed 4.0 grammar, by key
/// ([`crate::peg::production_40`]; cl plan-0353).
pub fn lexical_table_40() -> &'static [bool] {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    T.get_or_init(|| (0..KEY_COUNT as u16).map(|k| production_lexical_of(production_40(k))).collect())
}

/// [`lexical_table`] over the composed XPath 4.0 grammar, by key
/// ([`crate::peg::production_xpath40`]; cl plan-0360).
pub fn lexical_table_xpath40() -> &'static [bool] {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    T.get_or_init(|| (0..grammar_xpath40::KEY_COUNT as u16).map(|k| production_lexical_of(production_xpath40(k))).collect())
}

// ---------------------------------------------------------------
// xgc:xml-version: the six imported productions

pub fn match_ncname(peg: &Peg<'_>, pos: usize) -> Option<usize> {
    match peg.at(pos) {
        Some(c) if is_name_start_char_nc(c) => {
            let mut p = pos + 1;
            while peg.at(p).is_some_and(|c| c != ':' && is_name_char(c)) {
                p += 1;
            }
            Some(p)
        }
        _ => None,
    }
}

fn xml_char(c: char) -> bool {
    let c = c as u32;
    c == 9 || c == 10 || c == 13 || (0x20..=0xD7FF).contains(&c) || (0xE000..=0xFFFD).contains(&c) || (0x10000..=0x10FFFF).contains(&c)
}

/// XML 1.1 [2a] RestrictedChar (FN::RESTRICTED-CHAR-P): the C0 and C1
/// controls but U+0085, which an XML 1.1 document may hold only as
/// references.
pub fn restricted_char(c: char) -> bool {
    matches!(c as u32, 0x1..=0x8 | 0xB..=0xC | 0xE..=0x1F | 0x7F..=0x84 | 0x86..=0x9F)
}

/// May C stand RAW in query text? The CL engine's one owner,
/// FN::QUERY-TEXT-CHAR-P (cl plan-0246, decision 435), taken by this
/// reader (cl plan-0335, decision 532). A raw character is a permitted
/// character of the version in use — XML 1.0's Char under 3.1 with the 1.0
/// binding or none, XML 1.1's under the 1.1 binding and under 4.0 — and,
/// where REFERENCES (XQuery, which can write a character as a reference)
/// and the XML 1.1 rules apply (4.0, or the 1.1 binding), not a
/// [`restricted_char`]: XQuery 4.0 Extra-grammatical Constraints, `It is
/// RECOMMENDED that implementations should follow the XML 1.1 rules in
/// this respect' (taken; its `MAY allow C1 control characters to be used
/// directly' is not). XPath has no references, so a control its version's
/// Char admits stands raw there (decision 497).
pub fn query_text_char(c: char, references: bool, xml11: bool, v40: bool) -> bool {
    let rules11 = xml11 || v40;
    let permitted = xml_char(c) || (rules11 && (0x1..=0x1F).contains(&(c as u32)));
    permitted && !(references && rules11 && restricted_char(c))
}

/// The index of the first character of TEXT that [`query_text_char`]
/// refuses (FN::QUERY-TEXT-REFUSAL), or None. Printable ASCII, the bulk of
/// any query, is answered without asking.
pub fn query_text_refusal(text: &[char], references: bool, xml11: bool, v40: bool) -> Option<usize> {
    text.iter().position(|&c| !(matches!(c, ' '..='~') || query_text_char(c, references, xml11, v40)))
}

fn match_xml(peg: &Peg<'_>, x: Xml, p: usize) -> Option<usize> {
    match x {
        Xml::Char => peg.at(p).filter(|c| xml_char(*c)).map(|_| p + 1),
        Xml::S => {
            let mut e = p;
            while peg.at(e).is_some_and(is_xml_space) {
                e += 1;
            }
            (e > p).then_some(e)
        }
        Xml::NCName => match_ncname(peg, p),
        // NOTHING IS SKIPPED AROUND THE COLON
        Xml::QName => match_ncname(peg, p).map(|e| if peg.at(e) == Some(':') { match_ncname(peg, e + 1).unwrap_or(e) } else { e }),
        Xml::PITarget => match_ncname(peg, p).filter(|e| !(e - p == 3 && peg.text(p, *e).eq_ignore_ascii_case("xml"))),
        Xml::CharRef => {
            if !(peg.at(p) == Some('&') && peg.at(p + 1) == Some('#')) {
                return None;
            }
            let hex = peg.at(p + 2) == Some('x');
            let start = if hex { p + 3 } else { p + 2 };
            let mut e = start;
            while peg.at(e).is_some_and(|c| if hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() }) {
                e += 1;
            }
            (e > start && peg.at(e) == Some(';')).then_some(e + 1)
        }
    }
}

/// Whitespace skipped BEFORE entry (the XQuery side's rule), never inside.
pub fn match_xml_production(peg: &mut Peg<'_>, x: Xml, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let p = peg.skip_ignorable(pos);
    match match_xml(peg, x, p) {
        Some(e) => {
            out.push(Kid::T(p, e));
            Some(e)
        }
        None => {
            peg.note_failure(p, Expect::What(match x {
                Xml::Char => "a character",
                Xml::S => "whitespace",
                Xml::NCName => "an NCName",
                Xml::QName => "a QName",
                Xml::PITarget => "a PI target",
                Xml::CharRef => "a character reference",
            }));
            None
        }
    }
}

// ---------------------------------------------------------------
// xgc:reserved-function-names

/// An unprefixed name of A.3 (the JSON's list), as written.
pub fn reserved_function_name(text: &str) -> bool {
    reserved_function_name_in(text, false)
}

/// notes.lisp RESERVED-FUNCTION-NAME-P: of XQuery 3.1's A.3, or under the
/// 4.0 grammar the draft's A.4 (xnode, enum, fn, jnode, record and type
/// added, empty-sequence no longer listed; cl plan-0353).
pub fn reserved_function_name_in(text: &str, v40: bool) -> bool {
    let list: &[&str] = if v40 { &grammar40::RESERVED_FUNCTION_NAMES } else { &RESERVED_FUNCTION_NAMES };
    reserved_in(text, list)
}

fn reserved_in(text: &str, list: &[&str]) -> bool {
    !text.contains(':') && !(text.chars().count() > 1 && text.starts_with('Q')) && list.contains(&text.trim_matches(is_xml_space))
}

fn reserved_name_guard(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mark = out.len();
    let end = peg.match_term(peg.term(prod), pos, out)?;
    let eqname = out[mark..].iter().find_map(|k| match k {
        Kid::N(n) if n.prod == p::EQName => Some((n.start, n.end)),
        _ => None,
    });
    if let Some((s, e)) = eqname {
        // the XPath mode under 4.0 the XPath 4.0 draft's A.4 (cl plan-0360)
        let reserved = if peg.xpath40 { reserved_in(&peg.text(s, e), &grammar_xpath40::RESERVED_FUNCTION_NAMES) } else { reserved_function_name_in(&peg.text(s, e), peg.grammar40) };
        if reserved {
            out.truncate(mark);
            return None;
        }
    }
    Some(end)
}

/// CommonContent: at `{{' it is the escaped brace (XQuery 3.1 §3.9.1), and
/// not from the whitespace in front of it.
fn match_common_content(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let brace = skip_whitespace_and_comments(peg, pos);
    if !peg.looking_at(brace, "{{") {
        peg.match_term(peg.term(prod), pos, out)
    } else if brace == pos {
        peg.match_literal("{{", pos, out)
    } else {
        None
    }
}

// ---------------------------------------------------------------
// XPath mode (plan-0027 R1)

fn refuse(peg: &mut Peg<'_>, prod: u16, pos: usize, _out: &mut Vec<Kid>) -> Option<usize> {
    let _ = prod;
    peg.note_failure(pos, Expect::What("an XPath expression (this is XQuery syntax)"));
    None
}

/// XPath 3.1 [116] StringLiteral ::= ('"' (EscapeQuot | [^"])* '"') |
/// ("'" (EscapeApos | [^'])* "'"): any character but the delimiter, which
/// is written twice.
fn xpath_string_literal(peg: &mut Peg<'_>, _prod: u16, pos: usize, _out: &mut Vec<Kid>) -> Option<usize> {
    let q = peg.at(pos).filter(|c| *c == '"' || *c == '\'')?;
    let mut p = pos + 1;
    loop {
        match peg.at(p) {
            None => {
                peg.note_failure(p, Expect::What("the closing quote of a string literal"));
                return None;
            }
            Some(c) if c == q => {
                if peg.at(p + 1) == Some(q) {
                    p += 2;
                } else {
                    return Some(p + 1);
                }
            }
            Some(_) => p += 1,
        }
    }
}

/// XPath 3.1 [118] BracedURILiteral ::= "Q" "{" [^{}]* "}".
fn xpath_braced_uri_literal(peg: &mut Peg<'_>, _prod: u16, pos: usize, _out: &mut Vec<Kid>) -> Option<usize> {
    if !peg.looking_at(pos, "Q{") {
        peg.note_failure(pos, Expect::Lit("Q{"));
        return None;
    }
    let mut p = pos + 2;
    loop {
        match peg.at(p) {
            Some('}') => return Some(p + 1),
            Some('{') | None => {
                peg.note_failure(p, Expect::Lit("}"));
                return None;
            }
            Some(_) => p += 1,
        }
    }
}

/// The axis names XPath 4.0's Axis adds to XPath 3.1's (spec:xpath-40#axes
/// “Axes”): the four -or-self axes (PARSER:+OR-SELF-AXES+) and `item'.
pub const AXES_40: &[&str] = &["following-or-self", "following-sibling-or-self", "preceding-or-self", "preceding-sibling-or-self", "item"];

/// [113] ForwardAxis, and the names the mode adds to it, each `NAME ::',
/// the furthest read winning, the production's own on a tie: XPath 3.1 [42]
/// ForwardAxis has `namespace::', which XQuery 3.1 does not; under 4.0 the
/// draft's Axis (spec:xpath-40#axes “Axes”; notes.lisp
/// INSTALL-DRAFT-ALTERNATIVE "ForwardAxis" "Axis") has [`AXES_40`] too in
/// both modes, and `namespace::' in XQuery as well (spec:xquery-40#axes “Axes”:
/// `XQuery supports the namespace axis'). Until cl plan-0347 this reader
/// had the 3.1 names alone in every generation.
fn forward_axis(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mark = out.len();
    let mut end = peg.match_term(peg.term(prod), pos, out);
    let namespace = (peg.mode == Mode::XPath || peg.v40).then_some("namespace");
    let added = if peg.v40 { AXES_40 } else { &[] };
    for name in namespace.iter().chain(added) {
        let mut kids = Vec::new();
        let e = peg.match_literal(name, pos, &mut kids).and_then(|e| peg.match_literal("::", e, &mut kids));
        if let Some(e) = e.filter(|e| end.is_none_or(|a| *e > a)) {
            out.truncate(mark);
            out.extend(kids);
            end = Some(e);
        }
    }
    end
}

/// XPath 3.1 [8] ForExpr and [11] LetExpr, read over [41] FLWORExpr: one
/// for clause of plain bindings (`$V in E', no type, no `at', no `allowing
/// empty') or one let clause (`$V := E'), then return.
fn xpath_flwor(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mark = out.len();
    let end = peg.match_term(peg.term(prod), pos, out)?;
    let subs: Vec<&Node> = out[mark..]
        .iter()
        .filter_map(|k| match k {
            Kid::N(n) => Some(&**n),
            _ => None,
        })
        .collect();
    let ok = subs.len() == 2 && subs[1].prod == p::ReturnClause && subs[0].prod == p::InitialClause && simple_initial_clause(subs[0]);
    if ok {
        Some(end)
    } else {
        out.truncate(mark);
        peg.note_failure(pos, Expect::What("an XPath for or let expression"));
        None
    }
}

fn plain_binding(b: &Node) -> bool {
    b.subs().all(|s| s.prod == p::VarName || s.prod == p::ExprSingle)
}

fn simple_initial_clause(c: &Node) -> bool {
    // InitialClause ::= ForClause | LetClause | WindowClause
    let Some(clause) = c.subs().next() else { return false };
    if clause.prod == p::ForClause {
        clause.children(p::ForBinding).iter().all(|b| plain_binding(b))
    } else if clause.prod == p::LetClause {
        clause.children(p::LetBinding).iter().all(|b| plain_binding(b))
    } else {
        false
    }
}

/// XPath 3.1 [16] QuantifiedExpr: no TypeDeclaration.
fn xpath_quantified(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mark = out.len();
    let end = peg.match_term(peg.term(prod), pos, out)?;
    if out[mark..].iter().any(|k| matches!(k, Kid::N(n) if n.prod == p::TypeDeclaration)) {
        out.truncate(mark);
        peg.note_failure(pos, Expect::What("an XPath quantified expression (no type declaration)"));
        None
    } else {
        Some(end)
    }
}

/// XPath's tokenizer takes the longest token (XPath 3.1 A.2.1 Terminal
/// Symbols): after `?', `a:true' is ONE token, a QName, and a KeySpecifier
/// is an NCName, so `$m?a:true()' is XPST0003 in XPath where the
/// scannerless XQuery reader reads the key `a' and a map entry's `:'.
fn xpath_key_specifier(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mark = out.len();
    let end = peg.match_term(peg.term(prod), pos, out)?;
    let ncname = out[mark..].iter().any(|k| matches!(k, Kid::N(n) if n.prod == p::NCName));
    if ncname && peg.at(end) == Some(':') && peg.at(end + 1).is_some_and(is_name_start_char_nc) {
        out.truncate(mark);
        peg.note_failure(end, Expect::What("a lookup key (a QName is no NCName)"));
        return None;
    }
    Some(end)
}

/// The override for each production in MODE, by index.
pub fn override_table(mode: Mode) -> &'static [Option<Override>] {
    static XQ: OnceLock<Vec<Option<Override>>> = OnceLock::new();
    static XP: OnceLock<Vec<Option<Override>>> = OnceLock::new();
    let build = |mode: Mode| {
        let mut t: Vec<Option<Override>> = vec![None; PRODUCTIONS.len()];
        let guard: Override = reserved_name_guard;
        t[p::FunctionCall as usize] = Some(guard);
        t[p::NamedFunctionRef as usize] = Some(guard);
        t[p::FunctionDecl as usize] = Some(guard);
        t[p::CommonContent as usize] = Some(match_common_content);
        t[p::ForwardAxis as usize] = Some(forward_axis);
        if mode == Mode::XPath {
            t[p::StringLiteral as usize] = Some(xpath_string_literal);
            t[p::BracedURILiteral as usize] = Some(xpath_braced_uri_literal);
            for q in [
                p::DirectConstructor,
                p::ComputedConstructor,
                p::OrderedExpr,
                p::UnorderedExpr,
                p::StringConstructor,
                p::ExtensionExpr,
                p::ValidateExpr,
                p::TypeswitchExpr,
                p::SwitchExpr,
                p::TryCatchExpr,
                p::Annotation,
            ] {
                t[q as usize] = Some(refuse);
            }
            t[p::FLWORExpr as usize] = Some(xpath_flwor);
            t[p::QuantifiedExpr as usize] = Some(xpath_quantified);
            t[p::KeySpecifier as usize] = Some(xpath_key_specifier);
        }
        t
    };
    match mode {
        Mode::XQuery => XQ.get_or_init(|| build(Mode::XQuery)),
        Mode::XPath => XP.get_or_init(|| build(Mode::XPath)),
    }
}

// ---------------------------------------------------------------
// XQuery 4.0's overrides (cl plan-0353): notes.lisp's arms that test
// `*language-version*' :4.0, installed only in the 4.0 grammar's table
// ([`override_table_40`]), so no 3.1 reading meets one.

use grammar40::p as q;

/// INSTALL-FUNCTION-DECLARATION-TERM's term: [32] FunctionDecl with its
/// ParamList read as the draft's ParamListWithDefaults (spec:xquery-40#FunctionDeclns
/// “Function Declarations”: `ParamWithDefault ::= VarNameAndType (":="
/// ExprSingle)?'), made once from the 3.1 term.
fn function_declaration_term_40() -> &'static T {
    fn subst(t: &'static T, from: u16, to: u16) -> &'static T {
        let leak = |t: T| -> &'static T { Box::leak(Box::new(t)) };
        let all = |ts: &'static [T]| -> &'static [T] {
            let v: Vec<T> = ts.iter().map(|x| clone_term(subst(x, from, to))).collect();
            Box::leak(v.into_boxed_slice())
        };
        match t {
            T::Nt(k, u) if *k == from => leak(T::Nt(to, *u)),
            T::Opt(x) => leak(T::Opt(subst(x, from, to))),
            T::Star(x) => leak(T::Star(subst(x, from, to))),
            T::Plus(x) => leak(T::Plus(subst(x, from, to))),
            T::Seq(xs) => leak(T::Seq(all(xs))),
            T::Alt(xs) => leak(T::Alt(all(xs))),
            T::Diff(a, b) => leak(T::Diff(subst(a, from, to), subst(b, from, to))),
            other => other,
        }
    }
    fn clone_term(t: &'static T) -> T {
        match t {
            T::Lit(s) => T::Lit(s),
            T::Class(c) => T::Class(c),
            T::Nt(k, u) => T::Nt(*k, *u),
            T::XmlNt(x) => T::XmlNt(*x),
            T::Opt(x) => T::Opt(x),
            T::Star(x) => T::Star(x),
            T::Plus(x) => T::Plus(x),
            T::Seq(xs) => T::Seq(xs),
            T::Alt(xs) => T::Alt(xs),
            T::Diff(a, b) => T::Diff(a, b),
        }
    }
    static TERM: OnceLock<&'static T> = OnceLock::new();
    TERM.get_or_init(|| subst(&PRODUCTIONS[p::FunctionDecl as usize].term, q::ParamList, q::ParamListWithDefaults))
}

/// [32] FunctionDecl under 4.0: the reserved-name guard over
/// [`function_declaration_term_40`].
fn function_decl_40(peg: &mut Peg<'_>, _prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mark = out.len();
    let end = peg.match_term(function_declaration_term_40(), pos, out)?;
    let eqname = out[mark..].iter().find_map(|k| match k {
        Kid::N(n) if n.prod == p::EQName => Some((n.start, n.end)),
        _ => None,
    });
    if let Some((s, e)) = eqname {
        if reserved_function_name_in(&peg.text(s, e), true) {
            out.truncate(mark);
            return None;
        }
    }
    Some(end)
}

/// INSTALL-UNRESERVED-NAME-GUARD: the draft's UnreservedName (its EQName)
/// and UnreservedNCName (its NCName) fail where the plain name is one of
/// A.1.2's unreserved-name keywords (XQuery 4.0 A.1.2 Extra-grammatical
/// Constraints, Constraint: unreserved-name: `XQuery 4.0 allows the name
/// NNN to be written as a plain NCName only if it is not a reserved
/// keyword') — the draft's whole disambiguation of a map constructor
/// without `map' from an enclosed expression: `element union {$map}' is
/// the union of `element' and a map.
fn unreserved_name_guard(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let child = if prod == q::UnreservedName { p::EQName } else { p::NCName };
    let mark = out.len();
    let end = peg.match_term(peg.term(prod), pos, out)?;
    let name = out[mark..].iter().find_map(|k| match k {
        Kid::N(n) if n.prod == child => Some((n.start, n.end)),
        _ => None,
    });
    if let Some((s, e)) = name {
        if grammar40::UNRESERVED_NAME_KEYWORDS.contains(&peg.text(s, e).trim_matches(is_xml_space)) {
            out.truncate(mark);
            return None;
        }
    }
    Some(end)
}

/// MATCH-STRING-TEMPLATE-VARIABLE-PART: only at its own `{', and not at
/// `{{', the fixed part's escaped brace (spec:xquery-40#id-string-templates
/// “String Templates”: `any occurrence of {{ within the fixed part is
/// interpreted as an escaped left curly bracket').
fn string_template_variable_part(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    if peg.at(pos) == Some('{') && !peg.looking_at(pos, "{{") {
        peg.match_term(peg.term(prod), pos, out)
    } else {
        None
    }
}

/// MATCH-STRING-TEMPLATE: not at ``[, a string constructor's start
/// (spec:xquery-40#id-string-templates “String Templates”: `the construct
/// ``[1] is not recognized as a StringTemplate followed by a predicate').
fn string_template(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    if peg.looking_at(pos, "``[") {
        None
    } else {
        peg.match_term(peg.term(prod), pos, out)
    }
}

/// What INSTALL-DRAFT-ALTERNATIVE offers a 3.1 production beside its own
/// term: a draft production's term, or a term written as notes.lisp
/// writes it.
enum Alternative {
    Draft(u16),
    Term(&'static T),
}

static ITEM_TYPE_JNODE: T = T::Nt(q::JNodeType, false);
static ITEM_TYPE_XNODE: T = T::Nt(q::AnyXNodeType, false);
/// The draft's MethodCall as one more postfix of [121] PostfixExpr's loop
/// (notes.lisp's PostfixExpr alternative).
static POSTFIX_40: T = T::Seq(&[
    T::Nt(q::PrimaryExpr, false),
    T::Star(&T::Alt(&[
        T::Nt(q::Predicate, false),
        T::Nt(q::ArgumentList, false),
        T::Nt(q::Lookup, false),
        T::Seq(&[T::Lit("=?>"), T::Nt(q::NCName, false), T::Nt(q::PositionalArgumentList, false)]),
    ])),
]);

static ITEM_TYPE_ALTERNATIVES: [Alternative; 2] = [Alternative::Term(&ITEM_TYPE_JNODE), Alternative::Term(&ITEM_TYPE_XNODE)];
static POSTFIX_ALTERNATIVES: [Alternative; 1] = [Alternative::Term(&POSTFIX_40)];

/// The draft alternatives notes.lisp installs, by the 3.1 production.
fn draft_alternatives(prod: u16) -> &'static [Alternative] {
    use Alternative::*;
    match prod {
        x if x == q::AnyFunctionTest => &[Draft(q::AnyFunctionType)],
        x if x == q::TypedFunctionTest => &[Draft(q::TypedFunctionType)],
        x if x == q::ParenthesizedItemType => &[Draft(q::ChoiceItemType)],
        x if x == q::AtomicOrUnionType => &[Draft(q::EnumerationType)],
        x if x == q::TypedMapTest => &[Draft(q::TypedMapType)],
        x if x == q::MapTest => &[Draft(q::RecordType)],
        x if x == q::ForBinding => &[Draft(q::ForMemberBinding), Draft(q::ForEntryBinding)],
        x if x == q::ElementTest => &[Draft(q::ElementNodeType)],
        x if x == q::AttributeTest => &[Draft(q::AttributeNodeType)],
        x if x == q::DocumentTest => &[Draft(q::DocumentNodeType)],
        x if x == q::AnnotatedDecl => &[Draft(q::ItemTypeDecl), Draft(q::LabeledRecordTypeDecl)],
        x if x == q::ItemType => &ITEM_TYPE_ALTERNATIVES,
        x if x == q::PostfixExpr => &POSTFIX_ALTERNATIVES,
        x if x == q::ContextItemDecl => &[Draft(q::ContextValueDecl)],
        _ => &[],
    }
}

/// INSTALL-DRAFT-ALTERNATIVE: the 3.1 production PROD matched by its own
/// term and by each draft alternative, the furthest read winning, the 3.1
/// production on a tie, then the earlier alternative.
fn draft_alternative(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mark = out.len();
    let mut end = peg.match_term(peg.term(prod), pos, out);
    for alt in draft_alternatives(prod) {
        let t: &'static T = match alt {
            Alternative::Draft(k) => &draft_production(*k).expect("a draft production").term,
            Alternative::Term(t) => t,
        };
        let mut kids = Vec::new();
        if let Some(e) = peg.match_term(t, pos, &mut kids) {
            if end.is_none_or(|a| e > a) {
                out.truncate(mark);
                out.extend(kids);
                end = Some(e);
            }
        }
    }
    end
}

/// The draft's UnionNodeTest and DynamicNodeTest, written over the 3.1
/// NodeTest (MATCH-NODE-TEST).
static UNION_OR_DYNAMIC_NODE_TEST: T = T::Alt(&[
    T::Seq(&[T::Lit("("), T::Nt(q::NodeTest, false), T::Star(&T::Seq(&[T::Lit("|"), T::Nt(q::NodeTest, false)])), T::Lit(")")]),
    T::Nt(q::EnclosedExpr, false),
]);

/// MATCH-NODE-TEST: [118] NodeTest, and the draft's JNodeType and
/// AnyXNodeType as a step's type test (MATCH-SIMPLE-NODE-TEST, the longer
/// match winning); where none of those matches and the test follows an
/// axis's `::' or `@', the draft's UnionNodeTest or DynamicNodeTest
/// (spec:xpath-40#abbrev “Abbreviated Syntax”: `An abbreviated axis step
/// that omits the axis name must use a SimpleNodeTest rather than a
/// UnionNodeTest or an EnclosedExpr').
fn node_test_40(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mark = out.len();
    let mut end = peg.match_term(peg.term(prod), pos, out);
    for t in [&ITEM_TYPE_JNODE, &ITEM_TYPE_XNODE] {
        let mut kids = Vec::new();
        if let Some(e) = peg.match_term(t, pos, &mut kids) {
            if end.is_none_or(|a| e > a) {
                out.truncate(mark);
                out.extend(kids);
                end = Some(e);
            }
        }
    }
    if end.is_some() {
        return end;
    }
    let mut b = pos;
    while b > 0 && matches!(peg.at(b - 1), Some(' ' | '\t' | '\n' | '\r')) {
        b -= 1;
    }
    let after_axis = b > 0 && (peg.at(b - 1) == Some('@') || (b > 1 && peg.looking_at(b - 2, "::")));
    if after_axis {
        peg.match_term(&UNION_OR_DYNAMIC_NODE_TEST, pos, out)
    } else {
        None
    }
}

/// The draft's braced cases over 3.1's CaseClause and VarName
/// (MATCH-TYPESWITCH-EXPR).
static BRACED_TYPESWITCH: T = T::Seq(&[
    T::Lit("typeswitch"),
    T::Lit("("),
    T::Nt(q::Expr, false),
    T::Lit(")"),
    T::Lit("{"),
    T::Plus(&T::Nt(q::CaseClause, false)),
    T::Lit("default"),
    T::Opt(&T::Seq(&[T::Lit("$"), T::Nt(q::VarName, false)])),
    T::Lit("return"),
    T::Nt(q::ExprSingle, false),
    T::Lit("}"),
]);

/// MATCH-TYPESWITCH-EXPR: [74] TypeswitchExpr, and where it does not
/// match the same cases between curly brackets (the draft: `The curly
/// brackets in a typeswitch expression are optional').
fn typeswitch_40(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    match peg.match_term(peg.term(prod), pos, out) {
        Some(e) => Some(e),
        None => peg.match_term(&BRACED_TYPESWITCH, pos, out),
    }
}

/// KEYWORD-ASSIGNMENT-FOLLOWS-P: is the next terminal at POS `:='?
fn keyword_assignment_follows(peg: &mut Peg<'_>, pos: usize) -> bool {
    let p = skip_whitespace_and_comments(peg, pos);
    peg.looking_at(p, ":=")
}

/// MATCH-POSITIONAL-ARGUMENTS: the draft's PositionalArguments ::=
/// (Argument ++ ","), stopping before an Argument a `:=' follows — the
/// EQName of a KeywordArgument (spec:xquery-40#id-function-calls “Static
/// Function Call Syntax”: `The argument list consists of zero or more
/// positional arguments, followed by zero or more keyword arguments').
fn positional_arguments(peg: &mut Peg<'_>, _prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let mut acc = Vec::new();
    let mut end = peg.match_production(p::Argument, pos, &mut acc)?;
    if keyword_assignment_follows(peg, end) {
        return None;
    }
    loop {
        let mut more = Vec::new();
        let Some(comma) = peg.match_literal(",", end, &mut more) else { break };
        let Some(arg) = peg.match_production(p::Argument, comma, &mut more) else { break };
        if keyword_assignment_follows(peg, arg) {
            break;
        }
        acc.extend(more);
        end = arg;
    }
    out.extend(acc);
    Some(end)
}

/// INSTALL-DIGIT-RUN-OVERRIDE: the draft's Digits, HexDigits and
/// BinaryDigits, `D ((D | "_")* D)?', as the longest run of digits and
/// underscores that begins and ends with a digit (spec:xquery-40#id-numeric-literals
/// “Numeric Literals”: `Underscores must not appear at the beginning or
/// end of a sequence of digits, only in intermediate positions').
fn digit_run(peg: &mut Peg<'_>, prod: u16, pos: usize, out: &mut Vec<Kid>) -> Option<usize> {
    let digit = |c: char| {
        if prod == q::HexDigits {
            c.is_ascii_hexdigit()
        } else if prod == q::BinaryDigits {
            c == '0' || c == '1'
        } else {
            c.is_ascii_digit()
        }
    };
    match peg.at(pos) {
        Some(c) if digit(c) => {
            let mut last = pos + 1;
            let mut e = pos + 1;
            while let Some(c) = peg.at(e) {
                if c == '_' || digit(c) {
                    if digit(c) {
                        last = e + 1;
                    }
                    e += 1;
                } else {
                    break;
                }
            }
            out.push(Kid::T(pos, last));
            Some(last)
        }
        _ => {
            peg.note_failure(pos, Expect::What("a digit"));
            None
        }
    }
}

/// The override for each key of the composed 4.0 grammar in MODE: the 3.1
/// names' as [`override_table`] has them, and in XQuery the 4.0 arms of
/// notes.lisp (cl plan-0353).
pub fn override_table_40(mode: Mode) -> &'static [Option<Override>] {
    static XQ: OnceLock<Vec<Option<Override>>> = OnceLock::new();
    static XP: OnceLock<Vec<Option<Override>>> = OnceLock::new();
    let build = |mode: Mode| {
        let mut t: Vec<Option<Override>> = vec![None; KEY_COUNT];
        t[..PRODUCTIONS.len()].copy_from_slice(override_table(mode));
        if mode == Mode::XQuery {
            t[p::FunctionDecl as usize] = Some(function_decl_40);
            t[q::UnreservedName as usize] = Some(unreserved_name_guard);
            t[q::UnreservedNCName as usize] = Some(unreserved_name_guard);
            t[q::StringTemplateVariablePart as usize] = Some(string_template_variable_part);
            t[q::StringTemplate as usize] = Some(string_template);
            for k in [
                q::AnyFunctionTest,
                q::TypedFunctionTest,
                q::ParenthesizedItemType,
                q::AtomicOrUnionType,
                q::TypedMapTest,
                q::MapTest,
                q::ForBinding,
                q::ElementTest,
                q::AttributeTest,
                q::DocumentTest,
                q::AnnotatedDecl,
                q::ItemType,
                q::PostfixExpr,
                q::ContextItemDecl,
            ] {
                t[k as usize] = Some(draft_alternative);
            }
            t[q::NodeTest as usize] = Some(node_test_40);
            t[q::TypeswitchExpr as usize] = Some(typeswitch_40);
            t[q::PositionalArguments as usize] = Some(positional_arguments);
            for k in [q::Digits, q::HexDigits, q::BinaryDigits] {
                t[k as usize] = Some(digit_run);
            }
        }
        t
    };
    match mode {
        Mode::XQuery => XQ.get_or_init(|| build(Mode::XQuery)),
        Mode::XPath => XP.get_or_init(|| build(Mode::XPath)),
    }
}

/// The override for each key of the composed XPath 4.0 grammar (cl
/// plan-0360): notes.lisp's overrides are installed by NAME and read the
/// production they are handed, so the XPath mode under :4.0 meets every
/// one XQuery 4.0 does ([`override_table_40`]'s XQuery table) at the names
/// its grammar reaches, and no other. The XPath 3.1 REC's grammar itself
/// says what the 3.1 XPath mode's overrides say of XQuery's (its string and
/// braced-URI literals, no XQuery-only expression, ForExpr and LetExpr, the
/// untyped QuantifiedExpr); and the longest-token KeySpecifier, which holds
/// the 3.1 XPath mode to src/parser's tokenizer, is not the CL XPath 4.0
/// mode's reading (`map{$m?a:true()}' reads there: MapConstructor-025a).
pub fn override_table_xpath40() -> &'static [Option<Override>] {
    static XP: OnceLock<Vec<Option<Override>>> = OnceLock::new();
    XP.get_or_init(|| {
        let mut t: Vec<Option<Override>> = vec![None; grammar_xpath40::KEY_COUNT];
        t[..KEY_COUNT].copy_from_slice(override_table_40(Mode::XQuery));
        t
    })
}
