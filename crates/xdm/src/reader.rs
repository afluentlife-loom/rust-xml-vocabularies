//! XML read as events (cl plan-0699, decision 1199): the one reading of a
//! document's markup this kernel has. [`Document::parse`] drives it over a
//! whole text and builds its tree from it; a [`Feed`] is given the document's
//! bytes in chunks, cut anywhere, and delivers each event once the markup it
//! came from is whole, holding no more than that markup, the open elements
//! and the DTD. Until then a document was one `&str' and nothing was known of
//! it before its last byte.
//!
//! The markup is quick-xml's to read. What it leaves to its caller is done
//! here, for both: names checked, prefixes resolved, attribute values
//! normalized, the DTD's defaults, types and element-only content, the
//! external entities' bases, and text joined across CDATA sections.

use crate::dtd;
use crate::error::{XdmError, XdmResult};
use crate::tree::{attlist_defaults, attlist_types, split_prefix, AttrType, Document, QName};
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::NsReader;
use std::collections::HashSet;
use std::io::{BufRead, Read};
use std::rc::Rc;

/// The name a quota's refusal gives this work when no builtin is running.
pub(crate) const PARSE: &str = "an XML parse";

pub struct Attribute {
    pub name: QName,
    pub value: Rc<str>,
    /// Its type by the DTD, or xml:id's, when it is one fn:id reads.
    pub ty: Option<AttrType>,
}

/// An element's start: its name, the namespace declarations written on it
/// (the default one's prefix empty) and its attributes, the DTD's defaults
/// after its own. The vectors are the reader's, used again for the next
/// element: a receiver drains what it keeps.
pub struct Start<'r> {
    pub name: QName,
    pub namespaces: &'r mut Vec<(Rc<str>, Rc<str>)>,
    pub attributes: &'r mut Vec<Attribute>,
    /// The URI of the external entity this element began, its base (XDM 3.1
    /// §5.2).
    pub entity_base: Option<Rc<str>>,
}

/// What receives a document's events, in document order. A text is a whole
/// text node's: never empty, never two in a row.
pub trait Events {
    fn start(&mut self, start: Start<'_>) -> XdmResult<()>;
    fn end(&mut self) -> XdmResult<()>;
    fn text(&mut self, text: &str) -> XdmResult<()>;
    fn comment(&mut self, text: &str, entity_base: Option<Rc<str>>) -> XdmResult<()>;
    fn pi(&mut self, target: &str, data: &str, entity_base: Option<Rc<str>>) -> XdmResult<()>;

    /// The unparsed entities the DTD declares, where it declares any: before
    /// the document element.
    fn unparsed(&mut self, _: &Rc<[dtd::UnparsedEntity]>) {}

    /// BYTES of text are about to be held: a quota asked, a deadline read.
    fn reading(&mut self, bytes: usize) -> XdmResult<()> {
        crate::metered::ask_running(bytes, PARSE)?;
        crate::metered::due_running(1, PARSE)
    }
}

fn refuse(what: impl std::fmt::Display) -> XdmError {
    XdmError::new("FODC0002", format!("XML parse error: {what}"))
}

/// What is known of a document between two events.
#[derive(Default)]
pub(crate) struct Core {
    /// (element, attribute, value), in declaration order.
    defaults: Vec<(String, String, String)>,
    types: Vec<(String, String, AttrType)>,
    element_only: HashSet<String>,
    /// The DTD was read whole by crate::dtd, and its marks for external
    /// entities are in the text.
    prepared: bool,
    /// The open elements: is the content of each element-only?
    open: Vec<bool>,
    /// The external entities being read, with the depth each began at.
    entities: Vec<(Rc<str>, usize)>,
    text: String,
    namespaces: Vec<(Rc<str>, Rc<str>)>,
    attributes: Vec<Attribute>,
    buf: Vec<u8>,
}

impl Core {
    pub(crate) fn with_dtd(dtd: Option<&dtd::Prepared>) -> Core {
        let mut c = Core::default();
        if let Some(p) = dtd {
            c.declare(p.defaults.clone(), p.element_only.clone(), p.attr_types.clone());
        }
        c
    }

