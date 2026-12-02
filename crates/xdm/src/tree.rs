//! The document tree: one arena per document, nodes as handles that
//! hold their document.
//!
//! Ownership at document granularity is the load-bearing memory choice
//! (docs/techniques/document-tree.md): a `Node` is `(Rc<Document>, index)`, so holding a node
//! holds the document, identity is `Rc::ptr_eq` plus index, and document
//! order is index order — the arena is filled in document order, an
//! element's attributes immediately after it and before its children.
//! Per-node reference counting would pay on every navigation step and
//! parent links would make it cyclic; per-document counting pays once.

use std::collections::HashSet;
use std::rc::Rc;

use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::NsReader;

use crate::error::{XdmError, XdmResult};
use crate::pending::Pending;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Document,
    Element,
    Attribute,
    Text,
    Comment,
    ProcessingInstruction,
    /// A namespace node (XDM 3.1 §6.4): one per in-scope binding of an
    /// element, made when the namespace axis first asks (NsTable).
    Namespace,
}

/// An expanded name with its lexical prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QName {
    pub namespace: Option<Rc<str>>,
    pub prefix: Option<Rc<str>>,
    pub local: Rc<str>,
}

impl QName {
    pub fn new(namespace: Option<&str>, prefix: Option<&str>, local: &str) -> Self {
        QName {
            namespace: namespace.map(Rc::from),
            prefix: prefix.map(Rc::from),
            local: Rc::from(local),
        }
    }

    /// The lexical QName as written: `prefix:local` or `local`.
    pub fn lexical(&self) -> String {
        match &self.prefix {
            Some(p) if !p.is_empty() => format!("{p}:{}", self.local),
            _ => self.local.to_string(),
        }
    }

    /// Same expanded name — namespace URI and local part.
    pub fn same_expanded(&self, other: &QName) -> bool {
        self.local == other.local && self.namespace == other.namespace
    }
}

#[derive(Clone, Debug)]
pub(crate) struct NodeData {
    pub(crate) kind: NodeKind,
    pub(crate) name: Option<QName>,
    /// Text, attribute value, comment text or PI data.
    pub(crate) value: Option<Rc<str>>,
    pub(crate) parent: Option<usize>,
    pub(crate) children: Vec<usize>,
    pub(crate) attributes: Vec<usize>,
    /// Namespace declarations written on this element: (prefix, uri);
    /// the default namespace has the empty prefix.
    pub(crate) namespace_decls: Vec<(Rc<str>, Rc<str>)>,
    /// The URI of the external parsed entity this node BEGAN (XDM 3.1
    /// §5.2): an element, comment or PI at the top level of an entity's
    /// replacement text takes the entity's URI as its base, as though it
    /// carried an absolute xml:base (XSLT30TS resolve-uri-021).
    pub(crate) entity_base: Option<Rc<str>>,
    /// An attribute's type from the DTD, when it is one fn:id and fn:idref
    /// read (ID, IDREF, IDREFS); None for every other node.
    pub(crate) attr_type: Option<AttrType>,
    /// An element whose type annotation is xs:anyType — one an XQuery
    /// constructor made under `construction preserve' (XQuery 3.1 §3.9.1.1:
    /// `the type annotation of the newly constructed element node is
    /// xs:anyType'), or a preserving copy of one (cl plan-0573); false, the
    /// xs:untyped of a parse or of a construction under strip. No schema
    /// type is held: the device is untyped (cl decision 796).
    pub(crate) any_type: bool,
}

/// The DTD attribute types the XPath functions read (XML §3.3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrType {
    Id,
    IdRef,
    IdRefs,
}

impl NodeData {
    pub(crate) fn new(kind: NodeKind, parent: Option<usize>) -> Self {
        NodeData {
            kind,
            name: None,
            value: None,
            parent,
            children: Vec::new(),
            attributes: Vec::new(),
            namespace_decls: Vec::new(),
            entity_base: None,
            attr_type: None,
            any_type: false,
        }
    }
}

/// The base a node made now under PARENT takes from an external entity:
/// the innermost entity's URI when the node is at that entity's top level
/// (its parent is the node the entity's content began in).
fn entity_base_at(entities: &[(Rc<str>, usize)], parent: usize) -> Option<Rc<str>> {
    match entities.last() {
        Some((uri, at)) if *at == parent => Some(uri.clone()),
        _ => None,
    }
}

/// A document: the arena. Index 0 is the document node.
/// A document's namespace nodes, built once, on the namespace axis's first
/// visit: every element's in-scope bindings (`xml` first, then the
/// nearest declaration of each prefix, an undeclaration dropping it),
/// each a node whose parent is the element.
#[derive(Debug, Default)]
pub(crate) struct NsTable {
    nodes: Vec<NodeData>,
    /// Element index → (first namespace node, count).
    of: std::collections::HashMap<usize, (usize, usize)>,
}

/// An element's declarations in scope and its name scope, each shared with
/// its parent element's until it changes them (cl plan-0666; see
/// Document::scope_lists).
type ScopeLists = (Rc<Vec<(Rc<str>, Rc<str>)>>, Rc<Vec<(Rc<str>, Rc<str>)>>);

/// Namespace nodes' indices start here, past any tree's own nodes. On a
/// 32-bit target (wasm32-wasip1) 1 << 40 does not fit a usize; 1 << 30 is
/// past any tree there, whose nodes cannot fill a 4 GB address space a
/// billion times over (cl plan-0219, decision 335a).
#[cfg(target_pointer_width = "64")]
const NS_BASE: usize = 1 << 40;
#[cfg(not(target_pointer_width = "64"))]
const NS_BASE: usize = 1 << 30;

/// A document order key's room for the namespace nodes between an
/// element and its attributes.
const NS_SHIFT: u32 = 20;

/// OLD, an element's bindings in the order they were found, made RULE's
/// (Document::name_scope's; cl plan-0603): each prefix's binding RULE's in
/// its place, one RULE does not bind dropped — or, KEEP_UNBOUND, kept as an
/// undeclaration (an empty namespace) — and RULE's others after. `xml'
/// kept as it is.
fn by_rule(old: Vec<(Rc<str>, Rc<str>)>, rule: &[(Rc<str>, Rc<str>)], keep_unbound: bool) -> Vec<(Rc<str>, Rc<str>)> {
    let mut out = Vec::with_capacity(old.len());
    for (p, u) in old {
        if &*p == "xml" {
            out.push((p, u));
            continue;
        }
        match rule.iter().find(|(q, _)| *q == p) {
            Some((_, v)) => out.push((p, v.clone())),
            None if keep_unbound => out.push((p, Rc::from(""))),
            None => {}
        }
    }
    for (p, v) in rule {
        if !out.iter().any(|(q, _)| q == p) {
            out.push((p.clone(), v.clone()));
        }
    }
    out
}

