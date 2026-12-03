//! The element() scheme (W3C Recommendation 2003; the CL module's
//! scheme-element.lisp): `element(ID)', `element(/1/2/…)' — a child
//! sequence from the document element, `/1' being the document element
//! itself — and `element(ID/2/…)'. Positions count element children only,
//! from 1.

use crate::{id_source, parser, syntax, XPointerError};
use xdm::{NodeKind, NodeRef};

/// Where a body starts: the document element, or an ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Anchor {
    Root,
    Id(String),
}

const WS: [char; 4] = [' ', '\t', '\n', '\r'];

/// BODY parsed: its anchor and its positions.
pub fn parse_body(body: &str) -> Result<(Anchor, Vec<usize>), XPointerError> {
    let s = body.trim_matches(WS);
    if s.is_empty() {
        return syntax("empty element() body".into());
    }
    if let Some(rest) = s.strip_prefix('/') {
        return Ok((Anchor::Root, positions(rest)?));
    }
    let (name, rest) = match s.find('/') {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    if !parser::is_shorthand(name) {
        return syntax(format!("element() anchor {name:?} is not a valid NCName"));
    }
    Ok((Anchor::Id(name.to_string()), match rest {
        Some(r) => positions(r)?,
        None => Vec::new(),
    }))
}

/// `1/2/3' as positions: each segment read as Common Lisp's PARSE-INTEGER
/// with junk allowed reads it (white space, a sign, digits, the rest
/// ignored), and positive.
fn positions(s: &str) -> Result<Vec<usize>, XPointerError> {
    s.split('/')
        .map(|seg| match leading_integer(seg) {
            Some(n) if n > 0 => Ok(n as usize),
            _ => syntax(format!("element() position {seg:?} must be a positive integer")),
        })
        .collect()
}

fn leading_integer(seg: &str) -> Option<i64> {
    let t = seg.trim_start_matches(|c: char| c.is_whitespace());
    let (neg, digits) = match t.chars().next() {
        Some('-') => (true, &t[1..]),
        Some('+') => (false, &t[1..]),
        _ => (false, t),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    let n: i64 = digits[..end].parse().ok()?;
    Some(if neg { -n } else { n })
}

/// PARENT's Nth element child, from 1.
pub fn nth_element_child(parent: NodeRef<'_>, n: usize) -> Option<NodeRef<'_>> {
    parent.children().filter(|c| c.kind() == NodeKind::Element).nth(n - 1)
}

/// BODY resolved from ROOT (the document element): the element, or None.
pub fn resolve<'d>(body: &str, root: Option<NodeRef<'d>>) -> Result<Option<NodeRef<'d>>, XPointerError> {
    let (anchor, mut positions) = parse_body(body)?;
    let Some(root) = root else { return Ok(None) };
    let start = match anchor {
        Anchor::Root => {
            // `/1' is the document element; any other first step is nothing
            if positions.first() == Some(&1) {
                positions.remove(0);
                Some(root)
            } else {
                None
            }
        }
        Anchor::Id(id) => id_source::find_element_by_id(root, &id),
    };
    Ok(start.and_then(|s| positions.iter().try_fold(s, |cur, &n| nth_element_child(cur, n))))
}
