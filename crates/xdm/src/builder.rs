//! Result-tree construction.
//!
//! A `Builder` fills a fresh document arena in document order — which is
//! how a compiled sequence constructor writes its result: results flow
//! upward by destination passing, into a builder the caller owns,
//! rather than by return. Adjacent text merges into one node (XDM
//! §6.7.1 / XSLT 3.0 §5.7.1).

use std::rc::Rc;

use crate::arena::TreeArena;
use crate::error::{XdmError, XdmResult};
use crate::rt::{Item, Seq};
use crate::tree::{Document, NodeData, NodeKind, NodeRef, QName};
use crate::value::AtomicValue;

/// One item of a SEQUENCE under construction, in order: a node this
/// builder made, an EXISTING node (`xsl:sequence select="//a"` keeps the
/// source's nodes, identity and all — XSLT 3.0 §5.7.2), or an atomic
/// value (which a tree would turn into text, and a sequence keeps).
enum TopItem {
    Built(usize),
    /// The node's document, by address — compared, never dereferenced —
    /// and its index there.
    Existing(*const Document, usize),
    Atomic(AtomicValue),
    /// A function item kept at a sequence's top level, its lifetime ERASED
    /// as `Existing` erases a node's (restored by `finish_items`, whose
    /// arena outlives every document the function could have captured).
    Function(Rc<crate::rt::FnItem<'static>>),
    /// A document node made at the top level (`xsl:copy` or `xsl:copy-of`
    /// of one, under `as="document-node()*"` — copy-4302): a tree of its
    /// own, not the sequence's.
    Document(Rc<Document>),
    /// A map or an array kept at a sequence's top level (the runtime XSLT
    /// compiler's xsl:sequence, xsl:map, plan-0039), its lifetime erased as
    /// `Function`'s is.
    Value(Item<'static>),
}

/// The outer state `start_document` set aside: (document, open elements,
/// sequence mode, last-atomic).
type Saved = (Document, Vec<usize>, bool, bool);

/// The technique: spec:doc-rust-document-tree#destination-passing (implements) “Results are written into a builder”.
pub struct Builder {
    doc: Document,
    open: Vec<usize>,
    /// True while a SEQUENCE is being constructed rather than a tree
    /// (an `xsl:variable` with an `as`, XSLT 3.0 §9.3). The two text
    /// rules below belong to TREE construction (§5.7.1: adjacent text is
    /// merged, a zero-length text node is not added) and must not apply
    /// to the sequence's own items: `<xsl:variable as="xs:string">
    /// <xsl:value-of select="''"/>` binds a zero-length text node
    /// (select-2303), and three value-ofs are three items, not one
    /// (sequence-0129/0130). Only TOP-LEVEL text is affected; text
    /// inside a constructed element is tree text either way.
    sequence_mode: bool,
    /// The sequence's items in order, while `sequence_mode`: every node
    /// made at the top level, and what `atomic` / `existing_node` add.
    top_items: Vec<TopItem>,
    /// The last thing written was an atomic value's text: the next atomic
    /// is joined with a single space (XSLT 3.0 §5.7.1 — adjacent atomic values in
    /// the content sequence, across instructions, as the engine's
    /// APPEND-ATOMIC-TEXT joins them).
    last_atomic: bool,
    sealed: bool,
    /// The sequences whose top-level document node is being built now.
    saved: Vec<Saved>,
    /// The first content-construction error met (XTDE0410: an attribute or
    /// namespace after the open element's content began). The write that
    /// met it is not made; whoever finishes the build reports it
    /// (`check`, `finish_items`) — a builder method returns `&mut Self`,
    /// so the error waits for the next place that can return one.
    error: Option<XdmError>,
    /// XSLT 3.0 §25.2's OUTPUT STATE: true when this builder receives a
    /// variable's, parameter's, function's, key's or sort's value — the
    /// constructs that evaluate in TEMPORARY output state — or inherits it
    /// from the builder it was made inside. xsl:result-document here is
    /// XTDE1480. The principal result and a secondary result document are
    /// final (false, the default).
    temporary: bool,
    /// Where the content of each DOCUMENT node being built began: the node
    /// open at that moment (0, a tree's own document node, for a temporary
    /// tree; the enclosing element for an xsl:copy of a document node,
    /// whose content is written in place). An attribute or namespace node
    /// added while that same node is open is in the document node's content
    /// — XTDE0420 (XSLT 3.0 §5.7.1), as the engine's
    /// REFUSE-DOCUMENT-CONTENT-NODE raises it. `start_document` pushes a
    /// level no index matches, so an outer boundary never reaches into a
    /// document node built as a sequence item.
    document_levels: Vec<usize>,
    /// A quota's refusal of this build's growth (cl plan-0469, decisions
    /// 751 and 752): each node and text is asked for and the deadline read
    /// in the name of the builtin running, or of a node constructor
    /// ([`CONSTRUCT`]); once one is refused nothing more is built, and the
    /// refusal is reported before any other error (`check`, `refusal`,
    /// `finish_items`).
    refused: Option<XdmError>,
    /// The text node adjacent text is being merged into, and its text so
    /// far (cl plan-0600): appended to in place, and written to the node
    /// when anything else is built — rather than the node's whole text
    /// copied at every append, which made N appends to one text node cost
    /// N²/2 bytes (XT-Speedo's regex-tokenize1-1: 22 GB).
    pending: Option<(usize, String)>,
    /// The text written now has its output escaping disabled (XSLT 3.0
    /// §26.2; cl plan-0628): its characters carry the disable-escaping
    /// property in the document ([`Document::escaping_disabled`]) — in
    /// FINAL output state only, as §26.2 says (`if an xsl:value-of or
    /// xsl:text instruction [is] evaluated when temporary output state is
    /// in effect, the request to disable output escaping is ignored').
    disable_escaping: bool,
    /// What stands between the items of the document being built (the
    /// serialization parameter item-separator, Serialization 3.1 §2 Sequence
    /// Normalization), in place of the single space between atomic values.
    separator: Option<Rc<str>>,
    /// An item of it has been begun; and how many items are being written now.
    items_begun: bool,
    in_item: usize,
    /// The open elements whose start tags a [`crate::serialize::Writer`] has
    /// written ([`Builder::drain`]): their content has begun, though the
    /// tree holds none of it.
    drained: usize,
}

/// XSLT 3.0 §26's default output method for a result tree: html when its
/// first element is `html' in no namespace (any case) with no text before it,
/// xhtml for `html' in the XHTML namespace, else xml.
pub fn default_method(doc: &Document) -> &'static str {
    first_content(doc).unwrap_or("xml")
}

/// [`default_method`], None while neither the first element nor a text
/// before it is there to say.
fn first_content(doc: &Document) -> Option<&'static str> {
    for c in doc.root_ref().children() {
        match c.kind() {
            NodeKind::Text if !c.string_value().trim().is_empty() => return Some("xml"),
            NodeKind::Element => {
                let q = c.name().expect("named");
                return Some(match q.namespace.as_deref() {
                    None if q.local.eq_ignore_ascii_case("html") => "html",
                    Some("http://www.w3.org/1999/xhtml") if &*q.local == "html" => "xhtml",
                    _ => "xml",
                });
            }
            _ => {}
        }
    }
    None
}

