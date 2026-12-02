//! The instances' nodes: one mutable store per form, and its MIRRORS.
//!
//! XForms writes its instances (setvalue, insert, delete, reset); xdm's
//! documents are immutable arenas that xpath-ir evaluates over. So the
//! instance data lives here, each node a [`NodeId`] that never changes
//! while the node lives (the oracle's node identity: `eq` on a DOM node),
//! and every document a store root has is MIRRORED into an
//! [`xdm::Document`] the first time an evaluation needs it after a change.
//! A mirror maps its node indices to the store's ids both ways, so a node
//! an evaluation returns is the store's node again.
//!
//! The store also reads the IR and the source form: those are xdm
//! documents parsed once, never written, read through [`XNode`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use xdm::tree::{NodeKind, QName};
use xdm::{Document, NodeRef};

/// A node of the store: stable for its life.
pub type NodeId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    Element,
    Attribute,
    Text,
    Comment,
    Pi,
}

#[derive(Clone, Debug)]
pub struct Name {
    pub uri: String,
    pub prefix: String,
    pub local: String,
}

#[derive(Clone, Debug)]
struct Data {
    kind: Kind,
    name: Option<Name>,
    value: String,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    attributes: Vec<NodeId>,
    ns: Vec<(String, String)>,
}

/// One mirror: a store document as an xdm document, and the maps.
pub struct Mirror {
    pub doc: Rc<Document>,
    pub to_id: Vec<Option<NodeId>>,
    pub to_index: HashMap<NodeId, usize>,
}

#[derive(Default)]
pub struct Store {
    nodes: RefCell<Vec<Data>>,
    mirrors: RefCell<HashMap<NodeId, Rc<Mirror>>>,
}

impl Store {
    fn add(&self, d: Data) -> NodeId {
        let mut n = self.nodes.borrow_mut();
        n.push(d);
        n.len() - 1
    }

