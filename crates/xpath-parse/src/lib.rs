//! XPath 3.1 text read by a HAND-WRITTEN parser into the CL engine's IR
//! (plan-0213 S1): src/parser's lexer, fixup lexer and grammar ported as
//! a scanner and a recursive descent, so an expression reads to the IR the
//! engine's own XPath parser builds — the IR the export carries and
//! xpath-ir evaluates — with no Lisp image and no generated grammar.
//!
//! - [`parse`]: text to the IR as an s-expression ([`Sx`]), or the
//!   engine's static error (XPST0003 for text that is not XPath 3.1, as
//!   the engine's parser says it);
//! - [`wire`]: the same, written as the export's JSON by the port's own
//!   IR->JSON (`xquery_parser::write`) in an explicit static context
//!   ([`Statics`]: the statically known namespaces and the default
//!   element namespace) — a refusal written as the export writes one,
//!   `{"h":"static-error","a":[CODE]}`.
//!
//! The generation read is XPath 3.1: XPath 4.0's tokens are lexed, as the
//! engine lexes them, and refused where the 3.1 grammar has no rule
//! (REQUIRE-XPATH-40). [`parse_in`] and [`wire_in`] read under a
//! [`Generation`]; under XPath 4.0 the reserved function names are the
//! draft's, `empty-sequence(…)' is a call and `text {…}' / `comment {…}'
//! are the computed constructors (cl plan-0230's B7 and N1, taken by cl
//! plan-0311); `item::' is an axis, a URIQualifiedName may have a prefix
//! (`Q{U}P:L'), and `fn(', `enum(', `record(', `jnode(', `xnode(' open the
//! inline function and the enumeration, record, JNode and XNode types (cl
//! plan-0321); focus functions, keyless map entries, keyword arguments, the
//! computed document, element, attribute, namespace and processing-instruction
//! constructors, QName literals, the -or-self axes, union and dynamic node
//! tests, radix and underscored literals, an arrow to a function item and a
//! map type keyed by an item type are read (cl plan-0325) — every other 4.0
//! production is refused under 4.0 too, as the port reads none yet (a map
//! constructor without `map', the mapping arrow and the pipeline operator,
//! choice types, literal lookup keys among them). An arrow's target is named
//! as the engine names it since cl plan-0309, under 3.1 any NCName before
//! `(' (cl plan-0325). Variables and functions are not the parser's: an
//! undeclared variable (XPST0008), an unknown function (XPST0017) and an
//! unbound prefix (XPST0081) are the plan's, xpath-ir's.
//!
//! The descent nests at most [`grammar::MAX_DEPTH`] levels (a LALR parser
//! has a stack of its own), [`grammar::PAGE_MAX_DEPTH`] where the host
//! bounds the descent (a page; cl plan-0559); deeper text is refused with
//! XPST0003 rather than overflowing the caller's stack.

pub mod grammar;
pub mod lex;

pub use xquery_parser::json::Json;
pub use xquery_parser::sx::Sx;
pub use xquery_parser::write::{Statics, IMPLICIT_NAMESPACES};

/// A refusal: the W3C code and where.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseError {
    pub code: String,
    pub message: String,
    /// The character offset the refusal was made at.
    pub position: usize,
}

impl ParseError {
    pub fn syntax(position: usize, message: impl Into<String>) -> ParseError {
        ParseError::coded("XPST0003", position, message)
    }

    /// A static error the parser raises under its own code (XPST0154,
    /// XPST0021), as the engine's PARSE-XPATH does.
    pub fn coded(code: &str, position: usize, message: impl Into<String>) -> ParseError {
        ParseError { code: code.into(), message: message.into(), position }
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for ParseError {}

/// The language generation a text is read under, CK:*LANGUAGE-VERSION*'s
/// :3.1 or :4.0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Generation {
    #[default]
    Xpath31,
    Xpath40,
}

/// TEXT read to the engine's IR (PARSE-XPATH under XPath 3.1).
pub fn parse(text: &str) -> Result<Sx, ParseError> {
    parse_in(text, Generation::Xpath31)
}

/// TEXT read to the engine's IR under GEN (PARSE-XPATH with
/// CK:*LANGUAGE-VERSION* bound to it), after the engine's XPath doors ask
/// FN::REFUSE-RAW-XPATH-NON-CHAR: a raw character not a Char of GEN's
/// version — U+0000, U+FFFE, U+FFFF; under 3.1 (no XML 1.1 binding here) a
/// C0 control too — is XPST0003 before anything is lexed
/// ([`xquery_parser::notes::query_text_refusal`] without references; cl
/// plan-0338, decision 540).
pub fn parse_in(text: &str, gen: Generation) -> Result<Sx, ParseError> {
    let chars: Vec<char> = text.chars().collect();
    if let Some(p) = xquery_parser::notes::query_text_refusal(&chars, false, false, gen == Generation::Xpath40) {
        return Err(ParseError::syntax(p, format!("a character XPath text may hold raw, not U+{:04X}", chars[p] as u32)));
    }
    let tokens = lex::fixup(lex::base_tokens(&chars, gen)?, gen);
    let ir = grammar::Parser::new(tokens, chars.len(), gen).xpath()?;
    // where the host bounds the descent (a page), the IR a chain read flat
    // nests is bounded too, as xquery-parser bounds it (cl plan-0559)
    if xquery_parser::host::descent_bound().is_some() && ir.depth() > xquery_parser::host::PAGE_NESTING {
        return Err(ParseError::syntax(chars.len(), format!("the expression nests deeper than this host's stack takes: its IR nests {} deep, past {} (xdm::host::PAGE_NESTING)", ir.depth(), xquery_parser::host::PAGE_NESTING)));
    }
    Ok(ir)
}

/// Why [`wire`] wrote nothing: the IR has a shape the exporter does not
/// write (its UNTRANSLATABLE).
#[derive(Clone, Debug, PartialEq)]
pub struct Untranslatable(pub String);

/// TEXT read and written as the export's wire form in the static context
/// ST; a refusal is the export's static-error node.
pub fn wire(text: &str, st: &Statics) -> Result<Json, Untranslatable> {
    wire_in(text, st, Generation::Xpath31)
}

/// [`wire`] under GEN.
pub fn wire_in(text: &str, st: &Statics, gen: Generation) -> Result<Json, Untranslatable> {
    match parse_in(text, gen) {
        Err(e) => Ok(static_error(&e.code)),
        Ok(ir) => st.ir(&ir).map_err(|u| Untranslatable(u.0)),
    }
}

/// The export's IR for a static error.
pub fn static_error(code: &str) -> Json {
    Json::Obj(vec![("h".into(), Json::Str("static-error".into())), ("a".into(), Json::Arr(vec![Json::Str(code.into())]))])
}

/// The static context XPath predeclares (XPath 3.1 §C.1's prefixes,
/// DOM::+IMPLICIT-NAMESPACE-BINDINGS+), with NAMESPACES before them and
/// DEFAULT the default element namespace.
pub fn statics(namespaces: &[(String, String)], default: &str) -> Statics {
    let mut ns = namespaces.to_vec();
    ns.extend(IMPLICIT_NAMESPACES.iter().map(|(p, u)| (p.to_string(), u.to_string())));
    Statics { namespaces: ns, default_element_namespace: default.to_string() }
}