#[derive(Debug)]
pub struct Document {
    pub(crate) nodes: Vec<NodeData>,
    pub(crate) ns: std::cell::OnceCell<NsTable>,
    pub base_uri: Option<String>,
    /// Creation sequence: documents are ordered among themselves in the
    /// order they were made (the source before any temporary tree built
    /// from it — the engine answers `a x` for `/r/a[1] | $v/x`), which is
    /// the stable, implementation-dependent order XDM §2.4 asks for.
    pub(crate) order: u64,
    /// The characters whose output escaping is disabled (XSLT 3.0 §26.2,
    /// `an additional boolean property disable-escaping associated with
    /// every character in a text node'; cl plan-0628): (text node, byte
    /// start, byte end) in the node's text, in the order they were
    /// written. Empty for every tree but a final result a stylesheet's
    /// disable-output-escaping wrote; read by the serializer alone.
    pub(crate) escaping_disabled: Vec<(usize, usize, usize)>,
}

impl Document {
    pub(crate) fn with_root() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Document {
            nodes: vec![NodeData::new(NodeKind::Document, None)],
            ns: std::cell::OnceCell::new(),
            base_uri: None,
            order: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            escaping_disabled: Vec::new(),
        }
    }

    /// A document with only its document node — a host's stand-in where
    /// an invocation supplies no source (a call-template entry point with
    /// an absent focus never reads it).
    pub fn empty() -> Self {
        Self::with_root()
    }

    /// The document node.
    pub fn root(self: &Rc<Self>) -> Node {
        Node {
            doc: Rc::clone(self),
            index: 0,
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// [`Document::parse`], recording the file the text was read from as the
    /// document's base URI — what fn:document resolves a URI found IN one of
    /// its nodes against (XSLT 3.0 §20.1).
    pub fn parse_at(xml: &str, base_uri: &str) -> XdmResult<Rc<Document>> {
        let mut doc = Self::parse_with(xml, Some(base_uri))?;
        if let Some(d) = Rc::get_mut(&mut doc) {
            d.base_uri = Some(base_uri.to_string());
        }
        Ok(doc)
    }

    /// Parse XML text into a new document.
    ///
    /// Namespaces are resolved by `quick-xml`'s reader; adjacent text
    /// and CDATA are merged into one text node; whitespace-only text
    /// is kept (stripping is the stylesheet's business, not the
    /// parser's). The DOCTYPE, if any, is skipped.
    pub fn parse(xml: &str) -> XdmResult<Rc<Document>> {
        Self::parse_with(xml, None)
    }

    /// [`Document::parse`], with LOCATION the file the text was read from:
    /// what the DTD's relative system identifiers resolve against
    /// ([`crate::dtd::prepare`]).
    fn parse_with(xml: &str, location: Option<&str>) -> XdmResult<Rc<Document>> {
        // End-of-line handling, XML §2.11: CRLF and a lone CR read as
        // LF before anything else sees the text. quick-xml leaves them.
        let normalized;
        let xml = if xml.contains('\r') {
            // two copies of the text, asked for first (cl plan-0469)
            crate::metered::ask_running(2 * xml.len(), "an XML parse")?;
            normalized = xml.replace("\r\n", "\n").replace('\r', "\n");
            normalized.as_str()
        } else {
            xml
        };
        // The DOCTYPE read whole — external subset, parameter entities,
        // general entities expanded — or None, and the old reading below.
        // A refusal by name (an external identifier the host did not
        // supply, expansion past the budget: cl plan-0442) refuses the parse.
        let prepared = crate::dtd::prepare(xml, location)?;
        let xml = prepared.as_ref().map_or(xml, |p| p.body.as_str());
        let element_only = prepared.as_ref().map(|p| p.element_only.clone()).unwrap_or_default();
        let mut reader = NsReader::from_str(xml);
        reader.config_mut().trim_text(false);
        reader.config_mut().expand_empty_elements = true;
        let mut doc = Document::with_root();
        let mut stack: Vec<usize> = vec![0];
        let mut pending_text = String::new();
        // The external entities being read: (URI, the node their content
        // goes into) — crate::dtd marks each one's replacement text.
        let mut entities: Vec<(Rc<str>, usize)> = Vec::new();
        let mut buf = Vec::new();
        // element name -> (attribute name, default value), from the DTD.
        let mut defaults: Vec<(String, String, String)> =
            prepared.as_ref().map(|p| p.defaults.clone()).unwrap_or_default();
        let mut attr_types: Vec<(String, String, AttrType)> = prepared.as_ref().map(|p| p.attr_types.clone()).unwrap_or_default();
        // an attribute's DTD type, by element and attribute name; xml:id is
        // an ID whatever the DTD says (xml:id 1.0 §4)
        fn type_of(types: &[(String, String, AttrType)], element: &str, attr: &str) -> Option<AttrType> {
            if attr == "xml:id" {
                return Some(AttrType::Id);
            }
            types.iter().find(|(e, a, _)| e == element && a == attr).map(|(_, _, t)| *t)
        }

        // each node record and each text the parse makes is asked for, in
        // the name of the builtin whose parse it is, and the deadline read
        // (cl plan-0469, decisions 751 and 752)
        const PARSE: &str = "an XML parse";
        const NODE: usize = std::mem::size_of::<NodeData>() + std::mem::size_of::<usize>();
        fn grow(doc: &Document, bytes: usize) -> XdmResult<()> {
            // and the node records' vector, when it is about to double
            let doubling = if doc.nodes.len() == doc.nodes.capacity() { doc.nodes.capacity().max(4) * std::mem::size_of::<NodeData>() } else { 0 };
            crate::metered::ask_running(bytes + doubling, PARSE)?;
            crate::metered::due_running(1, PARSE)
        }

        fn flush_text(doc: &mut Document, stack: &[usize], text: &mut String, element_only: &HashSet<String>) -> XdmResult<()> {
            if text.is_empty() {
                return Ok(());
            }
            let parent = *stack.last().expect("open element");
            // Whitespace outside the document element is not a text
            // node (XDM §6.1.2 / XML §2.1 Misc); anything else there
            // is a parse error the reader would have raised. Nor is it
            // inside an element the DTD declares element-only (XSLT 3.0
            // §4.3, the Infoset's [element content whitespace]).
            let ignorable = parent == 0
                || (!element_only.is_empty()
                    && doc.nodes[parent].name.as_ref().map_or(false, |n| element_only.contains(&n.lexical())));
            if ignorable && text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
                text.clear();
                return Ok(());
            }
            grow(doc, NODE + text.len())?;
            let index = doc.nodes.len();
            let mut data = NodeData::new(NodeKind::Text, Some(parent));
            data.value = Some(Rc::from(text.as_str()));
            doc.nodes.push(data);
            doc.nodes[parent].children.push(index);
            text.clear();
            Ok(())
        }

        loop {
            let event = reader
                .read_resolved_event_into(&mut buf)
                .map_err(|e| XdmError::new("FODC0002", format!("XML parse error: {e}")))?;
            match event {
                (resolved, Event::Start(start)) => {
                    flush_text(&mut doc, &stack, &mut pending_text, &element_only)?;
                    let parent = *stack.last().expect("open element");
                    let index = doc.nodes.len();
                    let mut data = NodeData::new(NodeKind::Element, Some(parent));
                    let raw = start.name();
                    let (prefix, local) = split_prefix(std::str::from_utf8(raw.as_ref()).unwrap_or(""));
                    // XML 1.0 §2.3 / Namespaces §3: a name quick-xml does
                    // not check (fn:doc of `<german\u{bc}umlaut/>` is
                    // FODC0002, QT3 fn-doc-27/28)
                    if !crate::rt::is_ncname(local) || prefix.is_some_and(|p| !crate::rt::is_ncname(p)) {
                        return Err(XdmError::new("FODC0002", format!("XML parse error: `{}` is not a name", String::from_utf8_lossy(raw.as_ref()))));
                    }
                    let namespace = match resolved {
                        ResolveResult::Bound(ns) => Some(String::from_utf8_lossy(ns.as_ref()).to_string()),
                        // a prefix no declaration binds (Namespaces in XML
                        // §5; parse-xml("<p:a/>") is FODC0006)
                        ResolveResult::Unknown(p) => {
                            return Err(XdmError::new("FODC0002", format!("XML parse error: the prefix `{}` is not bound", String::from_utf8_lossy(&p))))
                        }
                        _ => None,
                    };
                    data.name = Some(QName::new(namespace.as_deref(), prefix, local));
                    data.entity_base = entity_base_at(&entities, parent);
                    grow(&doc, NODE)?;
                    doc.nodes.push(data);
                    doc.nodes[parent].children.push(index);
                    // Attributes and namespace declarations, in source order.
                    for attr in start.attributes() {
                        let attr = attr.map_err(|e| {
                            XdmError::new("FODC0002", format!("XML parse error: {e}"))
                        })?;
                        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        // Attribute-value normalization, XML §3.3.3: a
                        // literal tab, LF or CR in the value becomes a
                        // space BEFORE references are expanded, so an
                        // `&#10;` survives. quick-xml leaves this to us.
                        let raw = String::from_utf8_lossy(attr.value.as_ref());
                        let normalized: String = raw
                            .chars()
                            .map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c })
                            .collect();
                        let value = quick_xml::escape::unescape(&normalized)
                            .map_err(|e| XdmError::new("FODC0002", format!("XML parse error: {e}")))?
                            .to_string();
                        // xml:id is an ID, its value normalized as one is
                        // (xml:id 1.0 §4; QT3 fn-doc-37)
                        let value = if key == "xml:id" { value.split(' ').filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ") } else { value };
                        if key == "xmlns" {
                            doc.nodes[index].namespace_decls.push((Rc::from(""), Rc::from(value.as_str())));
                            continue;
                        }
                        if let Some(prefix) = key.strip_prefix("xmlns:") {
                            doc.nodes[index].namespace_decls.push((Rc::from(prefix), Rc::from(value.as_str())));
                            continue;
                        }
                        let (aprefix, alocal) = split_prefix(key);
                        let (ans, _) = reader.resolve_attribute(attr.key);
                        let anamespace = match ans {
                            ResolveResult::Bound(ns) => Some(String::from_utf8_lossy(ns.as_ref()).to_string()),
                            ResolveResult::Unknown(p) => {
                                return Err(XdmError::new("FODC0002", format!("XML parse error: the prefix `{}` is not bound", String::from_utf8_lossy(&p))))
                            }
                            _ => None,
                        };
                        let aindex = doc.nodes.len();
                        let mut adata = NodeData::new(NodeKind::Attribute, Some(index));
                        adata.attr_type = type_of(&attr_types, &doc.nodes[index].name.as_ref().map(|n| n.lexical()).unwrap_or_default(), key);
                        adata.name = Some(QName::new(anamespace.as_deref(), aprefix, alocal));
                        adata.value = Some(Rc::from(value.as_str()));
                        grow(&doc, NODE + value.len())?;
                        doc.nodes.push(adata);
                        doc.nodes[index].attributes.push(aindex);
                    }
                    // Any DTD default this element does not carry (XML
                    // §3.3.2), in declaration order after its own.
                    if !defaults.is_empty() {
                        let ename = doc.nodes[index]
                            .name
                            .as_ref()
                            .map(|n| n.lexical())
                            .unwrap_or_default();
                        for (elem, attr, value) in &defaults {
                            if *elem != ename {
                                continue;
                            }
                            let present = doc.nodes[index].attributes.iter().any(|a| {
                                doc.nodes[*a].name.as_ref().map(|n| n.lexical()).as_deref() == Some(attr.as_str())
                            });
                            if present {
                                continue;
                            }
                            // a defaulted namespace declaration declares
                            // (XML Namespaces §3; QT3 fn-doc-29's #FIXED
                            // xmlns:xlink)
                            if let Some(p) = attr.strip_prefix("xmlns:") {
                                if !doc.nodes[index].namespace_decls.iter().any(|(dp, _)| &**dp == p) {
                                    doc.nodes[index].namespace_decls.push((Rc::from(p), Rc::from(value.as_str())));
                                }
                                continue;
                            }
                            if attr == "xmlns" {
                                continue;
                            }
                            let (aprefix, alocal) = split_prefix(attr);
                            let ai = doc.nodes.len();
                            let mut adata = NodeData::new(NodeKind::Attribute, Some(index));
                            adata.attr_type = type_of(&attr_types, &ename, attr);
                            adata.name = Some(QName::new(None, aprefix, alocal));
                            adata.value = Some(Rc::from(value.as_str()));
                            grow(&doc, NODE + value.len())?;
                            doc.nodes.push(adata);
                            doc.nodes[index].attributes.push(ai);
                        }
                    }
                    stack.push(index);
                }
                (_, Event::End(_)) => {
                    flush_text(&mut doc, &stack, &mut pending_text, &element_only)?;
                    stack.pop();
                }
                (_, Event::Text(t)) => {
                    let text = t
                        .unescape()
                        .map_err(|e| XdmError::new("FODC0002", format!("XML parse error: {e}")))?;
                    grow(&doc, text.len())?;
                    pending_text.push_str(&text);
                }
                (_, Event::CData(c)) => {
                    grow(&doc, c.len())?;
                    pending_text.push_str(&String::from_utf8_lossy(c.as_ref()));
                }
                (_, Event::Comment(c)) => {
                    flush_text(&mut doc, &stack, &mut pending_text, &element_only)?;
                    let parent = *stack.last().expect("open element");
                    let index = doc.nodes.len();
                    let mut data = NodeData::new(NodeKind::Comment, Some(parent));
                    data.value = Some(Rc::from(String::from_utf8_lossy(c.as_ref()).as_ref()));
                    data.entity_base = entity_base_at(&entities, parent);
                    grow(&doc, NODE + c.len())?;
                    doc.nodes.push(data);
                    doc.nodes[parent].children.push(index);
                }
                (_, Event::PI(pi)) => {
                    let content = String::from_utf8_lossy(pi.as_ref()).to_string();
                    let (target, data_part) = match content.split_once(char::is_whitespace) {
                        Some((t, d)) => (t.to_string(), d.trim_start().to_string()),
                        None => (content.clone(), String::new()),
                    };
                    // An external entity's bounds (crate::dtd): no node, and
                    // no break in the text either side — `x&e;y' is still
                    // one text node when the entity's text is.
                    if prepared.is_some() && target == crate::dtd::ENTITY_START {
                        entities.push((Rc::from(data_part.as_str()), *stack.last().expect("open element")));
                        continue;
                    }
                    if prepared.is_some() && target == crate::dtd::ENTITY_END {
                        entities.pop();
                        continue;
                    }
                    flush_text(&mut doc, &stack, &mut pending_text, &element_only)?;
                    let parent = *stack.last().expect("open element");
                    let index = doc.nodes.len();
                    let mut data = NodeData::new(NodeKind::ProcessingInstruction, Some(parent));
                    data.name = Some(QName::new(None, None, &target));
                    data.value = Some(Rc::from(data_part.as_str()));
                    data.entity_base = entity_base_at(&entities, parent);
                    grow(&doc, NODE + data_part.len())?;
                    doc.nodes.push(data);
                    doc.nodes[parent].children.push(index);
                }
                (_, Event::DocType(dt)) => {
                    // The internal subset's ATTLIST DEFAULTS. XML §3.3.2:
                    // an attribute declared with a default (#FIXED or a
                    // plain literal) is supplied on every element of that
                    // type that does not carry it, and the XDM tree has it
                    // like any other (XSLT30TS attribute-0501 copies a
                    // #FIXED attribute; the engine and SaxonJ-HE 13.0 both
                    // show it). Everything else in the subset is skipped,
                    // as before.
                    if prepared.is_none() {
                        attlist_defaults(&String::from_utf8_lossy(dt.as_ref()), &mut defaults);
                        attr_types.extend(attlist_types(&String::from_utf8_lossy(dt.as_ref())));
                    }
                }
                (_, Event::Decl(_)) => {}
                (_, Event::Empty(_)) => unreachable!("expand_empty_elements is on"),
                (_, Event::Eof) => {
                    // an element still open at the end is no document
                    // (fn:parse-xml("<a>Test123"), QT3 parse-xml-004)
                    if stack.len() > 1 {
                        return Err(XdmError::new("FODC0002", "XML parse error: an element is not closed at the end of the input"));
                    }
                    break;
                }
            }
            buf.clear();
        }
        flush_text(&mut doc, &stack, &mut pending_text, &element_only)?;
        Ok(Rc::new(doc))
    }
}