    fn data(&self, n: NodeId) -> std::cell::Ref<'_, Data> {
        std::cell::Ref::map(self.nodes.borrow(), |v| &v[n])
    }

    fn touch(&self, n: NodeId) {
        let root = self.root(n);
        self.mirrors.borrow_mut().remove(&root);
    }

    pub fn kind(&self, n: NodeId) -> Kind {
        self.data(n).kind
    }

    pub fn name(&self, n: NodeId) -> Option<Name> {
        self.data(n).name.clone()
    }

    pub fn local_name(&self, n: NodeId) -> String {
        self.data(n).name.as_ref().map(|q| q.local.clone()).unwrap_or_default()
    }

    pub fn namespace_uri(&self, n: NodeId) -> String {
        self.data(n).name.as_ref().map(|q| q.uri.clone()).unwrap_or_default()
    }

    pub fn parent(&self, n: NodeId) -> Option<NodeId> {
        self.data(n).parent
    }

    pub fn children(&self, n: NodeId) -> Vec<NodeId> {
        self.data(n).children.clone()
    }

    pub fn attributes(&self, n: NodeId) -> Vec<NodeId> {
        self.data(n).attributes.clone()
    }

    pub fn element_children(&self, n: NodeId) -> Vec<NodeId> {
        self.children(n).into_iter().filter(|c| self.kind(*c) == Kind::Element).collect()
    }

    /// The topmost ancestor-or-self: a document node, or a detached node.
    pub fn root(&self, n: NodeId) -> NodeId {
        let mut x = n;
        while let Some(p) = self.parent(x) {
            x = p;
        }
        x
    }

    /// NODE's ancestor ELEMENTS, nearest first (NODE-ANCESTORS).
    pub fn ancestors(&self, n: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut p = self.parent(n);
        while let Some(x) = p {
            if self.kind(x) != Kind::Element {
                break;
            }
            out.push(x);
            p = self.parent(x);
        }
        out
    }

    pub fn document_element(&self, doc: NodeId) -> Option<NodeId> {
        self.children(doc).into_iter().find(|c| self.kind(*c) == Kind::Element)
    }

    pub fn string_value(&self, n: NodeId) -> String {
        let d = self.data(n);
        match d.kind {
            Kind::Document | Kind::Element => {
                let kids = d.children.clone();
                drop(d);
                let mut s = String::new();
                for c in kids {
                    match self.kind(c) {
                        Kind::Text => s.push_str(&self.data(c).value),
                        Kind::Element => s.push_str(&self.string_value(c)),
                        _ => {}
                    }
                }
                s
            }
            _ => d.value.clone(),
        }
    }

    /// The subtree's elements in document order (SUBTREE-ELEMENTS): a
    /// document's from its element.
    pub fn subtree_elements(&self, n: NodeId) -> Vec<NodeId> {
        let top = if self.kind(n) == Kind::Document { self.document_element(n) } else { Some(n) };
        let mut out = Vec::new();
        fn walk(s: &Store, e: NodeId, out: &mut Vec<NodeId>) {
            out.push(e);
            for c in s.element_children(e) {
                walk(s, c, out);
            }
        }
        if let Some(t) = top {
            walk(self, t, &mut out);
        }
        out
    }

    // ------------------------------------------------------------ building

    pub fn new_document(&self) -> NodeId {
        self.add(Data { kind: Kind::Document, name: None, value: String::new(), parent: None, children: Vec::new(), attributes: Vec::new(), ns: Vec::new() })
    }

    pub fn new_element(&self, uri: &str, prefix: &str, local: &str) -> NodeId {
        self.add(Data { kind: Kind::Element, name: Some(Name { uri: uri.into(), prefix: prefix.into(), local: local.into() }), value: String::new(), parent: None, children: Vec::new(), attributes: Vec::new(), ns: Vec::new() })
    }

    pub fn new_text(&self, s: &str) -> NodeId {
        self.add(Data { kind: Kind::Text, name: None, value: s.into(), parent: None, children: Vec::new(), attributes: Vec::new(), ns: Vec::new() })
    }

    pub fn append_child(&self, parent: NodeId, child: NodeId) {
        self.touch(parent);
        self.nodes.borrow_mut()[child].parent = Some(parent);
        self.nodes.borrow_mut()[parent].children.push(child);
    }

    /// An xdm node and its subtree copied into the store, detached; TOP
    /// also takes the namespaces in scope there (XForms 1.1 §3.3.2's
    /// "including namespaces inherited from the enveloping ancestors").
    pub fn copy_from_xdm(&self, n: NodeRef<'_>, top: bool) -> NodeId {
        let id = match n.kind() {
            NodeKind::Element => {
                let q = n.name().expect("an element's name");
                let e = self.new_element(q.namespace.as_deref().unwrap_or(""), q.prefix.as_deref().unwrap_or(""), &q.local);
                let ns: Vec<(String, String)> = if top {
                    n.in_scope_namespaces().iter().map(|(p, u)| (p.to_string(), u.to_string())).filter(|(p, _)| p != "xml").collect()
                } else {
                    n.namespace_declarations().iter().map(|(p, u)| (p.to_string(), u.to_string())).collect()
                };
                self.nodes.borrow_mut()[e].ns = ns;
                for a in n.attributes() {
                    let q = a.name().expect("an attribute's name");
                    let at = self.add(Data {
                        kind: Kind::Attribute,
                        name: Some(Name { uri: q.namespace.as_deref().unwrap_or("").into(), prefix: q.prefix.as_deref().unwrap_or("").into(), local: q.local.to_string() }),
                        value: a.string_value(),
                        parent: Some(e),
                        children: Vec::new(),
                        attributes: Vec::new(),
                        ns: Vec::new(),
                    });
                    self.nodes.borrow_mut()[e].attributes.push(at);
                }
                for c in n.children() {
                    let k = self.copy_from_xdm(c, false);
                    self.nodes.borrow_mut()[k].parent = Some(e);
                    self.nodes.borrow_mut()[e].children.push(k);
                }
                e
            }
            NodeKind::Text => self.new_text(&n.string_value()),
            NodeKind::Comment => self.add(Data { kind: Kind::Comment, name: None, value: n.string_value(), parent: None, children: Vec::new(), attributes: Vec::new(), ns: Vec::new() }),
            NodeKind::ProcessingInstruction => {
                let local = n.name().map(|q| q.local.to_string()).unwrap_or_default();
                self.add(Data { kind: Kind::Pi, name: Some(Name { uri: String::new(), prefix: String::new(), local }), value: n.string_value(), parent: None, children: Vec::new(), attributes: Vec::new(), ns: Vec::new() })
            }
            _ => self.new_text(""),
        };
        id
    }

    /// A deep copy of the store node N, detached (an insert's clone).
    pub fn deep_copy(&self, n: NodeId) -> NodeId {
        let d = self.data(n).clone();
        let id = self.add(Data { kind: d.kind, name: d.name.clone(), value: d.value.clone(), parent: None, children: Vec::new(), attributes: Vec::new(), ns: d.ns.clone() });
        for a in d.attributes {
            let c = self.deep_copy(a);
            self.nodes.borrow_mut()[c].parent = Some(id);
            self.nodes.borrow_mut()[id].attributes.push(c);
        }
        for k in d.children {
            let c = self.deep_copy(k);
            self.nodes.borrow_mut()[c].parent = Some(id);
            self.nodes.borrow_mut()[id].children.push(c);
        }
        id
    }

    /// A fresh document whose element is a deep copy of ELEMENT, with the
    /// namespaces in scope there (COPY-INTO-DOCUMENT).
    pub fn copy_into_document(&self, element: NodeId) -> NodeId {
        let scope = self.in_scope_namespaces(element);
        let doc = self.new_document();
        let e = self.deep_copy(element);
        self.nodes.borrow_mut()[e].ns = scope;
        self.append_child(doc, e);
        doc
    }

    pub fn in_scope_namespaces(&self, n: NodeId) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut chain = vec![n];
        chain.extend(self.ancestors(n));
        for e in chain.into_iter().rev() {
            for (p, u) in self.data(e).ns.clone() {
                out.retain(|(q, _)| *q != p);
                out.push((p, u));
            }
        }
        out
    }

    // ------------------------------------------------------------ writing

    /// Set an attribute's or a text node's value.
    pub fn set_value(&self, n: NodeId, value: &str) {
        self.touch(n);
        self.nodes.borrow_mut()[n].value = value.to_string();
    }

    /// Replace N's children with KIDS (each detached first).
    pub fn replace_children(&self, n: NodeId, kids: Vec<NodeId>) {
        self.touch(n);
        let old = std::mem::take(&mut self.nodes.borrow_mut()[n].children);
        for o in old {
            self.nodes.borrow_mut()[o].parent = None;
        }
        for k in &kids {
            self.nodes.borrow_mut()[*k].parent = Some(n);
        }
        self.nodes.borrow_mut()[n].children = kids;
    }

    /// Insert CHILD (detached) among PARENT's children at AT.
    pub fn insert_child(&self, parent: NodeId, at: usize, child: NodeId) {
        self.touch(parent);
        self.nodes.borrow_mut()[child].parent = Some(parent);
        self.nodes.borrow_mut()[parent].children.insert(at, child);
    }

    pub fn position_in_parent(&self, n: NodeId) -> Option<(NodeId, usize)> {
        let p = self.parent(n)?;
        let i = self.data(p).children.iter().position(|c| *c == n)?;
        Some((p, i))
    }

    /// Set or replace an attribute of ELEMENT; the attribute node.
    pub fn set_attribute(&self, element: NodeId, uri: &str, prefix: &str, local: &str, value: &str) -> NodeId {
        self.touch(element);
        let existing = self.attributes(element).into_iter().find(|a| {
            let d = self.data(*a);
            let q = d.name.as_ref().unwrap();
            q.local == local && q.uri == uri
        });
        if let Some(a) = existing {
            self.nodes.borrow_mut()[a].value = value.to_string();
            return a;
        }
        let at = self.add(Data { kind: Kind::Attribute, name: Some(Name { uri: uri.into(), prefix: prefix.into(), local: local.into() }), value: value.into(), parent: Some(element), children: Vec::new(), attributes: Vec::new(), ns: Vec::new() });
        self.nodes.borrow_mut()[element].attributes.push(at);
        at
    }

    /// Detach N from its parent (a delete): it lives on, parentless.
    pub fn detach(&self, n: NodeId) {
        if let Some(p) = self.parent(n) {
            self.touch(p);
            let mut v = self.nodes.borrow_mut();
            v[p].children.retain(|c| *c != n);
            v[p].attributes.retain(|c| *c != n);
            v[n].parent = None;
        }
    }

    // ------------------------------------------------------------ mirrors

    /// The xdm mirror of the document (or detached subtree) N lives in.
    pub fn mirror(&self, n: NodeId) -> Rc<Mirror> {
        let root = self.root(n);
        if let Some(m) = self.mirrors.borrow().get(&root) {
            return Rc::clone(m);
        }
        let m = Rc::new(self.build_mirror(root));
        self.mirrors.borrow_mut().insert(root, Rc::clone(&m));
        m
    }

    fn build_mirror(&self, root: NodeId) -> Mirror {
        let mut b = xdm::builder::Builder::new();
        let mut order: Vec<NodeId> = Vec::new();
        fn qn(n: &Name) -> QName {
            QName::new(if n.uri.is_empty() { None } else { Some(n.uri.as_str()) }, if n.prefix.is_empty() { None } else { Some(n.prefix.as_str()) }, &n.local)
        }
        fn emit(s: &Store, b: &mut xdm::builder::Builder, n: NodeId, order: &mut Vec<NodeId>) {
            let d = s.data(n).clone();
            match d.kind {
                Kind::Element => {
                    order.push(n);
                    b.start_element(qn(d.name.as_ref().unwrap()));
                    for (p, u) in &d.ns {
                        b.namespace(p, u);
                    }
                    for a in &d.attributes {
                        let ad = s.data(*a).clone();
                        order.push(*a);
                        b.attribute(qn(ad.name.as_ref().unwrap()), &ad.value);
                    }
                    for c in &d.children {
                        emit(s, b, *c, order);
                    }
                    b.end_element();
                }
                Kind::Text => {
                    if !d.value.is_empty() {
                        order.push(n);
                        b.text(&d.value);
                    }
                }
                Kind::Comment => {
                    order.push(n);
                    b.comment(&d.value);
                }
                Kind::Pi => {
                    order.push(n);
                    b.processing_instruction(&d.name.as_ref().unwrap().local, &d.value);
                }
                Kind::Document | Kind::Attribute => {}
            }
        }
        let doc_root = self.kind(root) == Kind::Document;
        if doc_root {
            for c in self.children(root) {
                emit(self, &mut b, c, &mut order);
            }
        } else {
            emit(self, &mut b, root, &mut order);
        }
        let doc = b.finish();
        // the same walk over the xdm document: element, its attributes,
        // its children — the order `order' was taken in
        let mut idx: Vec<usize> = Vec::new();
        fn walk(n: NodeRef<'_>, idx: &mut Vec<usize>) {
            match n.kind() {
                NodeKind::Element => {
                    idx.push(n.document_order());
                    for a in n.attributes() {
                        idx.push(a.document_order());
                    }
                    for c in n.children() {
                        walk(c, idx);
                    }
                }
                NodeKind::Text | NodeKind::Comment | NodeKind::ProcessingInstruction => idx.push(n.document_order()),
                _ => {}
            }
        }
        for c in doc.root_ref().children() {
            walk(c, &mut idx);
        }
        assert_eq!(idx.len(), order.len(), "a mirror's walk meets every node of its store document");
        let mut to_id = vec![None; doc.node_count()];
        let mut to_index = HashMap::new();
        if doc_root {
            to_id[0] = Some(root);
            to_index.insert(root, 0);
        }
        for (i, id) in idx.into_iter().zip(order) {
            to_id[i] = Some(id);
            to_index.insert(id, i);
        }
        Mirror { doc, to_id, to_index }
    }
}