/// What a build is named when no builtin is running: an XQuery node
/// constructor's.
pub const CONSTRUCT: &str = "a node constructor";

/// A node record's bytes, beside its text's, as a build asks for them.
const NODE: usize = std::mem::size_of::<NodeData>() + std::mem::size_of::<usize>();

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    pub fn new() -> Self {
        Builder {
            doc: Document::with_root(),
            open: vec![0],
            sequence_mode: false,
            top_items: Vec::new(),
            last_atomic: false,
            sealed: false,
            saved: Vec::new(),
            error: None,
            temporary: false,
            document_levels: Vec::new(),
            refused: None,
            pending: None,
            disable_escaping: false,
            separator: None,
            items_begun: false,
            in_item: 0,
            drained: 0,
        }
    }

    /// The items written to the document node have S between them
    /// (Serialization 3.1 §2); None: the single space between atomic values.
    pub fn set_item_separator(&mut self, s: Option<&str>) -> &mut Self {
        self.separator = s.map(Rc::from);
        self
    }

    /// An item is begun, all that is written until `end_item` its own: the
    /// separator stands before it, where another was.
    pub fn begin_item(&mut self) -> &mut Self {
        if self.in_item == 0 && self.parent() == 0 && !self.sequence_mode && self.saved.is_empty() {
            if let Some(s) = self.separator.clone().filter(|_| std::mem::replace(&mut self.items_begun, true)) {
                self.in_item = 1;
                self.text(&s);
                self.in_item = 0;
            }
        }
        self.in_item += 1;
        self
    }

    /// The item `begin_item` began has ended.
    pub fn end_item(&mut self) -> &mut Self {
        self.in_item -= 1;
        self
    }

    /// Is what is written now an item by itself, and separated?
    fn separates(&self) -> bool {
        self.separator.is_some() && self.in_item == 0 && self.parent() == 0 && !self.sequence_mode && self.saved.is_empty()
    }

    /// Text written from now on has its output escaping disabled (ON), or
    /// not (cl plan-0628; [`Builder::text`]).
    pub fn set_disable_escaping(&mut self, on: bool) -> &mut Self {
        self.disable_escaping = on;
        self
    }

    /// Is text written now marked ([`Builder::set_disable_escaping`])?
    pub fn disables_escaping(&self) -> bool {
        self.disable_escaping
    }

    /// BYTES more asked for, and the deadline read; false, and nothing to
    /// be built, once a quota has refused this build.
    fn grow(&mut self, bytes: usize) -> bool {
        if self.refused.is_some() {
            return false;
        }
        // the deadline counted by the bytes copied as well as the node
        match crate::metered::ask_running(bytes, CONSTRUCT).and_then(|()| crate::metered::due_running(1 + bytes / 256, CONSTRUCT)) {
            Ok(()) => true,
            Err(e) => {
                self.refused = Some(e);
                false
            }
        }
    }

    /// The merged text [`Builder::text`] holds, written to its node.
    fn flush_text(&mut self) {
        if let Some((node, text)) = self.pending.take() {
            self.doc.nodes[node].value = Some(Rc::from(text.as_str()));
        }
    }

    /// The quota's refusal of this build, if one refused it (a caller that
    /// does not `check` the build's other errors still reports it).
    pub fn refusal(&self) -> XdmResult<()> {
        match &self.refused {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }

    /// A document node's content begins here (see `document_levels`).
    pub fn begin_document_content(&mut self) -> &mut Self {
        // an atomic value within the document node is not adjacent to one without
        self.last_atomic = false;
        let open = self.parent();
        self.document_levels.push(open);
        self.begin_item()
    }

    /// The content `begin_document_content` began has ended.
    pub fn end_document_content(&mut self) -> &mut Self {
        self.last_atomic = false;
        self.document_levels.pop();
        self.end_item()
    }

    /// Is an attribute or namespace node added now in a document node's own
    /// content? Records XTDE0420 as the build's error when it is.
    fn refuse_document_content(&mut self, what: &str, name: &str) -> bool {
        let at_level = self.document_levels.last() == Some(&self.parent());
        if at_level && self.error.is_none() {
            self.error = Some(XdmError::new(
                "XTDE0420",
                format!("{what} `{name}` in the content of a document node (XSLT 3.0 §5.7.1)"),
            ));
        }
        at_level
    }

    fn parent(&self) -> usize {
        *self.open.last().expect("an open node")
    }

    /// The result tree this builds is complete: what an xsl:result-document
    /// wrote to the principal result is the whole of it, and a node written
    /// beside it is a second result at its URI (XSLT 3.0 §25.1, XTDE1490).
    pub fn seal(&mut self) -> &mut Self {
        self.sealed = true;
        self
    }

    fn refuse_sealed(&mut self) {
        if self.sealed && self.error.is_none() && self.parent() == 0 && self.saved.is_empty() {
            self.error = Some(XdmError::new("XTDE1490", "the principal result is written to beside an xsl:result-document that wrote it: two results at one URI"));
        }
    }

    fn push_child(&mut self, mut data: NodeData) -> usize {
        self.refuse_sealed();
        if self.separates() {
            self.begin_item();
            self.end_item();
        }
        self.flush_text();
        self.last_atomic = false;
        // and the node records' vector, when it is about to double
        let doubling = if self.doc.nodes.len() == self.doc.nodes.capacity() { self.doc.nodes.capacity().max(4) * std::mem::size_of::<NodeData>() } else { 0 };
        if !self.grow(NODE + doubling + data.value.as_deref().map_or(0, str::len)) {
            return 0;
        }
        let parent = self.parent();
        let index = self.doc.nodes.len();
        // A node made at a SEQUENCE's top level is PARENTLESS (XSLT 3.0
        // §9.3: `<xsl:variable as="element()"><e/>` binds an element with
        // no document node above it — `$e/..` is empty, and key() over it
        // is XTDE1270, error-1270b/c). It lives in the builder's arena
        // document but is no child of its root.
        if self.sequence_mode && parent == 0 {
            data.parent = None;
            self.doc.nodes.push(data);
            self.top_items.push(TopItem::Built(index));
        } else {
            data.parent = Some(parent);
            self.doc.nodes.push(data);
            self.doc.nodes[parent].children.push(index);
        }
        index
    }

    /// True where an item written now is an ITEM of the sequence under
    /// construction rather than content of a node.
    pub fn at_sequence_top(&self) -> bool {
        self.sequence_mode && self.parent() == 0
    }

    /// An atomic value in content: at a sequence's top level it stays an
    /// atomic item; anywhere else it becomes text, joined to an adjacent
    /// atomic by one space (XSLT 3.0 §5.7.1).
    pub fn atomic(&mut self, value: &AtomicValue) -> &mut Self {
        if self.at_sequence_top() {
            self.top_items.push(TopItem::Atomic(value.clone()));
            return self;
        }
        if self.separates() {
            self.begin_item();
            self.text(&value.string_value());
            self.end_item();
            return self;
        }
        let text = if self.last_atomic {
            format!(" {}", value.string_value())
        } else {
            value.string_value().to_string()
        };
        self.text(&text);
        self.last_atomic = true;
        self
    }

    /// Begin a NEW DOCUMENT NODE as an item of the sequence under
    /// construction: everything written until `end_document` goes into a
    /// tree of its own. Only at a sequence's top level — elsewhere a
    /// document node's copy is its children, written in place — so the
    /// answer says whether one was begun.
    pub fn start_document(&mut self) -> bool {
        if !self.at_sequence_top() {
            return false;
        }
        self.flush_text();
        let doc = std::mem::replace(&mut self.doc, Document::with_root());
        let open = std::mem::replace(&mut self.open, vec![0]);
        self.saved.push((doc, open, self.sequence_mode, self.last_atomic));
        self.document_levels.push(usize::MAX);
        self.sequence_mode = false;
        self.last_atomic = false;
        true
    }

    /// [`Builder::start_document`] for a copy of the document node OF, whose
    /// unparsed entities it keeps (XSLT 3.0 §11.9.1).
    pub fn start_document_of(&mut self, of: crate::tree::NodeRef<'_>) -> bool {
        let opened = self.start_document();
        if opened {
            self.doc.unparsed = of.document().unparsed.clone();
        }
        opened
    }

    /// Finish the document `start_document` began; it becomes the
    /// sequence's next item.
    pub fn end_document(&mut self) -> &mut Self {
        self.flush_text();
        if let Some((doc, open, sequence_mode, _)) = self.saved.pop() {
            self.document_levels.pop();
            let built = std::mem::replace(&mut self.doc, doc);
            self.open = open;
            self.sequence_mode = sequence_mode;
            self.last_atomic = false;
            self.top_items.push(TopItem::Document(Rc::new(built)));
        }
        self
    }

    /// An EXISTING node as an item of the sequence under construction —
    /// only at a sequence's top level (`at_sequence_top`); elsewhere a
    /// node in content is copied, which is the caller's business.
    /// A function item: kept as itself at a sequence's top level; anywhere
    /// else it is content a node cannot hold — XTDE0450 (XSLT 3.0 §5.7.1),
    /// raised when the builder is checked.
    pub fn function_item(&mut self, f: &Rc<crate::rt::FnItem<'_>>) -> &mut Self {
        if self.at_sequence_top() {
            self.last_atomic = false;
            // SAFETY: see TopItem::Function.
            let erased = unsafe {
                std::mem::transmute::<Rc<crate::rt::FnItem<'_>>, Rc<crate::rt::FnItem<'static>>>(f.clone())
            };
            self.top_items.push(TopItem::Function(erased));
        } else if self.error.is_none() {
            self.error = Some(XdmError::new("XTDE0450", "a function item cannot be added to the content of a node"));
        }
        self
    }

    /// A map or an array: kept as itself at a sequence's top level (see
    /// TopItem::Value); anywhere else XTDE0450 (XSLT 3.0 §5.7.1: a map in
    /// content; an array's members are the caller's to flatten).
    pub fn value_item(&mut self, item: &Item<'_>) -> &mut Self {
        if self.at_sequence_top() {
            self.last_atomic = false;
            // SAFETY: see TopItem::Function.
            let erased = unsafe { std::mem::transmute::<Item<'_>, Item<'static>>(item.clone()) };
            self.top_items.push(TopItem::Value(erased));
        } else if self.error.is_none() {
            self.error = Some(XdmError::new("XTDE0450", "a map cannot be added to the content of a node"));
        }
        self
    }

    pub fn existing_node(&mut self, node: NodeRef<'_>) -> &mut Self {
        debug_assert!(self.at_sequence_top());
        self.last_atomic = false;
        self.top_items.push(TopItem::Existing(node.document() as *const Document, node.document_order()));
        self
    }

    pub fn start_element(&mut self, name: QName) -> &mut Self {
        let mut data = NodeData::new(NodeKind::Element, None);
        data.name = Some(name);
        let index = self.push_child(data);
        self.open.push(index);
        self
    }

    /// Annotate the open element xs:anyType (cl plan-0573): an XQuery
    /// constructor's element under `construction preserve' (XQuery 3.1
    /// §3.9.1.1), or a preserving copy of one.
    pub fn mark_any_type(&mut self) -> &mut Self {
        if let Some(&i) = self.open.last() {
            if self.doc.nodes[i].kind == NodeKind::Element {
                self.doc.nodes[i].any_type = true;
            }
        }
        self
    }

    /// The open element's children are to inherit no namespace from it: XSLT
    /// 3.0 §5.7.1's [xsl:]inherit-namespaces="no". Each has an undeclaration
    /// of every prefix in scope on it that the child does not bind itself.
    pub fn not_inherited(&mut self) -> &mut Self {
        let e = self.parent();
        self.doc.nodes[e].no_inherit = e != 0;
        self
    }

    /// Declare a namespace on the open element: (prefix, uri); the
    /// default namespace has the empty prefix.
    pub fn namespace(&mut self, prefix: &str, uri: &str) -> &mut Self {
        // at a sequence's top level a namespace node is an item of its own,
        // parentless (the runtime XSLT compiler's xsl:namespace in a
        // variable with an `as', plan-0039)
        if self.at_sequence_top() {
            let mut data = NodeData::new(NodeKind::Namespace, None);
            data.name = (!prefix.is_empty()).then(|| QName::new(None, None, prefix));
            data.value = Some(Rc::from(uri));
            self.push_child(data);
            return self;
        }
        if self.refuse_document_content("a namespace node", prefix) {
            return self;
        }
        let element = self.parent();
        if self.content_started(element) {
            self.late("a namespace node", prefix);
            return self;
        }
        self.rename_if_own_prefix_taken(element, prefix, uri);
        self.doc.nodes[element]
            .namespace_decls
            .push((Rc::from(prefix), Rc::from(uri)));
        self
    }

    /// A namespace node PREFIX → URI arriving on ELEMENT whose OWN NAME
    /// carries PREFIX for another namespace: no namespace node holds that
    /// binding — only the name implies it — so this is not XTDE0430 (XSLT
    /// 3.0 §5.7.1: "two or more namespace nodes having the same name but
    /// different string values") but namespace fixup's to resolve, §5.7.3:
    /// "Namespace fixup may, if necessary to resolve conflicts, change the
    /// namespace prefix contained in the QName value that holds the name of
    /// an element or attribute node." The namespace node stands and the
    /// element takes the first PREFIX_n (n = 1, 2, …) its declarations bind
    /// to nothing or to its own URI — the engine's %PB-RENAME-OPEN-ELEMENT,
    /// the spelling attribute fixup uses (namespace-2614/2615,
    /// namespace-alias-1903; plan-0055 D1). The default namespace is not
    /// renamed (XTDE0440 is xsl:namespace's), nor is `xml`.
    fn rename_if_own_prefix_taken(&mut self, element: usize, prefix: &str, uri: &str) {
        let Some(name) = self.doc.nodes[element].name.clone() else { return };
        let (Some(own), Some(own_uri)) = (name.prefix.as_deref(), name.namespace.as_deref()) else { return };
        if prefix.is_empty() || own != prefix || own_uri.is_empty() || own_uri == uri {
            return;
        }
        let decls = &self.doc.nodes[element].namespace_decls;
        let p = (1..)
            .map(|n| format!("{prefix}_{n}"))
            .find(|p| match decls.iter().find(|(dp, _)| **dp == **p) {
                None => true,
                Some((_, du)) => **du == *own_uri,
            })
            .expect("a free prefix");
        self.doc.nodes[element].name = Some(QName::new(Some(own_uri), Some(&p), &name.local));
    }

    /// An attribute on the open element; one of the SAME expanded name
    /// already there takes the new value in its place (the later wins —
    /// attribute-0803, sequence-0105). At the top level of a SEQUENCE the
    /// attribute is an item of its own (`<xsl:variable as="attribute()*">`
    /// over xsl:attribute), kept as a child of the builder's document so
    /// the sequence's items are its children, as for text.
    /// An attribute, xml:id one of type ID (XSLT 3.0 §11.1.2, xml:id 1.0 §4).
    pub fn attribute(&mut self, name: QName, value: &str) -> &mut Self {
        let id = &*name.local == "id" && name.namespace.as_deref() == Some("http://www.w3.org/XML/1998/namespace");
        self.attribute_of_type(name, value, id.then_some(crate::tree::AttrType::Id))
    }

    /// An attribute of the type its DTD declared (XDM 3.1 §6.3.2's is-id and
    /// is-idrefs), as a copy of a document that is the same document has it.
    pub(crate) fn attribute_of_type(&mut self, name: QName, value: &str, ty: Option<crate::tree::AttrType>) -> &mut Self {
        self.last_atomic = false;
        if !self.grow(NODE + value.len()) {
            return self;
        }
        if self.refuse_document_content("an attribute", &name.local.to_string()) {
            return self;
        }
        let element = self.parent();
        if self.content_started(element) {
            let local = name.local.to_string();
            self.late("an attribute", &local);
            return self;
        }
        if self.sequence_mode && element == 0 {
            let mut data = NodeData::new(NodeKind::Attribute, None);
            data.name = Some(name);
            data.value = Some(Rc::from(value));
            data.attr_type = ty;
            self.push_child(data);
            return self;
        }
        let existing = self.doc.nodes[element].attributes.iter().copied().find(|&a| {
            self.doc.nodes[a].name.as_ref().map(|n| n.same_expanded(&name)).unwrap_or(false)
        });
        if let Some(a) = existing {
            self.doc.nodes[a].value = Some(Rc::from(value));
            return self;
        }
        let mut data = NodeData::new(NodeKind::Attribute, Some(element));
        data.name = Some(name);
        data.value = Some(Rc::from(value));
        data.attr_type = ty;
        let index = self.doc.nodes.len();
        self.doc.nodes.push(data);
        self.doc.nodes[element].attributes.push(index);
        self
    }

    /// The element open now — its name and the namespaces declared on it —
    /// or None at a document's or a sequence's top level, where there is
    /// no element for a namespace node to join (xsl:namespace asks).
    pub fn open_element(&self) -> Option<(&QName, &[(Rc<str>, Rc<str>)])> {
        let element = self.parent();
        if element == 0 {
            return None;
        }
        let data = &self.doc.nodes[element];
        data.name.as_ref().map(|name| (name, data.namespace_decls.as_slice()))
    }

    /// Has ELEMENT — the open one — received a child already? Zero-length
    /// text never becomes one (`text` drops it), which is XSLT 3.0
    /// §5.7.1's order: removed before the XTDE0410 check. The document
    /// node and a sequence's top level are not elements.
    fn content_started(&self, element: usize) -> bool {
        self.open.iter().position(|o| *o == element).is_some_and(|i| i > 0 && i <= self.drained) || element != 0 && !self.doc.nodes[element].children.is_empty()
    }

    fn late(&mut self, what: &str, name: &str) {
        if self.error.is_none() {
            self.error = Some(XdmError::new(
                "XTDE0410",
                format!("{what} `{name}` is added to an element after its content has begun"),
            ));
        }
    }

    /// The base URI of the document being built: a temporary tree's is its
    /// variable-binding element's (XSLT 3.0 §9.10), which the printer knows.
    pub fn set_base_uri(&mut self, uri: &str) -> &mut Self {
        self.doc.base_uri = Some(uri.to_string());
        self
    }

    /// Set the output state (see `temporary`).
    pub fn set_temporary(&mut self, temporary: bool) -> &mut Self {
        self.temporary = temporary;
        self
    }

    /// Is this builder in temporary output state?
    pub fn is_temporary(&self) -> bool {
        self.temporary
    }

    /// The first content-construction error this build met, if any.
    pub fn check(&self) -> XdmResult<()> {
        self.refusal()?;
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }

    /// Construct a SEQUENCE rather than a tree: see `sequence_mode`.
    pub fn set_sequence_mode(&mut self, on: bool) -> &mut Self {
        self.sequence_mode = on;
        self
    }

    pub fn text(&mut self, text: &str) -> &mut Self {
        self.last_atomic = false;
        let parent = self.parent();
        let top_level_item = self.sequence_mode && parent == 0;
        if text.is_empty() && !top_level_item {
            return self;
        }
        self.refuse_sealed();
        if self.separates() {
            self.begin_item();
            self.text(text);
            return self.end_item();
        }
        // its characters' disable-escaping property: (node, start, end)
        // in the node's text, merged or not
        let marked = self.disable_escaping && !self.temporary && !text.is_empty();
        if top_level_item {
            let mut data = NodeData::new(NodeKind::Text, None);
            data.value = Some(Rc::from(text));
            let index = self.push_child(data);
            if marked && index != 0 {
                self.doc.escaping_disabled.push((index, 0, text.len()));
            }
            return self;
        }
        // Merge with a preceding text sibling: into the text held for it
        // (`pending'), asked for as the whole merged text, as when it was
        // copied at each append.
        if let Some(&last) = self.doc.nodes[parent].children.last() {
            if self.doc.nodes[last].kind == NodeKind::Text {
                let held = match &self.pending {
                    Some((node, merged)) if *node == last => merged.len(),
                    _ => self.doc.nodes[last].value.as_deref().map_or(0, str::len),
                };
                if !self.grow(held + text.len()) {
                    return self;
                }
                match &mut self.pending {
                    Some((node, merged)) if *node == last => merged.push_str(text),
                    _ => {
                        self.flush_text();
                        let mut merged = String::from(self.doc.nodes[last].value.as_deref().unwrap_or(""));
                        merged.push_str(text);
                        self.pending = Some((last, merged));
                    }
                }
                if marked {
                    self.doc.escaping_disabled.push((last, held, held + text.len()));
                }
                return self;
            }
        }
        let mut data = NodeData::new(NodeKind::Text, None);
        data.value = Some(Rc::from(text));
        let index = self.push_child(data);
        if marked && index != 0 {
            self.doc.escaping_disabled.push((index, 0, text.len()));
        }
        self
    }

    pub fn comment(&mut self, text: &str) -> &mut Self {
        let mut data = NodeData::new(NodeKind::Comment, None);
        data.value = Some(Rc::from(text));
        self.push_child(data);
        self
    }

    pub fn processing_instruction(&mut self, target: &str, data_text: &str) -> &mut Self {
        let mut data = NodeData::new(NodeKind::ProcessingInstruction, None);
        data.name = Some(QName::new(None, None, target));
        data.value = Some(Rc::from(data_text));
        self.push_child(data);
        self
    }

    pub fn end_element(&mut self) -> &mut Self {
        self.flush_text();
        self.last_atomic = false;
        if self.open.len() > 1 {
            let element = self.parent();
            self.fixup_attribute_namespaces(element);
            self.open.pop();
            self.drained = self.drained.min(self.open.len() - 1);
        }
        self
    }

    /// Namespace fixup (XSLT 3.0 §5.7.3) for the attributes of ELEMENT,
    /// now complete — the engine's %PB-FIXUP-ATTRIBUTE-NAMESPACES, rule for
    /// rule. Each prefixed attribute in a namespace, in order, keeps its
    /// prefix unless ELEMENT binds that prefix to a DIFFERENT namespace (by
    /// its own name, or a namespace declaration — xsl:namespace, a copy, or
    /// an earlier attribute's fixup), and otherwise takes the first
    /// PREFIX_n (n = 1, 2, …) that is free or already bound to its URI; the
    /// binding becomes one of ELEMENT's namespace declarations. At the END
    /// because a namespace node takes precedence over a binding an
    /// attribute's name only implies (SaxonJ-HE 13.0, probe p45 n02). Until
    /// step 43 the serializer dropped the second binding of a conflicting
    /// prefix, and the attribute silently took the element's namespace
    /// (p44 s04).
    fn fixup_attribute_namespaces(&mut self, element: usize) {
        if element == 0 || self.doc.nodes[element].kind != NodeKind::Element {
            return;
        }
        self.fixup_attributes(element);
        let parent = self.doc.nodes[element].parent.filter(|p| self.doc.nodes[*p].no_inherit);
        for (p, u) in parent.map(|p| self.doc.node_ref(p).in_scope_namespaces()).unwrap_or_default() {
            if !u.is_empty() && &*p != "xml" && self.bound_on(element, &p).is_none() && !(p.is_empty() && self.doc.nodes[element].name.as_ref().is_some_and(|n| n.prefix.as_deref().unwrap_or("").is_empty())) {
                self.doc.nodes[element].namespace_decls.push((p, Rc::from("")));
            }
        }
    }

    fn fixup_attributes(&mut self, element: usize) {
        let attributes = self.doc.nodes[element].attributes.clone();
        for a in attributes {
            let Some(name) = self.doc.nodes[a].name.clone() else { continue };
            let (Some(prefix), Some(uri)) = (name.prefix.clone(), name.namespace.clone()) else { continue };
            if prefix.is_empty() || uri.is_empty() || &*prefix == "xml" {
                continue;
            }
            let bound = self.bound_on(element, &prefix);
            if bound.as_deref() == Some(&*uri) {
                continue;
            }
            let p: Rc<str> = if bound.is_none() {
                prefix.clone()
            } else {
                (1..)
                    .map(|n| Rc::<str>::from(format!("{prefix}_{n}")))
                    .find(|p| match self.bound_on(element, p) {
                        None => true,
                        Some(u) => u == uri,
                    })
                    .expect("a free prefix")
            };
            if self.bound_on(element, &p).as_deref() != Some(&*uri) {
                self.doc.nodes[element].namespace_decls.push((p.clone(), uri.clone()));
            }
            if p != prefix {
                self.doc.nodes[a].name = Some(QName::new(Some(&uri), Some(&p), &name.local));
            }
        }
    }

    /// The namespace ELEMENT itself binds PREFIX to — by its own name or a
    /// declaration on it (the first, as the engine's ASSOC finds it) — or
    /// None. Inherited bindings are not asked: an element may re-bind.
    fn bound_on(&self, element: usize, prefix: &str) -> Option<Rc<str>> {
        let data = &self.doc.nodes[element];
        if let Some(n) = &data.name {
            if n.prefix.as_deref() == Some(prefix) {
                if let Some(u) = n.namespace.as_ref().filter(|u| !u.is_empty()) {
                    return Some(u.clone());
                }
            }
        }
        data.namespace_decls.iter().find(|(p, _)| &**p == prefix).map(|(_, u)| u.clone())
    }

    /// Has anything been made, a sequence's own items too?
    pub fn has_written(&self) -> bool {
        !self.is_empty() || !self.top_items.is_empty()
    }

    /// Has nothing been made?
    pub fn is_empty(&self) -> bool {
        self.doc.nodes[0].children.is_empty() && self.open.len() == 1
    }

    /// The output method the result chooses by default, once its first
    /// element or text has been made ([`default_method`]).
    pub fn first_content(&self) -> Option<&'static str> {
        first_content(&self.doc)
    }

    /// What is finished of the result, written to W and let go (cl
    /// plan-0699; W the serializer's Writer, an event sink's
    /// [`crate::events::Events`], or both, cl plan-0730): the children of each open node but the one open in it, and
    /// the start tag of each open element that has content. A text node at
    /// the innermost one's end stays: text written next is its. The tree then
    /// holds the open elements alone, so a result written as it is made takes
    /// the memory of its depth. Nothing is written while a sequence, or a
    /// tree of its own, is being built, nor once the build has refused
    /// anything ([`Builder::check`]).
    pub fn drain<W: crate::events::Drain + ?Sized>(&mut self, w: &mut W) {
        if self.sequence_mode || !self.saved.is_empty() || self.error.is_some() || self.refused.is_some() {
            return;
        }
        // The elements that ended since the last drain: the outermost is its
        // parent's first child, all before it being written, and each holds
        // the next one so.
        if w.depth() > self.drained {
            let parent = self.open[self.drained];
            let first = self.doc.nodes[parent].children.remove(0);
            self.finish_ended(first, w);
        }
        let held = self.pending.as_ref().map(|(n, _)| *n);
        for level in 0..self.open.len() {
            let node = self.open[level];
            let next = self.open.get(level + 1).copied();
            let children = std::mem::take(&mut self.doc.nodes[node].children);
            if level > w.depth() {
                // its start tag is not written: nothing was in it when its
                // parent was looked at
                self.doc.nodes[node].children = children;
                break;
            }
            let mut kept = Vec::new();
            for c in children {
                if Some(c) == next {
                    kept.push(c);
                } else if next.is_none() && (Some(c) == held || self.doc.nodes[c].kind == NodeKind::Text) {
                    // the innermost node's last text: text before anything
                    // else has been merged into one node
                    kept.push(c);
                } else {
                    for k in kept.drain(..) {
                        w.whole(self.doc.node_ref(k));
                    }
                    w.whole(self.doc.node_ref(c));
                }
            }
            if let Some(n) = next {
                if w.depth() == level {
                    if self.doc.nodes[n].children.is_empty() {
                        self.doc.nodes[node].children = kept;
                        break;
                    }
                    // it can be given no attribute now
                    self.fixup_attribute_namespaces(n);
                    w.start(self.doc.node_ref(n));
                }
            }
            self.doc.nodes[node].children = kept;
        }
        self.drained = w.depth();
        self.compact();
    }

    /// What is left of the ended elements from ELEMENT in, and their end tags.
    fn finish_ended<W: crate::events::Drain + ?Sized>(&self, element: usize, w: &mut W) {
        let mut ended = vec![element];
        while ended.len() < w.depth() - self.drained {
            ended.push(self.doc.nodes[ended[ended.len() - 1]].children[0]);
        }
        for (i, e) in ended.iter().enumerate().rev() {
            // the first child of each but the innermost is the ended one in it
            for c in self.doc.nodes[*e].children.iter().skip((i + 1 < ended.len()) as usize) {
                w.whole(self.doc.node_ref(*c));
            }
            w.end();
        }
    }

    /// The result ended: everything left is written.
    pub fn drain_all<W: crate::events::Drain + ?Sized>(mut self, w: &mut W) -> XdmResult<()> {
        self.check()?;
        self.flush_text();
        self.drain(w);
        let rest = std::mem::take(&mut self.doc.nodes[0].children);
        for c in rest {
            w.whole(self.doc.node_ref(c));
        }
        Ok(())
    }

    /// The tree without the nodes nothing reaches.
    fn compact(&mut self) {
        if self.doc.nodes.len() < 64 {
            return;
        }
        let old = std::mem::take(&mut self.doc.nodes);
        let mut place: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        let mut keep = Vec::new();
        let mut walk = vec![0];
        while let Some(i) = walk.pop() {
            keep.push(i);
            walk.extend(&old[i].attributes);
            walk.extend(&old[i].children);
        }
        // in the order they were made, the document's
        keep.sort_unstable();
        for (new, i) in keep.iter().enumerate() {
            place.insert(*i, new);
        }
        let mut old: Vec<Option<NodeData>> = old.into_iter().map(Some).collect();
        for i in keep {
            let mut d = old[i].take().expect("each once");
            d.parent = d.parent.map(|p| place[&p]);
            d.children.iter_mut().chain(d.attributes.iter_mut()).for_each(|c| *c = place[c]);
            self.doc.nodes.push(d);
        }
        self.open.iter_mut().for_each(|o| *o = place[o]);
        self.document_levels.iter_mut().filter(|l| **l != usize::MAX).for_each(|l| *l = place[l]);
        self.doc.escaping_disabled.retain_mut(|(n, ..)| place.get(n).map(|p| *n = *p).is_some());
        if let Some((n, _)) = &mut self.pending {
            *n = place[n];
        }
    }

    /// The finished document; every open element is closed.
    pub fn finish(mut self) -> Rc<Document> {
        self.flush_text();
        Rc::new(self.doc)
    }

    /// The finished SEQUENCE (built in `sequence_mode`): its items in
    /// order — the nodes built here, living in ARENA; the existing nodes,
    /// found again by their document among ARENA's trees and SOURCE; the
    /// atomic values. A node whose document is neither is refused rather
    /// than guessed at.
    pub fn finish_items<'d>(mut self, arena: &'d TreeArena, source: Option<&'d Document>) -> XdmResult<Seq<'d>> {
        self.flush_text();
        self.check()?;
        let Builder { doc, top_items, .. } = self;
        let built = arena.alloc(Rc::new(doc));
        let mut items: Seq<'d> = Vec::with_capacity(top_items.len());
        for item in top_items {
            items.push(match item {
                TopItem::Built(index) => Item::Node(built.node_ref(index)),
                TopItem::Atomic(value) => Item::Atomic(value),
                // SAFETY: the item was built from a Seq over documents this
                // transform holds, all of which live as long as ARENA.
                TopItem::Function(f) => Item::Function(unsafe {
                    std::mem::transmute::<Rc<crate::rt::FnItem<'static>>, Rc<crate::rt::FnItem<'d>>>(f)
                }),
                TopItem::Document(d) => Item::Node(arena.alloc(d).root_ref()),
                // SAFETY: as for TopItem::Function.
                TopItem::Value(v) => unsafe { std::mem::transmute::<Item<'static>, Item<'d>>(v) },
                TopItem::Existing(ptr, index) => {
                    let home = match source {
                        Some(s) if std::ptr::eq(s, ptr) => Some(s),
                        _ => arena.find(ptr),
                    };
                    match home {
                        Some(d) => Item::Node(d.node_ref(index)),
                        None => {
                            return Err(XdmError::new(
                                "XDMK0001", // kernel-internal: not a spec code
                                "a node in a constructed sequence belongs to no document this transform holds",
                            ))
                        }
                    }
                }
            });
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_merges_text() {
        let mut b = Builder::new();
        b.start_element(QName::new(None, None, "a"))
            .attribute(QName::new(None, None, "x"), "1")
            .text("he")
            .text("llo")
            .start_element(QName::new(None, None, "b"))
            .end_element()
            .end_element();
        let doc = b.finish();
        let a = &doc.root().children()[0];
        let kids = a.children();
        assert_eq!(kids.len(), 2);
        assert_eq!(kids[0].value(), Some("hello"));
        assert_eq!(a.attributes()[0].value(), Some("1"));
    }
}