/// The ATTLIST DEFAULTS of a DOCTYPE's internal subset, as
/// (element, attribute, value) in declaration order. XML §3.3.2: a
/// declaration ends with either `#REQUIRED`, `#IMPLIED`, an optional
/// `#FIXED` and a quoted default, or a quoted default alone — only the
/// last two supply a value. Anything the scan does not understand is
/// ignored: this reads defaults, it does not validate.
pub(crate) fn attlist_defaults(subset: &str, out: &mut Vec<(String, String, String)>) {
    attlist_scan(subset, out, &mut Vec::new());
}

/// The ATTLIST attribute TYPES fn:id and fn:idref read: (element,
/// attribute, ID / IDREF / IDREFS), in declaration order.
pub(crate) fn attlist_types(subset: &str) -> Vec<(String, String, AttrType)> {
    let mut types = Vec::new();
    attlist_scan(subset, &mut Vec::new(), &mut types);
    types
}

fn attlist_scan(subset: &str, out: &mut Vec<(String, String, String)>, types: &mut Vec<(String, String, AttrType)>) {
    let mut rest = subset;
    while let Some(at) = rest.find("<!ATTLIST") {
        rest = &rest[at + "<!ATTLIST".len()..];
        let end = match rest.find('>') {
            Some(i) => i,
            None => return,
        };
        let (decl, tail) = rest.split_at(end);
        rest = &tail[1..];
        let mut words = decl.split_whitespace();
        let element = match words.next() {
            Some(e) => e.to_string(),
            None => continue,
        };
        // Each definition: name type [type continues…] default
        let fields: Vec<&str> = words.collect();
        let mut i = 0;
        while i < fields.len() {
            let name = fields[i].to_string();
            let kind = match fields.get(i + 1).copied() {
                Some("ID") => Some(AttrType::Id),
                Some("IDREF") => Some(AttrType::IdRef),
                Some("IDREFS") => Some(AttrType::IdRefs),
                _ => None,
            };
            if let Some(k) = kind {
                types.push((element.clone(), name.clone(), k));
            }
            let mut j = i + 1;
            // Skip the type, which may be a parenthesised enumeration
            // spanning several whitespace-separated pieces.
            if j < fields.len() && fields[j].starts_with('(') {
                while j < fields.len() && !fields[j].ends_with(')') {
                    j += 1;
                }
                j += 1;
            } else {
                j += 1;
            }
            if j < fields.len() && fields[j] == "#FIXED" {
                j += 1;
            }
            match fields.get(j) {
                Some(field) if field.starts_with('"') || field.starts_with('\'') => {
                    let quote = field.chars().next().expect("a quote");
                    // The literal may contain spaces: re-join until it closes.
                    let mut literal = String::from(&field[1..]);
                    let mut k = j;
                    while !literal.ends_with(quote) {
                        k += 1;
                        match fields.get(k) {
                            Some(more) => {
                                literal.push(' ');
                                literal.push_str(more);
                            }
                            None => break,
                        }
                    }
                    let value = literal.trim_end_matches(quote).to_string();
                    out.push((element.clone(), name, value));
                    i = k + 1;
                }
                // #REQUIRED / #IMPLIED supply nothing.
                _ => i = j + 1,
            }
        }
    }
}

