//! Documents, resources and URIs (F&O 3.1 §6, §14.6, §5.4): what a QT3
//! environment supplies — its source documents, text resources and
//! collections, found by URI through the dynamic context's
//! [`crate::ctx::DocSource`] — and the URI functions. The rules and codes
//! are the CL engine's (src/fn/uri-schemes.lisp, src/fn/string.lisp):
//! FODC0002 / FODC0005 for a document, FOUT1170 / FOUT1190 for a text
//! resource, FORG0002 / FONS0005 for resolve-uri.

use crate::ctx::Cx;
use crate::ir::ReadTarget;
use xdm::rt::{self, Item, Seq};
use xdm::{AtomicValue, NodeKind, XdmError, XdmResult};

/// The mark a retrieval error carries when its URI names a path under the
/// export's virtual root that the export has no file for — a file of the
/// corpus the case may read and the export did not carry. The judge reads
/// a FAIL with it as not yet (environment).
pub const NOT_EXPORTED: &str = "[not in the export]";

pub fn has_scheme(s: &str) -> bool {
    match s.find(':') {
        Some(i) if i > 0 => {
            let mut cs = s[..i].chars();
            cs.next().is_some_and(|c| c.is_ascii_alphabetic()) && cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        }
        _ => false,
    }
}

/// A URI reference's characters (the CL engine's %URI-REFERENCE-VALID, at
/// the character level): RFC 3986's unreserved and reserved characters, a
/// `%` with two hex digits, any non-ASCII one, and — a LEIRI — space and
/// `<>"{}|\^``; at most one `#`.
pub fn uri_reference_ok(u: &str) -> bool {
    if u.matches('#').count() > 1 {
        return false;
    }
    // a relative reference's first segment holds no `:` (RFC 3986 §4.2):
    // `:` and `:/` are no URI references
    if !has_scheme(u) && u.split(['/', '?', '#']).next().is_some_and(|seg| seg.contains(':')) {
        return false;
    }
    let b: Vec<char> = u.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let ok = if c == '%' {
            let hex = |k: usize| b.get(k).is_some_and(|c| c.is_ascii_hexdigit());
            if hex(i + 1) && hex(i + 2) {
                i += 2;
                true
            } else {
                false
            }
        } else {
            !c.is_ascii() || c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;= <>\"{}|\\^`".contains(c)
        };
        if !ok {
            return false;
        }
        i += 1;
    }
    true
}

/// fn:resolve-uri (F&O 3.1 §6.1).
pub fn resolve_uri(rel: &str, base: Option<&str>, static_base: Option<&str>) -> XdmResult<String> {
    if !uri_reference_ok(rel) {
        return Err(XdmError::new("FORG0002", format!("fn:resolve-uri: invalid URI \"{rel}\"")));
    }
    if has_scheme(rel) {
        return Ok(rel.to_string());
    }
    let b = match base {
        Some(b) => {
            if !uri_reference_ok(b) || !has_scheme(b) {
                return Err(XdmError::new("FORG0002", format!("fn:resolve-uri: the base \"{b}\" is not an absolute URI")));
            }
            b
        }
        None => static_base.ok_or_else(|| XdmError::new("FONS0005", "fn:resolve-uri: no base URI available"))?,
    };
    if b.contains('#') {
        return Err(XdmError::new("FORG0002", format!("fn:resolve-uri: the base \"{b}\" has a fragment identifier")));
    }
    Ok(rt::resolve_reference(rel, b))
}

fn static_base(cx: &Cx<'_, '_>) -> Option<String> {
    cx.dynx().base.borrow().clone()
}

/// A URI argument resolved against the static base URI: as given when
/// absolute or when there is no base — or when the environment maps it as
/// written (a resource's uri="mildred.json"), which the CL driver's URI
/// map matches before resolving (src/fn/uri-schemes.lisp %OVERRIDE-KEY).
fn absolute(uri: &str, cx: &Cx<'_, '_>) -> String {
    if has_scheme(uri) || cx.dynx().declared.borrow().iter().any(|d| d == uri) {
        return uri.to_string();
    }
    match static_base(cx) {
        Some(b) => rt::resolve_reference(uri, &b),
        None => uri.to_string(),
    }
}

/// What the case's `reads` say about the literal RAW, resolved to ABS: the
/// entry whose literal is RAW or whose URI is ABS.
fn read_of(raw: &str, abs: &str, cx: &Cx<'_, '_>) -> Option<ReadTarget> {
    cx.dynx().reads.borrow().iter().find(|r| r.literal == raw || r.uri == abs).map(|r| r.target.clone())
}