    fn declare(&mut self, defaults: Vec<(String, String, String)>, element_only: HashSet<String>, types: Vec<(String, String, AttrType)>) {
        (self.defaults, self.element_only, self.types, self.prepared) = (defaults, element_only, types, true);
    }

    fn type_of(&self, element: &str, attr: &str) -> Option<AttrType> {
        // xml:id is an ID whatever the DTD says (xml:id 1.0 §4)
        if attr == "xml:id" {
            return Some(AttrType::Id);
        }
        self.types.iter().find(|(e, a, _)| e == element && a == attr).map(|(_, _, t)| *t)
    }

    /// The base a node made now takes from an external entity: the innermost
    /// one's URI when the node is at that entity's top level.
    fn entity_base(&self) -> Option<Rc<str>> {
        self.entities.last().filter(|(_, at)| *at == self.open.len()).map(|(uri, _)| uri.clone())
    }

    /// The text read so far is a node: unless it is whitespace outside the
    /// document element (XML 1.0 §2.1) or in an element the DTD declares
    /// element-only (XSLT 3.0 §4.3, the Infoset's [element content
    /// whitespace]).
    fn flush<E: Events>(&mut self, out: &mut E) -> XdmResult<()> {
        if self.text.is_empty() {
            return Ok(());
        }
        if !(self.open.last().copied().unwrap_or(true) && self.text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))) {
            out.text(&self.text)?;
        }
        self.text.clear();
        Ok(())
    }

    /// One event read from READER and delivered; false at the end.
    pub(crate) fn step<R: BufRead, E: Events>(&mut self, reader: &mut NsReader<R>, out: &mut E) -> XdmResult<bool> {
        let mut buf = std::mem::take(&mut self.buf);
        buf.clear();
        let r = self.step_in(reader, &mut buf, out);
        self.buf = buf;
        r
    }

    fn step_in<R: BufRead, E: Events>(&mut self, reader: &mut NsReader<R>, buf: &mut Vec<u8>, out: &mut E) -> XdmResult<bool> {
        let (resolved, event) = reader.read_resolved_event_into(buf).map_err(refuse)?;
        match event {
            Event::Start(start) => {
                let namespace = match resolved {
                    ResolveResult::Bound(ns) => Some(String::from_utf8_lossy(ns.as_ref()).to_string()),
                    // a prefix no declaration binds (Namespaces in XML §5;
                    // parse-xml("<p:a/>") is FODC0006)
                    ResolveResult::Unknown(p) => return Err(refuse(format_args!("the prefix `{}` is not bound", String::from_utf8_lossy(&p)))),
                    _ => None,
                };
                self.flush(out)?;
                self.start(reader, &start, namespace, out)?;
            }
            Event::End(_) => {
                self.flush(out)?;
                self.open.pop();
                out.end()?;
            }
            Event::Text(t) => {
                let text = t.unescape().map_err(refuse)?;
                out.reading(text.len())?;
                self.text.push_str(&text);
            }
            Event::CData(c) => {
                out.reading(c.len())?;
                self.text.push_str(&String::from_utf8_lossy(c.as_ref()));
            }
            Event::Comment(c) => {
                self.flush(out)?;
                out.comment(&String::from_utf8_lossy(c.as_ref()), self.entity_base())?;
            }
            Event::PI(pi) => {
                let content = String::from_utf8_lossy(pi.as_ref());
                let (target, data) = match content.split_once(char::is_whitespace) {
                    Some((t, d)) => (t, d.trim_start()),
                    None => (&*content, ""),
                };
                // an external entity's bounds (crate::dtd): no node, and no
                // break in the text either side — `x&e;y' is still one text
                // node when the entity's text is
                if self.prepared && target == dtd::ENTITY_START {
                    self.entities.push((Rc::from(data), self.open.len()));
                } else if self.prepared && target == dtd::ENTITY_END {
                    self.entities.pop();
                } else {
                    self.flush(out)?;
                    out.pi(target, data, self.entity_base())?;
                }
            }
            // The internal subset's ATTLIST defaults and types, where
            // crate::dtd did not read the DTD. XML 1.0 §3.3.2: an attribute
            // declared with a default (#FIXED or a plain literal) is supplied
            // on every element of that type that does not carry it, and the
            // XDM tree has it like any other (XSLT30TS attribute-0501 copies a
            // #FIXED attribute). The rest of the subset is skipped.
            Event::DocType(dt) => {
                if !self.prepared {
                    let subset = String::from_utf8_lossy(dt.as_ref());
                    attlist_defaults(&subset, &mut self.defaults);
                    self.types.extend(attlist_types(&subset));
                }
            }
            Event::Decl(_) => {}
            Event::Empty(_) => unreachable!("expand_empty_elements is on"),
            Event::Eof => {
                // an element still open at the end is no document
                // (fn:parse-xml("<a>Test123"), QT3 parse-xml-004)
                if !self.open.is_empty() {
                    return Err(refuse("an element is not closed at the end of the input"));
                }
                self.flush(out)?;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn start<R, E: Events>(&mut self, reader: &NsReader<R>, start: &BytesStart<'_>, namespace: Option<String>, out: &mut E) -> XdmResult<()> {
        let raw = start.name();
        let lexical = std::str::from_utf8(raw.as_ref()).unwrap_or("");
        let (prefix, local) = split_prefix(lexical);
        // XML 1.0 §2.3 / Namespaces §3: a name quick-xml does not check
        // (fn:doc of `<german\u{bc}umlaut/>` is FODC0002, QT3 fn-doc-27/28)
        if !crate::rt::is_ncname(local) || prefix.is_some_and(|p| !crate::rt::is_ncname(p)) {
            return Err(refuse(format_args!("`{}` is not a name", String::from_utf8_lossy(raw.as_ref()))));
        }
        let name = QName::new(namespace.as_deref(), prefix, local);
        self.namespaces.clear();
        self.attributes.clear();
        // attributes and namespace declarations, in source order
        for attr in start.attributes() {
            let attr = attr.map_err(refuse)?;
            let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
            // Attribute-value normalization, XML 1.0 §3.3.3: a literal tab, LF or
            // CR in the value becomes a space BEFORE references are expanded,
            // so an `&#10;` survives. quick-xml leaves this to us.
            let raw = String::from_utf8_lossy(attr.value.as_ref());
            let normalized: String = raw.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect();
            let value = quick_xml::escape::unescape(&normalized).map_err(refuse)?;
            // xml:id's value normalized as an ID's is (xml:id 1.0 §4; QT3
            // fn-doc-37)
            let value: Rc<str> = if key == "xml:id" { Rc::from(value.split(' ').filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")) } else { Rc::from(&*value) };
            if key == "xmlns" {
                self.namespaces.push((Rc::from(""), value));
                continue;
            }
            if let Some(prefix) = key.strip_prefix("xmlns:") {
                self.namespaces.push((Rc::from(prefix), value));
                continue;
            }
            let (prefix, local) = split_prefix(key);
            let namespace = match reader.resolve_attribute(attr.key).0 {
                ResolveResult::Bound(ns) => Some(String::from_utf8_lossy(ns.as_ref()).to_string()),
                ResolveResult::Unknown(p) => return Err(refuse(format_args!("the prefix `{}` is not bound", String::from_utf8_lossy(&p)))),
                _ => None,
            };
            let ty = self.type_of(lexical, key);
            self.attributes.push(Attribute { name: QName::new(namespace.as_deref(), prefix, local), value, ty });
        }
        // any DTD default this element does not carry (XML 1.0 §3.3.2), in
        // declaration order after its own
        for (element, attr, value) in &self.defaults {
            if element != lexical || self.attributes.iter().any(|a| a.name.lexical() == *attr) {
                continue;
            }
            // a defaulted namespace declaration declares (XML Namespaces §3;
            // QT3 fn-doc-29's #FIXED xmlns:xlink)
            if let Some(p) = attr.strip_prefix("xmlns:") {
                if !self.namespaces.iter().any(|(dp, _)| &**dp == p) {
                    self.namespaces.push((Rc::from(p), Rc::from(value.as_str())));
                }
                continue;
            }
            if attr == "xmlns" {
                continue;
            }
            let (prefix, local) = split_prefix(attr);
            let ty = self.type_of(lexical, attr);
            self.attributes.push(Attribute { name: QName::new(None, prefix, local), value: Rc::from(value.as_str()), ty });
        }
        let entity_base = self.entity_base();
        self.open.push(!self.element_only.is_empty() && self.element_only.contains(lexical));
        out.start(Start { name, namespaces: &mut self.namespaces, attributes: &mut self.attributes, entity_base })
    }
}

pub(crate) fn configured<R: BufRead>(mut reader: NsReader<R>) -> NsReader<R> {
    reader.config_mut().trim_text(false);
    reader.config_mut().expand_empty_elements = true;
    reader
}

/// Line ends as XML 1.0 §2.11 has them: CRLF and a lone CR read as LF before
/// anything else sees the text.
pub(crate) fn line_ends(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// ---------------------------------------------------------------------
// the chunks

/// The bytes of a document as text: UTF-8 unless a byte order mark says
/// UTF-16 or the XML declaration ISO-8859-1.
enum Decoder {
    /// Not enough bytes to say.
    Unknown(Vec<u8>),
    /// UTF-8, and the bytes of a character not yet whole.
    Utf8(Vec<u8>),
    Utf16 { big: bool, rest: Vec<u8>, high: Option<u16> },
    Latin1,
}

/// As far into a document as its encoding is looked for.
const HEAD: usize = 200;

impl Decoder {
    fn decide(head: Vec<u8>) -> (Decoder, Vec<u8>) {
        if head.starts_with(&[0xEF, 0xBB, 0xBF]) {
            return (Decoder::Utf8(Vec::new()), head[3..].to_vec());
        }
        if head.starts_with(&[0xFE, 0xFF]) || head.starts_with(&[0xFF, 0xFE]) {
            return (Decoder::Utf16 { big: head[0] == 0xFE, rest: Vec::new(), high: None }, head[2..].to_vec());
        }
        let h = String::from_utf8_lossy(&head[..head.len().min(HEAD)]).to_ascii_lowercase();
        let latin = ["iso-8859-1", "latin1"].iter().any(|e| h.contains(&format!("encoding=\"{e}\"")) || h.contains(&format!("encoding='{e}'")));
        (if latin { Decoder::Latin1 } else { Decoder::Utf8(Vec::new()) }, head)
    }

    /// BYTES' text appended to OUT; LAST: no more follow.
    fn decode(&mut self, bytes: &[u8], last: bool, out: &mut String) -> XdmResult<()> {
        let bad = || refuse("the input is not text in its encoding");
        match self {
            Decoder::Unknown(head) => {
                head.extend_from_slice(bytes);
                if head.len() < HEAD && !last {
                    return Ok(());
                }
                let (d, rest) = Decoder::decide(std::mem::take(head));
                *self = d;
                return self.decode(&rest, last, out);
            }
            Decoder::Latin1 => out.extend(bytes.iter().map(|b| *b as char)),
            Decoder::Utf8(rest) => {
                let joined;
                let all = if rest.is_empty() {
                    bytes
                } else {
                    rest.extend_from_slice(bytes);
                    joined = std::mem::take(rest);
                    &joined
                };
                match std::str::from_utf8(all) {
                    Ok(s) => out.push_str(s),
                    Err(e) if e.error_len().is_none() && !last => {
                        let (whole, cut) = all.split_at(e.valid_up_to());
                        out.push_str(std::str::from_utf8(whole).expect("valid so far"));
                        *rest = cut.to_vec();
                    }
                    Err(_) => return Err(bad()),
                }
            }
            Decoder::Utf16 { big, rest, high } => {
                rest.extend_from_slice(bytes);
                let whole = rest.len() / 2 * 2;
                for c in rest[..whole].chunks(2) {
                    let u = if *big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) };
                    match (high.take(), u) {
                        (None, 0xD800..=0xDBFF) => *high = Some(u),
                        (None, _) => out.push(char::from_u32(u as u32).ok_or_else(bad)?),
                        (Some(h), _) => out.push(char::decode_utf16([h, u]).next().and_then(Result::ok).ok_or_else(bad)?),
                    }
                }
                rest.drain(..whole);
                if last && (!rest.is_empty() || high.is_some()) {
                    return Err(bad());
                }
            }
        }
        Ok(())
    }
}

/// BYTES as text, all of them there: [`Decoder`]'s reading.
pub(crate) fn decode(bytes: &[u8]) -> XdmResult<String> {
    let mut out = String::new();
    Decoder::Unknown(Vec::new()).decode(bytes, true, &mut out)?;
    Ok(out)
}

/// What markup the byte before the lexer's position is in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum In {
    Text,
    /// `<' and what follows, not yet known for a tag or anything else.
    Open,
    Tag { quote: u8 },
    Comment,
    CData,
    Pi,
    Doctype { depth: i32, quote: u8, comment: usize },
}

/// Where the markup of a text that arrives in pieces ends: each byte is
/// looked at once.
struct Lexer {
    at: In,
    /// The start of the markup AT is in, and the next byte to look at.
    start: usize,
    next: usize,
    /// The end of the last markup that is whole, and whether it was an
    /// empty-element tag.
    whole: usize,
    empty_tag: bool,
    /// A start tag has been seen: a DOCTYPE comes before any.
    body: bool,
}

impl Lexer {
    fn new() -> Lexer {
        Lexer { at: In::Text, start: 0, next: 0, whole: 0, empty_tag: false, body: false }
    }

    /// Look at what of B has not been looked at. Stops after a whole DOCTYPE
    /// and answers its start.
    fn scan(&mut self, b: &[u8]) -> Option<usize> {
        while self.next < b.len() {
            let i = self.next;
            let c = b[i];
            self.next += 1;
            let ends = |t: &[u8], open: usize| b[..=i].ends_with(t) && i + 1 - t.len() >= self.start + open;
            if self.at == In::Open {
                let so_far = &b[self.start..=i];
                self.at = if so_far == b"<?" {
                    In::Pi
                } else if so_far == b"<!--" {
                    In::Comment
                } else if so_far == b"<![CDATA[" {
                    In::CData
                } else if so_far == b"<!DOCTYPE" && !self.body {
                    In::Doctype { depth: 0, quote: 0, comment: 0 }
                } else if [&b"<!--"[..], b"<![CDATA[", b"<!DOCTYPE"].iter().any(|t| t.starts_with(so_far)) {
                    In::Open
                } else {
                    In::Tag { quote: 0 }
                };
                if !matches!(self.at, In::Tag { .. }) {
                    continue;
                }
            }
            let done = match &mut self.at {
                In::Text => {
                    if c == b'<' {
                        self.at = In::Open;
                        self.start = i;
                    }
                    false
                }
                In::Tag { quote } => {
                    if *quote != 0 {
                        if c == *quote {
                            *quote = 0;
                        }
                        false
                    } else {
                        if matches!(c, b'"' | b'\'') {
                            *quote = c;
                        }
                        c == b'>'
                    }
                }
                In::Comment => c == b'>' && ends(b"-->", 4),
                In::CData => c == b'>' && ends(b"]]>", 9),
                In::Pi => c == b'>' && ends(b"?>", 2),
                In::Doctype { depth, quote, comment } => {
                    if *quote != 0 {
                        if c == *quote {
                            *quote = 0;
                        }
                        false
                    } else if *comment != 0 {
                        if c == b'>' && b[..=i].ends_with(b"-->") && i >= *comment + 3 {
                            *comment = 0;
                        }
                        false
                    } else {
                        match c {
                            b'"' | b'\'' => *quote = c,
                            b'-' if b[..=i].ends_with(b"<!--") => *comment = i,
                            b'[' => *depth += 1,
                            b']' => *depth -= 1,
                            _ => {}
                        }
                        c == b'>' && *depth <= 0
                    }
                }
                In::Open => false,
            };
            if done {
                let doctype = matches!(self.at, In::Doctype { .. });
                let tag = matches!(self.at, In::Tag { .. });
                self.empty_tag = tag && b[i - 1] == b'/' && !matches!(b[self.start + 1], b'/' | b'!');
                self.body |= tag && b[self.start + 1] != b'!';
                self.at = In::Text;
                self.whole = i + 1;
                if doctype {
                    return Some(self.start);
                }
            }
        }
        None
    }

    /// The first N bytes are gone.
    fn drop_first(&mut self, n: usize) {
        self.start = self.start.saturating_sub(n);
        self.next -= n;
        self.whole -= n;
    }
}

/// The text quick-xml reads: whole markup only, so it is never at the end of
/// its input in the middle of any.
#[derive(Default)]
struct Fed {
    text: Vec<u8>,
    at: usize,
}

impl Read for Fed {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = self.text[self.at..].as_ref().read(out)?;
        self.at += n;
        Ok(n)
    }
}

impl BufRead for Fed {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        Ok(&self.text[self.at..])
    }
    fn consume(&mut self, n: usize) {
        self.at += n;
    }
}