fn split_prefix(qname: &str) -> (Option<&str>, &str) {
    match qname.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, qname),
    }
}

/// A BORROWED node handle: `(&'d Document, index)`. `Copy`, no
/// refcount traffic, and its lifetime is the document's — which is the
/// memory contract a compiled stylesheet states in its signature:
/// `fn transform<'d>(doc: &'d Document, out: &mut Builder)`. No handle
/// outlives the document, and storing one beyond `'d` is a compile
/// error. `Node` (below) is the owning handle for values that must
/// outlive a borrow.
///
/// The proof, both ways. Navigation inside the document's extent is
/// free and compiles:
///
/// ```
/// use weft_xdm::{Document, NodeKind};
/// let doc = Document::parse("<a><b/><b/></a>").unwrap();
/// let root = doc.root_ref();
/// let a = root.children().next().unwrap();
/// let count = a.children().filter(|c| c.kind() == NodeKind::Element).count();
/// assert_eq!(count, 2);
/// ```
///
/// A handle that would outlive its document is REFUSED at compile
/// time — this is the escape the transcript's memory design forbids,
/// and the borrow checker is what forbids it:
///
/// ```compile_fail,E0597
/// use weft_xdm::{Document, NodeRef};
/// let escaped: NodeRef;
/// {
///     let doc = Document::parse("<a/>").unwrap();
///     escaped = doc.root_ref();          // borrows `doc`
/// }                                      // `doc` dropped here
/// let _ = escaped.kind();                // error[E0597]: `doc` does not live long enough
/// ```
///
/// The one door from a borrow to ownership is explicit, and pays the
/// refcount only there: [`NodeRef::to_owned_node`].
#[derive(Clone, Copy, Debug)]
pub struct NodeRef<'d> {
    doc: &'d Document,
    index: usize,
}