// ------------------------------------------------------------ read-only XML

/// A node of a read-only xdm document (the IR, the source form) by index:
/// its identity is (document, index).
#[derive(Clone)]
pub struct XDoc {
    pub doc: Rc<Document>,
}

impl XDoc {
    pub fn parse(text: &str) -> Result<XDoc, String> {
        Document::parse(text).map(|doc| XDoc { doc }).map_err(|e| format!("[{}] {}", e.code, e.message))
    }

    pub fn node(&self, i: usize) -> NodeRef<'_> {
        self.doc.node_ref(i)
    }

    pub fn root_element(&self) -> Option<usize> {
        self.doc.root_ref().children().find(|c| c.kind() == NodeKind::Element).map(|c| c.document_order())
    }

    pub fn name(&self, i: usize) -> String {
        self.node(i).name().map(|q| q.local.to_string()).unwrap_or_default()
    }

    pub fn ns(&self, i: usize) -> String {
        self.node(i).name().and_then(|q| q.namespace.as_deref().map(str::to_string)).unwrap_or_default()
    }

    /// The attribute LOCAL in no namespace (ATTR).
    pub fn attr(&self, i: usize, local: &str) -> Option<String> {
        self.attr_ns(i, local, "")
    }

    pub fn attr_ns(&self, i: usize, local: &str, uri: &str) -> Option<String> {
        self.node(i).attributes().find(|a| a.name().is_some_and(|q| &*q.local == local && q.namespace.as_deref().unwrap_or("") == uri)).map(|a| a.string_value())
    }

    pub fn has(&self, i: usize, local: &str) -> bool {
        self.attr(i, local).is_some()
    }

    pub fn is(&self, i: usize, local: &str, value: &str) -> bool {
        self.attr(i, local).as_deref() == Some(value)
    }

    pub fn element_children(&self, i: usize) -> Vec<usize> {
        self.node(i).children().filter(|c| c.kind() == NodeKind::Element).map(|c| c.document_order()).collect()
    }

    pub fn named_children(&self, i: usize, local: &str) -> Vec<usize> {
        self.element_children(i).into_iter().filter(|c| self.name(*c) == local).collect()
    }

    pub fn parent(&self, i: usize) -> Option<usize> {
        self.node(i).parent().filter(|p| p.kind() == NodeKind::Element).map(|p| p.document_order())
    }

    pub fn ancestors(&self, i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut p = self.parent(i);
        while let Some(x) = p {
            out.push(x);
            p = self.parent(x);
        }
        out
    }

    /// Every element below I, in document order (IR-DESCENDANTS).
    pub fn descendants(&self, i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for c in self.element_children(i) {
            out.push(c);
            out.extend(self.descendants(c));
        }
        out
    }

    pub fn string_value(&self, i: usize) -> String {
        self.node(i).string_value()
    }
}
