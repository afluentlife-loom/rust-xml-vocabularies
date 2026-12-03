//! The URL-fragment parser (the CL module's parser.lisp). The XPointer
//! Framework's §3 grammar:
//!
//! ```text
//! Pointer       ::= Shorthand | SchemeBased
//! Shorthand     ::= NCName
//! SchemeBased   ::= PointerPart (S? PointerPart)*
//! PointerPart   ::= SchemeName '(' SchemeData ')'
//! SchemeName    ::= QName
//! SchemeData    ::= EscapedData*   -- balanced parentheses inside
//! ```
//!
//! Inside SchemeData, parentheses nest, and `^(', `^)' and `^^' escape;
//! white space between parts is skipped. Leading white space is trimmed,
//! trailing is not (as the CL parser trims), so `B1 ' is no shorthand.

use crate::{syntax, XPointerError};
use xdm::value::{is_name_char, is_name_start_char_nc};

/// A parsed pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pointer {
    Shorthand(String),
    SchemeBased(Vec<Part>),
}

/// One PointerPart: its SchemeName split as a QName, and its SchemeData
/// with the `^' escapes resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub prefix: Option<String>,
    pub local: String,
    pub body: String,
}

const WS: [char; 4] = [' ', '\t', '\n', '\r'];

/// A permissible NCName start character: XML 1.0 (Fifth Edition) §2.3 [4]
/// NameStartChar without `:' (Namespaces in XML 1.0 §3 [4] NCName) — not
/// Unicode's alphabetic class, which both under- and over-accepts (the CL
/// module's cells: U+02C2 is one, U+00B5 is not).
pub fn ncname_start_char(c: char) -> bool {
    is_name_start_char_nc(c)
}

/// A permissible NCName character: XML 1.0 §2.3 [4a] NameChar without `:'.
pub fn ncname_char(c: char) -> bool {
    c != ':' && is_name_char(c)
}

/// TEXT is a shorthand pointer: an NCName.
pub fn is_shorthand(text: &str) -> bool {
    let mut cs = text.chars();
    matches!(cs.next(), Some(c) if ncname_start_char(c)) && cs.all(ncname_char)
}

/// TEXT parsed as an XPointer URL fragment.
pub fn parse(text: &str) -> Result<Pointer, XPointerError> {
    let s = text.trim_start_matches(WS);
    if s.is_empty() {
        return syntax("empty XPointer".into());
    }
    if !s.contains('(') && is_shorthand(s) {
        return Ok(Pointer::Shorthand(s.to_string()));
    }
    let cs: Vec<char> = s.chars().collect();
    let mut parts = Vec::new();
    let mut pos = 0;
    while pos < cs.len() {
        let (part, next) = parse_part(&cs, pos, s)?;
        parts.push(part);
        pos = next;
        while pos < cs.len() && WS.contains(&cs[pos]) {
            pos += 1;
        }
    }
    Ok(Pointer::SchemeBased(parts))
}

fn parse_part(cs: &[char], pos: usize, s: &str) -> Result<(Part, usize), XPointerError> {
    let mut end = pos;
    while end < cs.len() && (ncname_char(cs[end]) || cs[end] == ':') {
        end += 1;
    }
    if end == pos {
        return syntax(format!("expected scheme name at position {pos} in {s:?}"));
    }
    let qname: String = cs[pos..end].iter().collect();
    if cs.get(end) != Some(&'(') {
        return syntax(format!("expected '(' after scheme name {qname:?} at position {end} in {s:?}"));
    }
    let (prefix, local) = split_qname(&qname)?;
    let (body, next) = parse_scheme_data(cs, end + 1, s)?;
    Ok((Part { prefix, local, body }, next))
}

fn split_qname(q: &str) -> Result<(Option<String>, String), XPointerError> {
    match q.find(':') {
        None => Ok((None, q.to_string())),
        Some(0) => syntax(format!("QName cannot start with ':' ({q:?})")),
        Some(i) if i == q.len() - 1 => syntax(format!("QName cannot end with ':' ({q:?})")),
        Some(i) => Ok((Some(q[..i].to_string()), q[i + 1..].to_string())),
    }
}

/// SchemeData from START (just after the opening `('): the unescaped body
/// and the position just after its closing `)'.
fn parse_scheme_data(cs: &[char], start: usize, s: &str) -> Result<(String, usize), XPointerError> {
    let mut depth = 1;
    let mut out = String::new();
    let mut pos = start;
    while pos < cs.len() {
        match cs[pos] {
            '^' => {
                match cs.get(pos + 1) {
                    None => return syntax(format!("dangling '^' escape at end of scheme data in {s:?}")),
                    Some(&c @ ('(' | ')' | '^')) => out.push(c),
                    Some(c) => return syntax(format!("illegal '^' escape '^{c}' at position {pos} in {s:?}")),
                }
                pos += 2;
            }
            '(' => {
                depth += 1;
                out.push('(');
                pos += 1;
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Ok((out, pos + 1));
                }
                out.push(')');
                pos += 1;
            }
            c => {
                out.push(c);
                pos += 1;
            }
        }
    }
    syntax(format!("unterminated scheme data: missing closing ')' in {s:?}"))
}

/// An xmlns() body, `PREFIX=URI' (the xmlns() scheme): PREFIX an NCName,
/// both sides trimmed and non-empty.
pub fn parse_xmlns_body(body: &str) -> Result<(String, String), XPointerError> {
    let split = body.find('=').map(|i| (body[..i].trim_matches(WS), body[i + 1..].trim_matches(WS)));
    match split {
        Some((p, u)) if !p.is_empty() && !u.is_empty() => {
            if !is_shorthand(p) {
                return syntax(format!("xmlns() prefix {p:?} is not a valid NCName"));
            }
            Ok((p.to_string(), u.to_string()))
        }
        _ => syntax(format!("xmlns() body must be PREFIX=URI, got {body:?}")),
    }
}