/// A document given in chunks: each one's bytes [`push`](Feed::push)ed, cut
/// anywhere, its events delivered as their markup is whole; then
/// [`finish`](Feed::finish). An error ends it.
///
/// What it answers is what [`Document::parse`] answers of the same text, but
/// for one thing: entity expansion is held to a budget by the bytes read so
/// far, not by the whole document's.
pub struct Feed<E: Events> {
    events: E,
    core: Core,
    reader: NsReader<Fed>,
    decoder: Decoder,
    /// The last character was a CR, whose line end may go on.
    cr: bool,
    /// Text not yet read: from the first markup that is not whole.
    pending: String,
    lexer: Lexer,
    /// The text before the document element, and where the document is: what
    /// its DTD is read with.
    prolog: Option<String>,
    location: Option<String>,
    dtd: Option<dtd::Entities>,
    read: usize,
}

impl<E: Events> Feed<E> {
    /// LOCATION: the file or URI the document is read from, what its DTD's
    /// relative system identifiers resolve against.
    pub fn new(events: E, location: Option<&str>) -> Feed<E> {
        Feed {
            events,
            core: Core::default(),
            reader: configured(NsReader::from_reader(Fed::default())),
            decoder: Decoder::Unknown(Vec::new()),
            cr: false,
            pending: String::new(),
            lexer: Lexer::new(),
            prolog: Some(String::new()),
            location: location.map(str::to_string),
            dtd: None,
            read: 0,
        }
    }