/// What [`NodeRef::walk`] tells its visitor: a node entered (before its
/// children) or left (after them).
#[derive(Clone, Copy, Debug)]
pub enum Visit<'d> {
    Enter(NodeRef<'d>),
    Leave(NodeRef<'d>),
}

impl Document {
    fn ns_table(&self) -> &NsTable {
        self.ns.get_or_init(|| {
            let mut t = NsTable::default();
            let xml: (Rc<str>, Rc<str>) = (Rc::from("xml"), Rc::from("http://www.w3.org/XML/1998/namespace"));
            // cl plan-0666 (decision 1132): each element's two lists from
            // its parent's, shared until it changes them, in one pass —
            // two walks up the ancestors an element made a document N deep
            // cost N² (94 s at 100,000, cl plan-0637 W16)
            let mut memo: Vec<Option<ScopeLists>> = vec![None; self.nodes.len()];
            for (i, d) in self.nodes.iter().enumerate() {
                if d.kind != NodeKind::Element {
                    continue;
                }
                let (chain, scope) = self.scope_lists(i, &mut memo);
                let mut bound: Vec<(Rc<str>, Rc<str>)> = Vec::with_capacity(chain.len() + 1);
                bound.push(xml.clone());
                bound.extend(chain.iter().filter(|(_, u)| !u.is_empty()).cloned());
                let seen = |p: &Rc<str>, bound: &[(Rc<str>, Rc<str>)]| &**p == "xml" || chain.iter().any(|(q, _)| q == p) || bound.iter().any(|(q, _)| q == p);
                // an element or attribute name's own namespace is in
                // scope even when no declaration is written (a built tree)
                let names = std::iter::once(d.name.as_ref()).chain(d.attributes.iter().map(|a| self.nodes[*a].name.as_ref()));
                for q in names.flatten() {
                    if let Some(u) = q.namespace.as_ref().filter(|u| !u.is_empty()) {
                        let p: Rc<str> = q.prefix.clone().unwrap_or_else(|| Rc::from(""));
                        if !seen(&p, &bound) {
                            bound.push((p, u.clone()));
                        }
                    }
                }
                // cl plan-0603: and an element's name over an inherited
                // binding of its prefix, its ancestors' names too — the
                // scope without `xml', an attribute's prefix added
                let mut own: Option<Vec<(Rc<str>, Rc<str>)>> = scope.iter().any(|(p, _)| &**p == "xml").then(|| scope.iter().filter(|(p, _)| &**p != "xml").cloned().collect());
                for a in &d.attributes {
                    if let Some(q) = self.nodes[*a].name.as_ref() {
                        if let (Some(p), Some(u)) = (q.prefix.as_ref(), q.namespace.as_ref().filter(|u| !u.is_empty())) {
                            let rule: &[(Rc<str>, Rc<str>)] = own.as_deref().unwrap_or(&scope);
                            if !rule.iter().any(|(r, _)| r == p) {
                                own.get_or_insert_with(|| scope.to_vec()).push((p.clone(), u.clone()));
                            }
                        }
                    }
                }
                let bound = by_rule(bound, own.as_deref().unwrap_or(&scope), false);
                t.of.insert(i, (t.nodes.len(), bound.len()));
                for (p, u) in bound {
                    let mut n = NodeData::new(NodeKind::Namespace, Some(i));
                    n.name = (!p.is_empty()).then(|| QName { namespace: None, prefix: None, local: p });
                    n.value = Some(u);
                    t.nodes.push(n);
                }
            }
            t
        })
    }

    /// Element I's two lists (cl plan-0666), each its parent element's
    /// shared until I changes it: its CHAIN, the declarations in scope
    /// nearest first, one a prefix, an undeclaration kept (as an empty
    /// namespace) and `xml' left out — what a walk up the ancestors reads —
    /// and its SCOPE, Document::name_scope's list before `xml' is taken out.
    /// MEMO holds every element's lists made so far; an ancestor's not yet
    /// made (an arena not in document order) is made first, on a worklist,
    /// so a document N deep costs N steps, not N².
    fn scope_lists(&self, i: usize, memo: &mut [Option<ScopeLists>]) -> ScopeLists {
        if let Some(l) = &memo[i] {
            return l.clone();
        }
        let mut todo = vec![i];
        let mut at = self.nodes[i].parent;
        while let Some(e) = at {
            if self.nodes[e].kind != NodeKind::Element || memo[e].is_some() {
                break;
            }
            todo.push(e);
            at = self.nodes[e].parent;
        }
        let mut lists: ScopeLists = match at.and_then(|e| memo[e].clone()) {
            Some(l) => l,
            None => (Rc::new(Vec::new()), Rc::new(Vec::new())),
        };
        for e in todo.into_iter().rev() {
            lists = self.scope_step(e, &lists);
            memo[e] = Some(lists.clone());
        }
        lists
    }

    /// Element E's lists from its parent's, PARENT (see
    /// [`Document::scope_lists`]): the parent's own when E declares nothing
    /// and its name leaves the scope as it is.
    fn scope_step(&self, e: usize, parent: &ScopeLists) -> ScopeLists {
        let d = &self.nodes[e];
        let decls = &d.namespace_decls;
        let chain = if decls.iter().all(|(p, _)| &**p == "xml") {
            parent.0.clone()
        } else {
            let mut c: Vec<(Rc<str>, Rc<str>)> = Vec::with_capacity(decls.len() + parent.0.len());
            for (p, u) in decls {
                if &**p != "xml" && !c.iter().any(|(q, _)| q == p) {
                    c.push((p.clone(), u.clone()));
                }
            }
            let own = c.len();
            for (p, u) in parent.0.iter() {
                if !c[..own].iter().any(|(q, _)| q == p) {
                    c.push((p.clone(), u.clone()));
                }
            }
            Rc::new(c)
        };
        // the name's binding over the declarations' (name_scope's loop body)
        let named: Option<(Rc<str>, Option<&Rc<str>>)> = d.name.as_ref().map(|q| (q.prefix.clone().unwrap_or_else(|| Rc::from("")), q.namespace.as_ref().filter(|u| !u.is_empty())));
        let unchanged = |s: &[(Rc<str>, Rc<str>)]| match &named {
            None => true,
            Some((p, Some(u))) => s.last().is_some_and(|(q, v)| q == p && v == *u),
            Some((p, None)) if p.is_empty() => !s.iter().any(|(q, _)| q.is_empty()),
            Some(_) => true,
        };
        let scope = if decls.is_empty() && unchanged(&parent.1) {
            parent.1.clone()
        } else {
            let mut scope: Vec<(Rc<str>, Rc<str>)> = parent.1.to_vec();
            for (p, u) in decls {
                scope.retain(|(q, _)| q != p);
                if !u.is_empty() {
                    scope.push((p.clone(), u.clone()));
                }
            }
            match named {
                Some((prefix, Some(u))) => {
                    scope.retain(|(p, _)| *p != prefix);
                    scope.push((prefix, u.clone()));
                }
                Some((prefix, None)) if prefix.is_empty() => scope.retain(|(p, _)| !p.is_empty()),
                _ => {}
            }
            Rc::new(scope)
        };
        (chain, scope)
    }

    /// The bindings in scope on element I (`xml' left out) as XDM 3.1 §6.2
    /// reads a built tree — the rule xpath-ir's pul.rs element_scope applies
    /// (cl plan-0573): from the root down, each element's declarations over
    /// its parent's bindings (an undeclaration removing its prefix), then
    /// the binding its own NAME implies over both — its prefix bound to its
    /// namespace, or for an unprefixed name in no namespace the default
    /// removed. A constructor writes no declaration for a binding its
    /// element's name decides (cl plan-0536), so until cl plan-0603 the
    /// axis read an inherited default over the name's: `<x xmlns="a">{<y
    /// xmlns="b"/>}</x>/*' bound "" to "a".
    fn name_scope(&self, i: usize) -> Vec<(Rc<str>, Rc<str>)> {
        let mut chain = Vec::new();
        let mut at = Some(i);
        while let Some(e) = at {
            if self.nodes[e].kind == NodeKind::Element {
                chain.push(e);
            }
            at = self.nodes[e].parent;
        }
        let mut scope: Vec<(Rc<str>, Rc<str>)> = Vec::new();
        for e in chain.into_iter().rev() {
            let d = &self.nodes[e];
            for (p, u) in &d.namespace_decls {
                scope.retain(|(q, _)| q != p);
                if !u.is_empty() {
                    scope.push((p.clone(), u.clone()));
                }
            }
            if let Some(q) = &d.name {
                let prefix: Rc<str> = q.prefix.clone().unwrap_or_else(|| Rc::from(""));
                match q.namespace.as_ref().filter(|u| !u.is_empty()) {
                    Some(u) => {
                        scope.retain(|(p, _)| *p != prefix);
                        scope.push((prefix, u.clone()));
                    }
                    None if prefix.is_empty() => scope.retain(|(p, _)| !p.is_empty()),
                    None => {}
                }
            }
        }
        scope.retain(|(p, _)| &**p != "xml");
        scope
    }

    fn data_at(&self, index: usize) -> &NodeData {
        if index >= NS_BASE {
            &self.ns_table().nodes[index - NS_BASE]
        } else {
            &self.nodes[index]
        }
    }

    /// The document node, borrowed.
    pub fn root_ref(&self) -> NodeRef<'_> {
        NodeRef { doc: self, index: 0 }
    }

    /// The node at INDEX (its document order), borrowed — how a
    /// sequence-mode [`Builder`](crate::builder::Builder) hands back the
    /// nodes it recorded by position.
    pub fn node_ref(&self, index: usize) -> NodeRef<'_> {
        assert!(index < self.nodes.len(), "a node index within the document");
        NodeRef { doc: self, index }
    }
}

