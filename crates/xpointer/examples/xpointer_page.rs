//! cl plan-0709 (decision 1208): XPointer as the module a page loads
//! (wasm32-unknown-unknown, a cdylib) behind js/xpointer.mjs, hand-written
//! glue over these raw exports (no binding generator), as the XSLT
//! polyfill's (crates/xpath-ir/examples/xslt_polyfill.rs).
//!
//! The page hands a document's TEXT in (`xp_load': a page's own document
//! serialized, or a fetched one's text) and gets a handle, then resolves
//! pointers against it (`xp_resolve'). The answer comes back as JSON at
//! `xp_out' / `xp_out_len', read by the glue in place: each located item
//! described so the page can find it in ITS tree — an element by its child
//! sequence from the document element (element()'s form, `/1/3/2'), any
//! other node by its parent element's and its place among the parent's
//! children, an atomic value by its string — and, on request, the located
//! nodes serialized by the XHTML output method (XSLT and XQuery
//! Serialization 3.1 §7), the HTML-compatible text an htmx swap parses.

use std::cell::RefCell;
use std::rc::Rc;
use weft_xpointer::{child_sequence, resolve_str, XPointerError};
use xdm::rt::Item;
use xdm::{Document, NodeKind, NodeRef};

thread_local! {
    static DOCS: RefCell<Vec<Option<Rc<Document>>>> = const { RefCell::new(Vec::new()) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// FLAGS of `xp_resolve'.
const WANT_XHTML: u32 = 1;
const WANT_TEXT: u32 = 2;

/// S with its white space runs folded to one space, trimmed.
fn fold(s: &str) -> String {
    s.split(|c: char| c.is_whitespace()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// An element's place found again by what a tree another parser built
/// keeps (cl plan-0709 S2: an XHTML copy served as text/html, whose HTML
/// parser nests an `<a id="x"/>' and so moves child sequences, but not an
/// element's name or text): its folded string value, and how many elements
/// of its name and that text come before it in document order.
fn by_text(n: NodeRef<'_>, out: &mut String) {
    let Some(name) = n.name() else { return };
    let text = fold(&n.string_value());
    let mut ordinal = 0;
    let root = n.document().root_ref();
    let _ = root.walk(|v| -> Result<bool, ()> {
        if let xdm::Visit::Enter(e) = v {
            if e.is_same(&n) {
                return Err(());
            }
            if e.kind() == NodeKind::Element && e.name().is_some_and(|q| q.same_expanded(name)) && fold(&e.string_value()) == text {
                ordinal += 1;
            }
            return Ok(true);
        }
        Ok(false)
    });
    out.push_str(",\"text\":");
    json_str(&text, out);
    out.push_str(&format!(",\"ordinal\":{ordinal}"));
}

unsafe fn text_at<'a>(p: *const u8, n: usize) -> &'a str {
    if n == 0 {
        return "";
    }
    std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap_or("")
}

fn json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn set_out(s: String) {
    OUT.with(|o| *o.borrow_mut() = s.into_bytes());
}

fn fail(class: &str, message: &str) -> i32 {
    let mut s = String::from("{\"ok\":false,\"class\":");
    json_str(class, &mut s);
    s.push_str(",\"message\":");
    json_str(message, &mut s);
    s.push('}');
    set_out(s);
    0
}

fn kind_name(k: NodeKind) -> &'static str {
    match k {
        NodeKind::Document => "document",
        NodeKind::Element => "element",
        NodeKind::Attribute => "attribute",
        NodeKind::Text => "text",
        NodeKind::Comment => "comment",
        NodeKind::ProcessingInstruction => "processing-instruction",
        NodeKind::Namespace => "namespace",
    }
}

fn describe(n: NodeRef<'_>, flags: u32, out: &mut String) {
    out.push_str("{\"kind\":");
    json_str(kind_name(n.kind()), out);
    if let Some(seq) = child_sequence(n) {
        out.push_str(",\"seq\":");
        json_str(&seq, out);
    } else if let Some(parent) = n.parent() {
        if let Some(seq) = child_sequence(parent) {
            out.push_str(",\"parent\":");
            json_str(&seq, out);
        }
        if n.kind() != NodeKind::Attribute && n.kind() != NodeKind::Namespace {
            let index = parent.children().position(|c| c.is_same(&n)).map(|i| i + 1).unwrap_or(0);
            out.push_str(&format!(",\"index\":{index}"));
        }
    }
    if let Some(name) = n.name() {
        out.push_str(",\"name\":");
        json_str(&name.local, out);
        out.push_str(",\"ns\":");
        json_str(name.namespace.as_deref().unwrap_or(""), out);
    }
    if flags & WANT_TEXT != 0 && n.kind() == NodeKind::Element {
        by_text(n, out);
    }
    out.push('}');
}

/// N bytes of this module's memory for the page to write into.
#[no_mangle]
pub extern "C" fn xp_alloc(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// What `xp_alloc' gave, given back.
#[no_mangle]
pub unsafe extern "C" fn xp_free(p: *mut u8, n: usize) {
    drop(Vec::from_raw_parts(p, 0, n.max(1)));
}

/// The document whose text is at P (N bytes), at the URL at B (M bytes),
/// parsed into route A's tree: its handle (> 0), or 0 with the error at
/// `xp_out'.
#[no_mangle]
pub unsafe extern "C" fn xp_load(p: *const u8, n: usize, b: *const u8, m: usize) -> i32 {
    match Document::parse_at(text_at(p, n), text_at(b, m)) {
        Ok(doc) => DOCS.with(|d| {
            let mut d = d.borrow_mut();
            d.push(Some(doc));
            d.len() as i32
        }),
        Err(e) => fail(&e.code, &e.message),
    }
}

/// The document at handle H dropped.
#[no_mangle]
pub extern "C" fn xp_release(h: i32) {
    DOCS.with(|d| {
        if let Some(slot) = d.borrow_mut().get_mut((h - 1) as usize) {
            *slot = None;
        }
    });
}

/// The pointer at P (N bytes) resolved against document H: 1, the answer
/// at `xp_out', or 0 with the error (its class and message) there.
#[no_mangle]
pub unsafe extern "C" fn xp_resolve(h: i32, p: *const u8, n: usize, flags: u32) -> i32 {
    let Some(doc) = DOCS.with(|d| d.borrow().get((h - 1) as usize).cloned().flatten()) else {
        return fail("XPOINTER-NO-DOCUMENT", "no such document");
    };
    let pointer = text_at(p, n);
    match resolve_str(pointer, &doc) {
        Ok(items) => {
            let mut s = String::from("{\"ok\":true,\"items\":[");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                match item {
                    Item::Node(n) => describe(*n, flags, &mut s),
                    Item::Atomic(a) => {
                        s.push_str("{\"kind\":\"atomic\",\"value\":");
                        json_str(&a.string_value(), &mut s);
                        s.push('}');
                    }
                    _ => s.push_str("{\"kind\":\"function\"}"),
                }
            }
            s.push(']');
            if flags & WANT_XHTML != 0 {
                let pairs = [("method".to_string(), "xhtml".to_string()), ("omit-xml-declaration".to_string(), "yes".to_string())];
                match xpath_ir::serfn::serialize_declared(&items, &pairs) {
                    Ok(text) => {
                        s.push_str(",\"xhtml\":");
                        json_str(&text, &mut s);
                    }
                    Err(e) => return fail(&e.code, &e.message),
                }
            }
            s.push('}');
            set_out(s);
            1
        }
        Err(e @ (XPointerError::Syntax(_) | XPointerError::Unresolved(_))) => fail(e.class(), e.message()),
    }
}

/// Where the last answer is, and its length (UTF-8 bytes of JSON).
#[no_mangle]
pub extern "C" fn xp_out() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn xp_out_len() -> usize {
    OUT.with(|o| o.borrow().len())
}