/// Does the corpus have no file at RAW (resolved to ABS), by the case's
/// `reads`? Then a retrieval error is the case's own, not the export's: it
/// carries no [`NOT_EXPORTED`] mark (fn-doc-3's FODC0002).
fn corpus_lacks(raw: &str, abs: &str, cx: &Cx<'_, '_>) -> bool {
    matches!(read_of(raw, abs, cx), Some(ReadTarget::File(None)))
}

/// The mark a retrieval error at RAW (resolved to ABS) carries: none when
/// the corpus has no file there, else [`NOT_EXPORTED`].
fn missing_mark(raw: &str, abs: &str, cx: &Cx<'_, '_>) -> String {
    if corpus_lacks(raw, abs, cx) {
        String::new()
    } else {
        format!(" {NOT_EXPORTED}")
    }
}

/// fn:doc (F&O 3.1 §14.6.1).
pub fn doc<'d>(uri: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let Some(u) = opt_str(uri)? else { return Ok(Vec::new()) };
    if !uri_reference_ok(&u) || u.contains('#') {
        return Err(XdmError::new("FODC0005", format!("fn:doc: \"{u}\" is not a valid URI for a document")));
    }
    let abs = absolute(&u, cx);
    match cx.dynx().document(&abs) {
        Ok(Some(d)) => Ok(vec![Item::Node(d.root_ref())]),
        Ok(None) => {
            // a corpus path the export carries no file for: the CL engine
            // read the corpus, so the case may need what is not here
            let missing = cx.dynx().docs.and_then(|d| d.path_of(&abs)).is_some();
            Err(XdmError::new("FODC0002", format!("fn:doc: no document at {abs}{}", if missing { missing_mark(&u, &abs, cx) } else { String::new() })))
        }
        Err(e) => Err(XdmError::new("FODC0002", e.message)),
    }
}

/// fn:doc-available (F&O 3.1 §14.6.2): whether fn:doc would return a
/// document.
pub fn doc_available<'d>(uri: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let Some(_) = opt_str(uri)? else { return Ok(rt::boolean(false)) };
    Ok(rt::boolean(doc(uri, cx).is_ok()))
}

fn opt_str(seq: &[Item<'_>]) -> XdmResult<Option<String>> {
    match seq {
        [] => Ok(None),
        [Item::Atomic(a @ (AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_)))] => Ok(Some(a.string_value())),
        [Item::Node(n)] => Ok(Some(n.string_value())),
        _ => Err(XdmError::new("XPTY0004", "a URI argument is not one xs:string")),
    }
}

/// A character XML 1.0 admits.
fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

/// BYTES decoded in ENCODING (given, else the resource's declared one,
/// else by byte order mark, else UTF-8); FOUT1190 for an encoding not
/// supported, bytes that do not decode, or a character XML does not admit.
fn decode(bytes: &[u8], encoding: Option<&str>, uri: &str) -> XdmResult<String> {
    decode_checked(bytes, encoding, uri, true)
}