    pub fn events(&self) -> &E {
        &self.events
    }

    pub fn events_mut(&mut self) -> &mut E {
        &mut self.events
    }

    /// The document's next bytes.
    pub fn push(&mut self, bytes: &[u8]) -> XdmResult<()> {
        self.take(bytes, false)?;
        self.whole_markup()
    }

    /// The document ended: what is left read, and the receiver handed back.
    pub fn finish(mut self) -> XdmResult<E> {
        self.take(&[], true)?;
        self.whole_markup()?;
        let rest = std::mem::take(&mut self.pending);
        self.load(&rest)?;
        while self.core.step(&mut self.reader, &mut self.events)? {}
        Ok(self.events)
    }

    /// A reader's bytes, to its end.
    pub fn read_all(mut self, input: &mut dyn Read) -> XdmResult<E> {
        let mut buf = vec![0; 1 << 16];
        loop {
            match input.read(&mut buf) {
                Ok(0) => return self.finish(),
                Ok(n) => self.push(&buf[..n])?,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(refuse(e)),
            }
        }
    }

    fn take(&mut self, bytes: &[u8], last: bool) -> XdmResult<()> {
        crate::metered::ask_running(2 * bytes.len(), PARSE)?;
        let from = self.pending.len();
        self.decoder.decode(bytes, last, &mut self.pending)?;
        self.read += self.pending.len() - from;
        // the line ends of what is new, a CR at its end waiting for the next
        let new = &self.pending[from..];
        if !new.is_empty() && (self.cr || new.contains('\r')) {
            let mut s = new.to_string();
            if std::mem::take(&mut self.cr) {
                s.insert(0, '\r');
            }
            if s.ends_with('\r') && !last {
                s.pop();
                self.cr = true;
            }
            self.pending.truncate(from);
            self.pending.push_str(&line_ends(&s));
        }
        if last && std::mem::take(&mut self.cr) {
            self.pending.push('\n');
        }
        Ok(())
    }

