//! XPointer in Rust (cl plan-0709, decision 1208): the CL engine's
//! src/xpointer/ over the xdm kernel, its answers held equal to the CL
//! module's by a differential (the CL tree's xpointer-conformance cells and
//! plan-0708's spec-link sample; tests/conformance_0709.rs).
//!
//! - the XPointer Framework (W3C Recommendation 2003): a pointer is a
//!   SHORTHAND (a bare NCName, the element whose ID it is) or a sequence of
//!   SCHEME-BASED parts tried left to right, the first that identifies
//!   anything winning; the errors its §3.2 and §3.3 require ([`parse`],
//!   [`resolve`]);
//! - the element() scheme (W3C Recommendation 2003): an ID, a child
//!   sequence, or both ([`element`]);
//! - the xmlns() scheme (W3C Recommendation 2003): a prefix bound for the
//!   parts to its right (the Framework's §3.4);
//! - the xpointer() scheme, the 2002 Working Draft's, its body read as
//!   XPath 3.1 by route A's reader and evaluated by xpath-ir, as the CL
//!   module hosts it on its own XPath 3.1 ([`scheme_xpointer`]).
//!
//! Not here, as the CL module defers them: the draft's ranges (range-to,
//! string-range) and here() / origin(). An ID is xml:id always, and `id'
//! on an element in the XHTML namespace — the host language's ID, as the
//! Framework leaves it to the host ([`id_source`]).

pub mod element;
pub mod id_source;
pub mod parser;
pub mod scheme_xpointer;

use xdm::rt::Item;
use xdm::{Document, NodeKind, NodeRef};

pub use parser::{parse, Part, Pointer};

/// The two ways a pointer fails, as the CL module's two conditions:
/// XPOINTER-SYNTAX-ERROR, a malformed pointer (an XInclude processor's
/// fatal error), and XPOINTER-UNRESOLVED, a well-formed pointer that
/// identifies nothing (a resource error, which triggers xi:fallback).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XPointerError {
    Syntax(String),
    Unresolved(String),
}

impl XPointerError {
    /// The CL condition's name, which the differential compares.
    pub fn class(&self) -> &'static str {
        match self {
            XPointerError::Syntax(_) => "XPOINTER-SYNTAX-ERROR",
            XPointerError::Unresolved(_) => "XPOINTER-UNRESOLVED",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            XPointerError::Syntax(m) | XPointerError::Unresolved(m) => m,
        }
    }
}

impl std::fmt::Display for XPointerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.class(), self.message())
    }
}

impl std::error::Error for XPointerError {}

pub(crate) fn syntax<T>(message: String) -> Result<T, XPointerError> {
    Err(XPointerError::Syntax(message))
}

/// What a pointer identifies: one item or more, never none (no
/// identification is [`XPointerError::Unresolved`]). An element() or
/// shorthand answer is one element; an xpointer() answer is its
/// expression's value.
pub type Located<'d> = Vec<Item<'d>>;

/// TEXT parsed and resolved against DOC.
pub fn resolve_str<'d>(text: &str, doc: &'d Document) -> Result<Located<'d>, XPointerError> {
    resolve(&parse(text)?, doc)
}

/// POINTER resolved against DOC (the Framework's §3.2 and §3.3): a
/// shorthand by the host language's ID rule, or the scheme-based parts left
/// to right — an xmlns() part binds a prefix for the parts to its right
/// (§3.4), an unsupported scheme is skipped (§3.3: "If the XPointer
/// processor does not support the scheme used in a pointer part, it skips
/// that pointer part"), the first part identifying anything is the answer.
pub fn resolve<'d>(pointer: &Pointer, doc: &'d Document) -> Result<Located<'d>, XPointerError> {
    let root = document_element(doc);
    match pointer {
        Pointer::Shorthand(id) => match root.and_then(|r| id_source::find_element_by_id(r, id)) {
            Some(e) => Ok(vec![Item::Node(e)]),
            // the Framework's §3.2: "If no element information item is
            // identified by a shorthand pointer's NCName, the pointer is in
            // error."
            None => Err(XPointerError::Unresolved(format!("shorthand pointer {id:?} identifies nothing"))),
        },
        Pointer::SchemeBased(parts) => {
            let mut bindings: Vec<(String, String)> = Vec::new();
            for part in parts {
                match (part.prefix.as_deref(), part.local.as_str()) {
                    (None, "xmlns") => bindings.push(parser::parse_xmlns_body(&part.body)?),
                    (None, "element") => {
                        if let Some(e) = element::resolve(&part.body, root)? {
                            return Ok(vec![Item::Node(e)]);
                        }
                    }
                    (None, "xpointer") => {
                        let found = scheme_xpointer::resolve(&part.body, doc, &bindings)?;
                        if !found.is_empty() {
                            return Ok(found);
                        }
                    }
                    // unsupported: skipped (the CL module warns)
                    _ => {}
                }
            }
            // the Framework's §3.3: "If no pointer part identifies
            // subresources, it is an error."
            Err(XPointerError::Unresolved("no pointer part identified any subresource".into()))
        }
    }
}

/// DOC's document element.
pub fn document_element(doc: &Document) -> Option<NodeRef<'_>> {
    doc.root_ref().children().find(|c| c.kind() == NodeKind::Element)
}

/// NODE's element child sequence from the document element, as element()
/// writes it (`/1/3/2': the second element child of the third element
/// child of the document element); None for a node that is no element.
pub fn child_sequence(node: NodeRef<'_>) -> Option<String> {
    if node.kind() != NodeKind::Element {
        return None;
    }
    let mut steps = Vec::new();
    let mut n = node;
    while let Some(p) = n.parent().filter(|p| p.kind() == NodeKind::Element) {
        steps.push(n.preceding_siblings().filter(|s| s.kind() == NodeKind::Element).count() + 1);
        n = p;
    }
    let mut out = String::from("/1");
    for s in steps.iter().rev() {
        out.push('/');
        out.push_str(&s.to_string());
    }
    Some(out)
}

/// An answer in the notation of the CL oracle's answer file (cl plan-0709,
/// its instruments/oracle.lisp), which the differential compares line for
/// line: `seq:/1/2 name:b' for one element, `nodes:N …' for several,
/// `node:KIND' for another node, `value:TEXT' for an atomic value,
/// `error:CLASS' for a failure.
pub fn oracle_notation(answer: &Result<Located<'_>, XPointerError>) -> String {
    fn one(item: &Item<'_>) -> String {
        match item {
            Item::Node(n) => match child_sequence(*n) {
                Some(seq) => format!("seq:{seq} name:{}", n.name().map(|q| q.local.to_string()).unwrap_or_default()),
                None => format!("node:{}", match n.kind() {
                    NodeKind::Document => "document",
                    NodeKind::Element => "element",
                    NodeKind::Attribute => "attribute",
                    NodeKind::Text => "text",
                    NodeKind::Comment => "comment",
                    NodeKind::ProcessingInstruction => "processing-instruction",
                    NodeKind::Namespace => "namespace",
                }),
            },
            Item::Atomic(a) => format!("value:{}", a.string_value()),
            _ => "value:<function>".into(),
        }
    }
    match answer {
        Err(e) => format!("error:{}", e.class()),
        Ok(items) if items.len() == 1 => one(&items[0]),
        Ok(items) => format!("nodes:{} {}", items.len(), items.iter().map(one).collect::<Vec<_>>().join(" ")),
    }
}