fn decode_checked(bytes: &[u8], encoding: Option<&str>, uri: &str, xml_chars: bool) -> XdmResult<String> {
    let bad = |why: &str| XdmError::new("FOUT1190", format!("fn:unparsed-text: {uri}: {why}"));
    let enc = encoding.map(|e| e.trim().to_ascii_lowercase());
    let text = match enc.as_deref() {
        None => crate::ctx::decode_text(bytes).ok_or_else(|| bad("not UTF-8 or UTF-16"))?,
        Some("utf-8" | "utf8") => {
            let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            String::from_utf8(b.to_vec()).map_err(|_| bad("not UTF-8"))?
        }
        Some("utf-16" | "utf-16be" | "utf-16le") => {
            let le = match enc.as_deref() {
                Some("utf-16le") => true,
                Some("utf-16be") => false,
                _ => !bytes.starts_with(&[0xFE, 0xFF]) && bytes.starts_with(&[0xFF, 0xFE]),
            };
            let body = if bytes.starts_with(&[0xFE, 0xFF]) || bytes.starts_with(&[0xFF, 0xFE]) { &bytes[2..] } else { bytes };
            if body.len() % 2 != 0 {
                return Err(bad("an odd number of bytes for UTF-16"));
            }
            let units: Vec<u16> = body.chunks(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
            String::from_utf16(&units).map_err(|_| bad("not UTF-16"))?
        }
        Some("iso-8859-1" | "latin1" | "latin-1" | "l1") => bytes.iter().map(|b| *b as char).collect(),
        Some("us-ascii" | "ascii") => {
            if bytes.iter().any(|b| *b > 127) {
                return Err(bad("not US-ASCII"));
            }
            bytes.iter().map(|b| *b as char).collect()
        }
        Some(other) => return Err(bad(&format!("the encoding {other} is not supported"))),
    };
    if let Some(c) = text.chars().find(|c| xml_chars && !xml_char(*c)) {
        return Err(bad(&format!("U+{:04X} is not an XML character", c as u32)));
    }
    Ok(text)
}

/// fn:json-doc's retrieval (F&O 3.1 §17.5.2): as fn:unparsed-text's, except
/// that a character XML does not admit is kept for the JSON reader.
pub fn json_text_of(href: &str, cx: &Cx<'_, '_>) -> XdmResult<String> {
    if href.contains('#') || !uri_reference_ok(href) {
        return Err(XdmError::new("FOUT1170", format!("fn:json-doc: \"{href}\" is not a URI a resource can have")));
    }
    let abs = absolute(href, cx);
    let docs = cx.dynx().docs.ok_or_else(|| XdmError::new("FOUT1170", format!("fn:json-doc: cannot retrieve {abs}")))?;
    let path = docs.path_of(&abs).ok_or_else(|| XdmError::new("FOUT1170", format!("fn:json-doc: cannot retrieve {abs}")))?;
    let bytes = docs.bytes(&path).ok_or_else(|| XdmError::new("FOUT1170", format!("fn:json-doc: cannot retrieve {abs}{}", missing_mark(href, &abs, cx))))?;
    let declared = docs.encoding_of(&abs);
    // the encoding json-doc decodes by is inferred (F&O 3.1 §14.6.7: UTF-8
    // unless a byte order mark says otherwise): bytes it cannot decode are
    // FOUT1200, the inferred encoding's error
    decode_checked(bytes, declared.as_deref(), &abs, false).map_err(|e| if e.code == "FOUT1190" && declared.is_none() { XdmError::new("FOUT1200", e.message) } else { e })
}

/// The text of the resource at HREF (fn:unparsed-text, F&O 3.1 §14.6.5).
fn text_of(href: &str, encoding: Option<&str>, cx: &Cx<'_, '_>) -> XdmResult<String> {
    if href.contains('#') || !uri_reference_ok(href) {
        return Err(XdmError::new("FOUT1170", format!("fn:unparsed-text: \"{href}\" is not a URI a resource can have")));
    }
    let abs = absolute(href, cx);
    let docs = cx.dynx().docs.ok_or_else(|| XdmError::new("FOUT1170", format!("fn:unparsed-text: cannot retrieve {abs}")))?;
    let path = docs.path_of(&abs).ok_or_else(|| XdmError::new("FOUT1170", format!("fn:unparsed-text: cannot retrieve {abs}")))?;
    let bytes = docs.bytes(&path).ok_or_else(|| XdmError::new("FOUT1170", format!("fn:unparsed-text: cannot retrieve {abs}{}", missing_mark(href, &abs, cx))))?;
    let declared = docs.encoding_of(&abs);
    decode(bytes, encoding.or(declared.as_deref()), &abs)
}

/// The $encoding argument: absent, or one string. That it is exactly one
/// (xs:string, not xs:string? — fn-unparsed-text-012's empty one is
/// XPTY0004) is the signature rows' to say since cl 750c870b, the three
/// functions' #2 rows converting it before the body runs (plan-0093 S2).
fn encoding_arg(seq: Option<&[Item<'_>]>) -> XdmResult<Option<String>> {
    match seq {
        None => Ok(None),
        Some(s) => opt_str(s),
    }
}

pub fn unparsed_text<'d>(href: &[Item<'d>], encoding: Option<&[Item<'d>]>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let enc = encoding_arg(encoding)?;
    let Some(h) = opt_str(href)? else { return Ok(Vec::new()) };
    Ok(rt::string(&text_of(&h, enc.as_deref(), cx)?))
}

pub fn unparsed_text_lines<'d>(href: &[Item<'d>], encoding: Option<&[Item<'d>]>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let enc = encoding_arg(encoding)?;
    let Some(h) = opt_str(href)? else { return Ok(Vec::new()) };
    let text = text_of(&h, enc.as_deref(), cx)?;
    let mut lines: Vec<&str> = Vec::new();
    let mut rest = text.as_str();
    loop {
        match rest.find(['\r', '\n']) {
            Some(i) => {
                lines.push(&rest[..i]);
                let skip = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[i + skip..];
            }
            None => {
                lines.push(rest);
                break;
            }
        }
    }
    if lines.last() == Some(&"") {
        lines.pop();
    }
    Ok(lines.into_iter().map(|l| Item::Atomic(AtomicValue::string(l))).collect())
}