/// A node's string value's name in a quota's refusal (cl plan-0469).
pub const STRING_VALUE: &str = "a node's string value";

impl<'d> NodeRef<'d> {
    /// The byte ranges of this text node's text whose output escaping a
    /// stylesheet disabled (XSLT 3.0 §26.2; cl plan-0628), in order.
    pub fn escaping_disabled(&self) -> impl Iterator<Item = (usize, usize)> + 'd {
        let index = self.index;
        self.doc.escaping_disabled.iter().filter(move |(n, ..)| *n == index).map(|&(_, start, end)| (start, end))
    }

    fn data(&self) -> &'d NodeData {
        self.doc.data_at(self.index)
    }

    fn at(&self, index: usize) -> NodeRef<'d> {
        NodeRef { doc: self.doc, index }
    }

    /// The namespace axis (XPath 3.1 §3.3.2.1): an element's namespace
    /// nodes, `xml` first; nothing for any other node.
    pub fn namespaces(&self) -> Vec<NodeRef<'d>> {
        if self.kind() != NodeKind::Element {
            return Vec::new();
        }
        let (first, n) = self.doc.ns_table().of.get(&self.index).copied().unwrap_or((0, 0));
        (first..first + n).map(|k| self.at(NS_BASE + k)).collect()
    }

    pub fn kind(&self) -> NodeKind {
        self.data().kind
    }

    pub fn name(&self) -> Option<&'d QName> {
        self.data().name.as_ref()
    }

    /// The URI of the external entity this node began, if any (see
    /// `NodeData::entity_base`).
    /// An attribute's DTD type when fn:id / fn:idref read it (ID, IDREF,
    /// IDREFS; xml:id is an ID).
    pub fn attr_type(&self) -> Option<AttrType> {
        self.data().attr_type
    }

    /// Is this an element annotated xs:anyType (constructed under
    /// `construction preserve', cl plan-0573) rather than xs:untyped?
    pub fn is_any_type(&self) -> bool {
        self.kind() == NodeKind::Element && self.data().any_type
    }

    pub fn entity_base(&self) -> Option<&'d str> {
        self.data().entity_base.as_deref()
    }

    pub fn value(&self) -> Option<&'d str> {
        self.data().value.as_deref()
    }

    pub fn document(&self) -> &'d Document {
        self.doc
    }

    /// The namespace NODES of this element (XDM §6.2): every binding in
    /// scope, the nearest declaration winning — not only those written on
    /// the element itself, which is what `xsl:copy` copies (namespace-0905
    /// keeps an `xmlns:z` inherited from an ancestor) — and, since cl
    /// plan-0603, an element's own name binding its prefix over an
    /// inherited one, its ancestors' names too (Document::name_scope); an
    /// undeclaration stays as an empty namespace.
    pub fn in_scope_namespaces(&self) -> Vec<(Rc<str>, Rc<str>)> {
        let mut out: Vec<(Rc<str>, Rc<str>)> = Vec::new();
        let mut node = Some(*self);
        while let Some(n) = node {
            for (prefix, uri) in n.namespace_declarations() {
                if !out.iter().any(|(p, _)| p == prefix) {
                    out.push((prefix.clone(), uri.clone()));
                }
            }
            node = n.parent();
        }
        if self.index >= NS_BASE {
            return out;
        }
        by_rule(out, &self.doc.name_scope(self.index), true)
    }

    /// Namespace declarations written on this element: (prefix, uri).
    pub fn namespace_declarations(&self) -> &'d [(Rc<str>, Rc<str>)] {
        &self.data().namespace_decls
    }

    pub fn is_same(&self, other: &NodeRef<'d>) -> bool {
        std::ptr::eq(self.doc, other.doc) && self.index == other.index
    }

    /// Document order WITHIN this node's document.
    pub fn document_order(&self) -> usize {
        self.index
    }

    /// Document order across documents: the document's creation sequence,
    /// then the node's place in it. A sequence can mix the source with a
    /// temporary tree; sorting by the index alone interleaved them.
    ///
    /// The place is a u64 on every target: the index shifted by NS_SHIFT
    /// in a 32-bit usize lost its high bits from the 4,096th node, so a
    /// later node keyed below an earlier one (cl plan-0219;
    /// tests/order_32.rs under wasm32-wasip1).
    pub fn order_key(&self) -> (u64, u64) {
        // a namespace node comes after its element and before the
        // element's attributes and children (XDM 3.1 §2.4)
        if self.index >= NS_BASE {
            let parent = self.data().parent.expect("a namespace node's element");
            let (first, _) = self.doc.ns_table().of[&parent];
            return (self.doc.order, ((parent as u64) << NS_SHIFT) + 1 + (self.index - NS_BASE - first) as u64);
        }
        (self.doc.order, (self.index as u64) << NS_SHIFT)
    }

    pub fn parent(&self) -> Option<NodeRef<'d>> {
        self.data().parent.map(|p| self.at(p))
    }

    pub fn children(&self) -> impl Iterator<Item = NodeRef<'d>> + 'd {
        let doc = self.doc;
        self.data().children.iter().map(move |&c| NodeRef { doc, index: c })
    }

    pub fn attributes(&self) -> impl Iterator<Item = NodeRef<'d>> + 'd {
        let doc = self.doc;
        self.data().attributes.iter().map(move |&a| NodeRef { doc, index: a })
    }

    /// The parent's children and this node's place among them; none for an
    /// attribute, a namespace node or a parentless node (no siblings). The
    /// place is found by binary search — a tree built in document order
    /// numbers its children increasing — or, where that fails, linearly
    /// (cl plan-0630: a sibling step with a constant predicate walks its
    /// axis in place to its node, never the parent's children collected).
    fn sibling_place(&self) -> Option<(&'d [usize], usize)> {
        if matches!(self.kind(), NodeKind::Attribute | NodeKind::Namespace) {
            return None;
        }
        let doc: &'d Document = self.doc;
        let kids: &'d [usize] = &doc.data_at(self.data().parent?).children;
        let place = match kids.binary_search(&self.index) {
            Ok(i) => i,
            Err(_) => kids.iter().position(|&c| c == self.index)?,
        };
        Some((kids, place))
    }

    /// The following-sibling axis, in document order.
    pub fn following_siblings(&self) -> impl Iterator<Item = NodeRef<'d>> + 'd {
        let doc = self.doc;
        let after: &'d [usize] = self.sibling_place().map_or(&[], |(kids, i)| &kids[i + 1..]);
        after.iter().map(move |&c| NodeRef { doc, index: c })
    }

    /// The preceding-sibling axis, in axis order: nearest first.
    pub fn preceding_siblings(&self) -> impl Iterator<Item = NodeRef<'d>> + 'd {
        let doc = self.doc;
        let before: &'d [usize] = self.sibling_place().map_or(&[], |(kids, i)| &kids[..i]);
        before.iter().rev().map(move |&c| NodeRef { doc, index: c })
    }

    /// Descendants in document order.
    pub fn descendants(&self) -> Vec<NodeRef<'d>> {
        let mut out = Vec::new();
        self.collect_descendants(&mut out);
        out
    }

    /// Each descendant pushed as it is reached, depth first: the ancestors'
    /// remaining children wait on a worklist, not the stack (cl plan-0637;
    /// the recursion died at 86,768 nested elements natively, 6,863 in js).
    #[inline(never)]
    fn collect_descendants(&self, out: &mut Vec<NodeRef<'d>>) {
        let doc = self.doc;
        let mut pending: Pending<(&'d [usize], usize)> = Pending::new();
        let (mut kids, mut i): (&'d [usize], usize) = (&self.data().children, 0);
        loop {
            if let Some(&c) = kids.get(i) {
                i += 1;
                out.push(NodeRef { doc, index: c });
                let grand: &'d [usize] = &doc.data_at(c).children;
                if !grand.is_empty() {
                    pending.push((kids, i));
                    (kids, i) = (grand, 0);
                }
            } else if let Some(up) = pending.pop() {
                (kids, i) = up;
            } else {
                return;
            }
        }
    }

    /// Does F hold for a descendant, in document order, stopping at the
    /// first that does? The ancestors' remaining children wait on a
    /// worklist, not the stack (cl plan-0637: xpath-ir's descendant step,
    /// which walks rather than collects, died at 86,758 nested elements
    /// natively).
    #[inline(never)]
    pub fn any_descendant(&self, mut f: impl FnMut(NodeRef<'d>) -> bool) -> bool {
        let doc = self.doc;
        let mut pending: Pending<(&'d [usize], usize)> = Pending::new();
        let (mut kids, mut i): (&'d [usize], usize) = (&self.data().children, 0);
        loop {
            if let Some(&c) = kids.get(i) {
                i += 1;
                if f(NodeRef { doc, index: c }) {
                    return true;
                }
                let grand: &'d [usize] = &doc.data_at(c).children;
                if !grand.is_empty() {
                    pending.push((kids, i));
                    (kids, i) = (grand, 0);
                }
            } else if let Some(up) = pending.pop() {
                (kids, i) = up;
            } else {
                return false;
            }
        }
    }

    /// This node and its descendants, depth first in document order, F told
    /// of each as it is entered ([`Visit::Enter`], answering whether to
    /// visit its children) and as it is left ([`Visit::Leave`], after its
    /// children; its answer unread). The ancestors' remaining children wait
    /// on a worklist, not the stack (cl plan-0637, CL plan-0605's pattern):
    /// the visits a recursion makes, in its order, at any depth. F's error
    /// ends the walk.
    #[inline(never)]
    pub fn walk<E>(&self, mut f: impl FnMut(Visit<'d>) -> Result<bool, E>) -> Result<(), E> {
        let mut pending: Pending<(NodeRef<'d>, usize)> = Pending::new();
        if f(Visit::Enter(*self))? {
            pending.push((*self, 0));
        } else {
            f(Visit::Leave(*self))?;
        }
        while let Some(top) = pending.top() {
            let (node, i) = *top;
            match node.data().children.get(i) {
                Some(&c) => {
                    top.1 += 1;
                    let child = node.at(c);
                    if f(Visit::Enter(child))? {
                        pending.push((child, 0));
                    } else {
                        f(Visit::Leave(child))?;
                    }
                }
                None => {
                    pending.pop();
                    f(Visit::Leave(node))?;
                }
            }
        }
        Ok(())
    }

    /// `fn:string` of the node (XDM §5).
    pub fn string_value(&self) -> String {
        match self.kind() {
            NodeKind::Document | NodeKind::Element => {
                let mut out = String::new();
                self.collect_text(&mut out);
                out
            }
            _ => self.value().unwrap_or("").to_string(),
        }
    }

    /// [`NodeRef::string_value`], its bytes asked for first while a
    /// ceiling is held (cl plan-0469, decision 751): an element's value
    /// copies all its descendant text, so atomizing N nested elements
    /// copies the text N times in one step. Refused by its own name, `a
    /// node's string value'.
    pub fn string_value_asked(&self) -> XdmResult<String> {
        if crate::metered::held().is_some() {
            let bytes = match self.kind() {
                NodeKind::Document | NodeKind::Element => self.text_len(),
                _ => self.value().map_or(0, str::len),
            };
            crate::metered::ask(bytes, STRING_VALUE)?;
        }
        Ok(self.string_value())
    }

    /// The bytes of this node's descendant text.
    fn text_len(&self) -> usize {
        let mut n = 0;
        self.each_text(|t| n += t.len());
        n
    }

    fn collect_text(&self, out: &mut String) {
        self.each_text(|t| out.push_str(t));
    }

    /// F over the text of each descendant text node reached through
    /// elements, in document order: the ancestors' remaining children on a
    /// worklist, not the stack (cl plan-0637).
    #[inline(never)]
    fn each_text(&self, mut f: impl FnMut(&'d str)) {
        let doc = self.doc;
        let mut pending: Pending<(&'d [usize], usize)> = Pending::new();
        let (mut kids, mut i): (&'d [usize], usize) = (&self.data().children, 0);
        loop {
            if let Some(&c) = kids.get(i) {
                i += 1;
                let d = doc.data_at(c);
                match d.kind {
                    NodeKind::Text => f(d.value.as_deref().unwrap_or("")),
                    NodeKind::Element if !d.children.is_empty() => {
                        pending.push((kids, i));
                        (kids, i) = (&d.children, 0);
                    }
                    _ => {}
                }
            } else if let Some(up) = pending.pop() {
                (kids, i) = up;
            } else {
                return;
            }
        }
    }

    /// An owning handle to the same node, for a value that must outlive
    /// the borrow — the one door from `'d` to `Rc`.
    pub fn to_owned_node(&self, doc: &Rc<Document>) -> Node {
        debug_assert!(std::ptr::eq(self.doc, Rc::as_ptr(doc)));
        Node { doc: Rc::clone(doc), index: self.index }
    }
}

/// A node: a handle into its document. Cheap to clone; clones are the
/// same node (`is_same`).
#[derive(Clone, Debug)]
pub struct Node {
    pub(crate) doc: Rc<Document>,
    pub(crate) index: usize,
}

impl Node {
    fn data(&self) -> &NodeData {
        self.doc.data_at(self.index)
    }

    fn at(&self, index: usize) -> Node {
        Node {
            doc: Rc::clone(&self.doc),
            index,
        }
    }

    pub fn kind(&self) -> NodeKind {
        self.data().kind
    }

    pub fn name(&self) -> Option<&QName> {
        self.data().name.as_ref()
    }

    pub fn document(&self) -> Rc<Document> {
        Rc::clone(&self.doc)
    }

    /// Node identity: same document, same slot.
    pub fn is_same(&self, other: &Node) -> bool {
        Rc::ptr_eq(&self.doc, &other.doc) && self.index == other.index
    }

    /// Document order within one document is arena order.
    pub fn document_order(&self) -> usize {
        self.index
    }

    pub fn parent(&self) -> Option<Node> {
        self.data().parent.map(|p| self.at(p))
    }

    pub fn children(&self) -> Vec<Node> {
        self.data().children.iter().map(|&c| self.at(c)).collect()
    }

    pub fn attributes(&self) -> Vec<Node> {
        self.data().attributes.iter().map(|&a| self.at(a)).collect()
    }

    /// Namespace declarations written on this element: (prefix, uri).
    pub fn namespace_declarations(&self) -> &[(Rc<str>, Rc<str>)] {
        &self.data().namespace_decls
    }

    /// The typed value's lexical form for the kinds that carry one
    /// (text, attribute, comment, PI); `None` for element and document.
    pub fn value(&self) -> Option<&str> {
        self.data().value.as_deref()
    }

    /// `fn:string` of the node (XDM §5): the concatenation of descendant
    /// text for documents and elements, the value otherwise.
    pub fn string_value(&self) -> String {
        match self.kind() {
            NodeKind::Document | NodeKind::Element => {
                let mut out = String::new();
                self.collect_text(&mut out);
                out
            }
            _ => self.value().unwrap_or("").to_string(),
        }
    }

    /// The borrowed handle's walk (cl plan-0637: on a worklist, not the
    /// stack).
    fn collect_text(&self, out: &mut String) {
        NodeRef { doc: &self.doc, index: self.index }.collect_text(out);
    }

    /// The attribute of this element named LOCAL in NAMESPACE, if any.
    pub fn attribute(&self, namespace: Option<&str>, local: &str) -> Option<Node> {
        self.attributes().into_iter().find(|a| {
            a.name()
                .map(|n| n.local.as_ref() == local && n.namespace.as_deref() == namespace)
                .unwrap_or(false)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_builds_arena_in_document_order() {
        let doc = Document::parse(r#"<a x="1"><b>hi</b><!--c--><?p d?>there</a>"#).unwrap();
        let root = doc.root();
        assert_eq!(root.kind(), NodeKind::Document);
        let a = &root.children()[0];
        assert_eq!(a.name().unwrap().local.as_ref(), "a");
        assert_eq!(a.attributes().len(), 1);
        assert_eq!(a.attribute(None, "x").unwrap().value(), Some("1"));
        let kids = a.children();
        assert_eq!(kids.len(), 4);
        assert_eq!(kids[0].kind(), NodeKind::Element);
        assert_eq!(kids[1].kind(), NodeKind::Comment);
        assert_eq!(kids[2].kind(), NodeKind::ProcessingInstruction);
        assert_eq!(kids[3].kind(), NodeKind::Text);
        assert_eq!(a.string_value(), "hithere");
        // arena order is document order
        assert!(kids[0].document_order() < kids[3].document_order());
        assert!(a.is_same(&kids[0].parent().unwrap()));
    }

    #[test]
    fn namespaces_resolve() {
        let doc = Document::parse(r#"<r xmlns="urn:d" xmlns:p="urn:p"><p:e p:a="v"/></r>"#).unwrap();
        let r = &doc.root().children()[0];
        assert_eq!(r.name().unwrap().namespace.as_deref(), Some("urn:d"));
        let e = &r.children()[0];
        let n = e.name().unwrap();
        assert_eq!(n.namespace.as_deref(), Some("urn:p"));
        assert_eq!(n.prefix.as_deref(), Some("p"));
        assert_eq!(e.attribute(Some("urn:p"), "a").unwrap().value(), Some("v"));
    }
}