    /// Every markup that is whole read and delivered.
    fn whole_markup(&mut self) -> XdmResult<()> {
        loop {
            let doctype = self.lexer.scan(self.pending.as_bytes());
            let n = self.lexer.whole;
            if n == 0 {
                return Ok(());
            }
            let text: String = self.pending.drain(..n).collect();
            self.lexer.drop_first(n);
            match doctype {
                Some(start) => self.doctype(&text, start)?,
                None => {
                    if let Some(p) = self.prolog.as_mut().filter(|_| !self.lexer.body) {
                        p.push_str(&text);
                    } else {
                        self.prolog = None;
                    }
                    self.load(&text)?;
                    self.drain(self.lexer.empty_tag)?;
                }
            }
        }
    }

    /// The DOCTYPE, at START of TEXT: the DTD read whole (crate::dtd), its
    /// place left to its line ends; or, where that cannot, its internal
    /// subset's defaults.
    fn doctype(&mut self, text: &str, start: usize) -> XdmResult<()> {
        let mut xml = self.prolog.take().unwrap_or_default();
        let at = xml.len() + start;
        xml.push_str(text);
        self.load(&text[..start])?;
        match dtd::read(&xml, at, xml.len(), self.location.as_deref())? {
            Some(e) => {
                self.core.declare(e.defaults.clone(), e.element_only.clone(), e.attr_types.clone());
                if !e.unparsed.is_empty() {
                    self.events.unparsed(&e.unparsed);
                }
                self.dtd = Some(e);
                let lines: String = text[start..].chars().filter(|c| *c == '\n').collect();
                // text alone, read with the markup after it
                self.append(&lines);
                Ok(())
            }
            None => {
                self.append(&text[start..]);
                self.drain(false)
            }
        }
    }