pub fn unparsed_text_available<'d>(href: &[Item<'d>], encoding: Option<&[Item<'d>]>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let enc = encoding_arg(encoding)?;
    let Some(h) = opt_str(href)? else { return Ok(rt::boolean(false)) };
    Ok(rt::boolean(text_of(&h, enc.as_deref(), cx).is_ok()))
}

/// The collection a URI names (absent: the default), as its member paths.
fn collection_paths(uri: Option<&str>, cx: &Cx<'_, '_>) -> XdmResult<Vec<String>> {
    let cols = cx.dynx().collections.borrow();
    let key = match uri {
        None => String::new(),
        Some(u) => absolute(u, cx),
    };
    let found = cols.iter().find(|(u, _)| *u == key || uri.is_some_and(|raw| u == raw));
    match found {
        Some((_, paths)) => paths.clone().ok_or_else(|| crate::plan::not_yet_error("environment", "a collection given by a query")),
        None if uri.is_none() => Err(XdmError::new("FODC0002", "fn:collection: no default collection is available")),
        // a directory of the corpus the case names by a literal (version 3's
        // `reads`): the CL engine's directory collection, every file in it
        // (collection-010)
        None => match uri.and_then(|raw| read_of(raw, &key, cx)) {
            Some(ReadTarget::Files(paths)) => Ok(paths),
            _ => Err(XdmError::new("FODC0002", format!("fn:collection: no collection is mapped to {key}"))),
        },
    }
}

pub fn collection<'d>(uri: Option<&[Item<'d>]>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let u = match uri {
        None => None,
        Some(s) => opt_str(s)?,
    };
    if u.as_deref().is_some_and(|u| !uri_reference_ok(u)) {
        return Err(XdmError::new("FODC0004", format!("fn:collection: \"{}\" is not a valid URI", u.unwrap_or_default())));
    }
    let mut out = Vec::new();
    let virtual_root = cx.dynx().docs.map(|d| d.uri_of("")).unwrap_or_default();
    for p in collection_paths(u.as_deref(), cx)? {
        let d = cx.dynx().document_at(&format!("{virtual_root}{p}"), &p)?.ok_or_else(|| XdmError::new("FODC0002", format!("fn:collection: member {p} is not in the export")))?;
        out.push(Item::Node(d.root_ref()));
    }
    Ok(out)
}

pub fn uri_collection<'d>(uri: Option<&[Item<'d>]>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let u = match uri {
        None => None,
        Some(s) => opt_str(s)?,
    };
    if u.as_deref().is_some_and(|u| !uri_reference_ok(u)) {
        return Err(XdmError::new("FODC0004", format!("fn:uri-collection: \"{}\" is not a valid URI", u.unwrap_or_default())));
    }
    let virtual_root = cx.dynx().docs.map(|d| d.uri_of("")).unwrap_or_default();
    Ok(collection_paths(u.as_deref(), cx)?.into_iter().map(|p| Item::Atomic(AtomicValue::AnyUri(format!("{virtual_root}{p}").into()))).collect())
}

/// fn:document-uri (F&O 3.1 §2.6): the URI a document node was retrieved
/// by — fn:doc's, or an environment source's — else empty.
pub fn document_uri<'d>(node: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let n = match node {
        [] => return Ok(Vec::new()),
        [Item::Node(n)] => *n,
        _ => return Err(XdmError::new("XPTY0004", "fn:document-uri: the argument is not a node")),
    };
    if n.kind() != NodeKind::Document {
        return Ok(Vec::new());
    }
    let loaded = cx.dynx().loaded.borrow();
    let uri = loaded.iter().find(|(_, d)| std::ptr::eq(**d, n.document()));
    let uri = uri.map(|(u, _)| u).or(n.document().document_uri.as_ref());
    Ok(uri.map(|u| vec![Item::Atomic(AtomicValue::AnyUri(u.as_str().into()))]).unwrap_or_default())
}

/// fn:encode-for-uri, fn:iri-to-uri, fn:escape-html-uri (F&O 3.1 §6.2-6.4):
/// the characters each keeps, every other percent-encoded as UTF-8.
pub fn escape(s: &str, keep: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if keep(c) {
            out.push(c);
        } else {
            for b in c.to_string().bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

pub fn encode_for_uri(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-._~".contains(c)
}

pub fn iri_to_uri(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_.!~*'()#$%&+,/:;=?@[]".contains(c)
}

pub fn escape_html_uri(c: char) -> bool {
    ('\u{20}'..='\u{7E}').contains(&c)
}