    fn append(&mut self, text: &str) {
        self.reader.get_mut().text.extend_from_slice(text.as_bytes());
    }

    fn load(&mut self, text: &str) -> XdmResult<()> {
        let fed = self.reader.get_mut();
        // a text whose markup has not come is still to be read
        fed.text.drain(..fed.at);
        fed.at = 0;
        match &mut self.dtd {
            Some(d) => {
                let expanded = d.expand(text, self.read)?;
                self.append(&expanded);
            }
            None => self.append(text),
        }
        Ok(())
    }

    /// The events of the text loaded; EMPTY: the last tag was an
    /// empty-element one, whose end quick-xml gives after it.
    fn drain(&mut self, empty: bool) -> XdmResult<()> {
        let mut more = true;
        while more && self.reader.get_ref().at < self.reader.get_ref().text.len() {
            more = self.core.step(&mut self.reader, &mut self.events)?;
        }
        if empty {
            more = more && self.core.step(&mut self.reader, &mut self.events)?;
        }
        // whole markup never ends quick-xml's input: what does is malformed
        if more { Ok(()) } else { Err(refuse("markup that is not well-formed")) }
    }
}

/// A document in CHUNKS, as a tree: [`Document::parse_at`] of their text.
pub fn parse_chunks<'c>(chunks: impl IntoIterator<Item = &'c [u8]>, base: Option<&str>) -> XdmResult<Rc<Document>> {
    let mut feed = Feed::new(crate::tree::TreeEvents::new(), base);
    for c in chunks {
        feed.push(c)?;
    }
    Ok(feed.finish()?.document(base))
}
