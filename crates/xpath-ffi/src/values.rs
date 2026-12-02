//! Values across the boundary: the host's typed [`Item`]s to and from the
//! kernel's `Item<'d>`, nodes as handles, and the host function's door.
//!
//! A node handle names its tree and its place in it: a [`Document`] the
//! host parsed, or a tree an evaluation built (fn:analyze-string's result,
//! fn:parse-xml's, a constructed node), whose arena the handle keeps
//! alive ([`Trees`]). During an evaluation every tree an input node lives
//! in is registered in the dynamic context's `loaded` documents under its
//! [`Owner::key`] — which is how a node becomes a kernel node again with
//! the evaluation's lifetime, inside the evaluation as well as at its
//! edges, without lending anything past it.

use crate::kernel::{lock, Guard, Locked};
use crate::{Document, HostFunction, XPathError};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use xdm::arena::TreeArena;
use xdm::rt::{self, Item as K, Seq};
use xdm::tree::NodeKind as K2;
use xdm::{AtomicValue, NodeRef};
use xpath_ir::ctx::{Cx, Dyn};
use xpath_ir::plan::{Expr, Ext, InlineFn};
use xpath_ir::xqeval::UserFn;

/// One item of a result or an input.
#[derive(Clone, Debug, uniffi::Enum)]
pub enum Item {
    Boolean {
        value: bool,
    },
    /// xs:integer or a type derived from it, within 64 bits (a larger one
    /// is an [`Item::Atomic`] of its lexical form).
    Integer {
        value: i64,
        type_name: String,
    },
    /// xs:decimal, its canonical lexical form.
    Decimal {
        lexical: String,
    },
    Double {
        value: f64,
    },
    Float {
        value: f32,
    },
    /// xs:string or a type derived from it.
    String {
        value: String,
        type_name: String,
    },
    UntypedAtomic {
        value: String,
    },
    AnyUri {
        value: String,
    },
    QName {
        name: QName,
    },
    /// Any other atomic value: its type (`xs:date', `xs:duration' …) and
    /// its canonical lexical form; as an input, cast from the lexical form.
    Atomic {
        type_name: String,
        lexical: String,
    },
    Node {
        node: Arc<Node>,
    },
    Map {
        entries: Vec<MapEntry>,
    },
    Array {
        members: Vec<ItemSequence>,
    },
    /// A function item, by its name (none for an anonymous one) and arity:
    /// a result only.
    Function {
        name: Option<QName>,
        arity: u32,
    },
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct MapEntry {
    pub key: Item,
    pub value: Vec<Item>,
}

/// A sequence: an array member, a host function's argument.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ItemSequence {
    pub items: Vec<Item>,
}

/// An expanded name and the prefix it was written with.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct QName {
    pub namespace: Option<String>,
    pub prefix: Option<String>,
    pub local: String,
}

/// An external variable's binding, by name (`x`, `p:x` in the static
/// context's namespaces, or `Q{u}x`).
#[derive(Clone, Debug, uniffi::Record)]
pub struct Variable {
    pub name: String,
    pub value: Vec<Item>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NodeKind {
    Document,
    Element,
    Attribute,
    Text,
    Comment,
    ProcessingInstruction,
    Namespace,
}

/// The trees an evaluation built, kept as long as a node handle names one.
pub struct Trees {
    arena: Locked<Option<TreeArena>>,
}

impl Trees {
    pub(crate) fn new(g: &Guard) -> Trees {
        Trees { arena: Locked::new(Some(TreeArena::new()), g) }
    }

    pub(crate) fn arena<'a>(&'a self, g: &'a Guard) -> &'a TreeArena {
        self.arena.get(g).as_ref().expect("an arena is dropped only with its handle")
    }
}

impl Drop for Trees {
    fn drop(&mut self) {
        let g = lock();
        self.arena.get_mut(&g).take();
    }
}

/// Where a node's tree is held.
#[derive(Clone)]
pub enum Owner {
    Doc(Arc<Document>),
    /// A tree of an evaluation's arena, by its address there.
    Tree(Arc<Trees>, usize),
}

impl Owner {
    /// The name the evaluation's `loaded' documents hold the tree under.
    pub(crate) fn key(&self) -> String {
        match self {
            Owner::Doc(d) => format!("urn:x-xpath-ffi:document:{:x}", Arc::as_ptr(d) as usize),
            Owner::Tree(_, p) => format!("urn:x-xpath-ffi:tree:{p:x}"),
        }
    }

    pub(crate) fn document<'a>(&'a self, g: &'a Guard) -> &'a xdm::Document {
        match self {
            Owner::Doc(d) => d.rc(g),
            Owner::Tree(t, p) => t.arena(g).find(*p as *const xdm::Document).expect("a tree its arena holds"),
        }
    }

    fn same(&self, other: &Owner) -> bool {
        match (self, other) {
            (Owner::Doc(a), Owner::Doc(b)) => Arc::ptr_eq(a, b),
            (Owner::Tree(a, p), Owner::Tree(b, q)) => Arc::ptr_eq(a, b) && p == q,
            _ => false,
        }
    }
}

/// A node, by its tree and its place there.
#[derive(uniffi::Object)]
pub struct Node {
    pub(crate) owner: Owner,
    pub(crate) index: usize,
    /// A namespace node's element (a namespace node is made on demand,
    /// and found again from its element).
    pub(crate) ns_parent: Option<usize>,
}

impl std::fmt::Debug for Node {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Node({}#{})", self.owner.key(), self.index)
    }
}

fn node_at<'d>(doc: &'d xdm::Document, index: usize, ns_parent: Option<usize>) -> NodeRef<'d> {
    match ns_parent {
        None => doc.node_ref(index),
        Some(p) => doc.node_ref(p).namespaces().into_iter().find(|n| n.document_order() == index).expect("the namespace node its element has"),
    }
}

impl Node {
    fn with<R>(&self, f: impl FnOnce(NodeRef<'_>) -> R) -> R {
        let g = lock();
        f(node_at(self.owner.document(&g), self.index, self.ns_parent))
    }
}

#[uniffi::export]
impl Node {
    pub fn kind(&self) -> NodeKind {
        self.with(|n| match n.kind() {
            K2::Document => NodeKind::Document,
            K2::Element => NodeKind::Element,
            K2::Attribute => NodeKind::Attribute,
            K2::Text => NodeKind::Text,
            K2::Comment => NodeKind::Comment,
            K2::ProcessingInstruction => NodeKind::ProcessingInstruction,
            K2::Namespace => NodeKind::Namespace,
        })
    }

    /// The node's name (an element's, an attribute's, a processing
    /// instruction's target, a namespace node's prefix), if it has one.
    pub fn name(&self) -> Option<QName> {
        self.with(|n| n.name().map(qname))
    }

    /// fn:string of the node.
    pub fn string_value(&self) -> String {
        self.with(|n| n.string_value())
    }

    /// The same node (XPath's `is')?
    pub fn is_same(&self, other: Arc<Node>) -> bool {
        self.owner.same(&other.owner) && self.index == other.index
    }

    /// The document the host parsed that this node is in; none for a tree
    /// an evaluation built.
    pub fn document(&self) -> Option<Arc<Document>> {
        match &self.owner {
            Owner::Doc(d) => Some(Arc::clone(d)),
            Owner::Tree(..) => None,
        }
    }

    /// The node serialized as XML (fn:serialize, no XML declaration).
    pub fn xml(self: &Arc<Self>) -> Result<String, XPathError> {
        static SERIALIZE: std::sync::OnceLock<Result<Arc<crate::XPath>, XPathError>> = std::sync::OnceLock::new();
        let x = SERIALIZE.get_or_init(|| crate::XPath::compile("serialize(., map{'omit-xml-declaration': true()})".into(), crate::StaticContext::new())).clone()?;
        match x.evaluate(Some(Item::Node { node: Arc::clone(self) }), Vec::new())?.as_slice() {
            [Item::String { value, .. }] => Ok(value.clone()),
            other => Err(XPathError::Unsupported { message: format!("fn:serialize gave {other:?}") }),
        }
    }
}

fn qname(q: &xdm::tree::QName) -> QName {
    QName { namespace: q.namespace.as_deref().map(str::to_string), prefix: q.prefix.as_deref().filter(|p| !p.is_empty()).map(str::to_string), local: q.local.to_string() }
}

// ---------------------------------------------------------------------
// the evaluation in force on this thread

/// What an evaluation holds while it runs: the trees its inputs live in,
/// and the arena of the trees it builds.
pub(crate) struct State {
    pub owners: Vec<Owner>,
    pub trees: Arc<Trees>,
}

thread_local! {
    static STATES: RefCell<Vec<State>> = const { RefCell::new(Vec::new()) };
}

/// The evaluation in force until the returned value is dropped (nested:
/// a host function may evaluate again).
pub(crate) struct Scope;

pub(crate) fn enter(s: State) -> Scope {
    STATES.with(|v| v.borrow_mut().push(s));
    Scope
}

impl Drop for Scope {
    fn drop(&mut self) {
        STATES.with(|v| v.borrow_mut().pop());
    }
}

/// Add the trees ITEM's nodes live in to OWNERS, each once.
pub(crate) fn owners_of(item: &Item, owners: &mut Vec<Owner>) {
    match item {
        Item::Node { node } => {
            if !owners.iter().any(|o| o.same(&node.owner)) {
                owners.push(node.owner.clone());
            }
        }
        Item::Map { entries } => entries.iter().for_each(|e| {
            owners_of(&e.key, owners);
            e.value.iter().for_each(|i| owners_of(i, owners));
        }),
        Item::Array { members } => members.iter().flat_map(|m| m.items.iter()).for_each(|i| owners_of(i, owners)),
        _ => {}
    }
}

// ---------------------------------------------------------------------
// host to kernel

fn int(value: i64) -> xdm::value::Int {
    xdm::value::Int::from_i128(value as i128)
}

fn atomic(item: &Item) -> Result<AtomicValue, XPathError> {
    let cast = |lexical: &str, t: &str| rt::coerce::cast_atomic(AtomicValue::untyped(lexical), t.trim_start_matches("xs:")).map_err(XPathError::of_dynamic);
    Ok(match item {
        Item::Boolean { value } => AtomicValue::Boolean(*value),
        Item::Integer { value, type_name } if type_name.is_empty() || type_name == "xs:integer" => AtomicValue::Integer(int(*value)),
        Item::Integer { value, type_name } => cast(&value.to_string(), type_name)?,
        Item::Decimal { lexical } => cast(lexical, "decimal")?,
        Item::Double { value } => AtomicValue::Double(*value),
        Item::Float { value } => AtomicValue::Float(*value),
        Item::String { value, type_name } if type_name.is_empty() || type_name == "xs:string" => AtomicValue::string(value),
        Item::String { value, type_name } => cast(value, type_name)?,
        Item::UntypedAtomic { value } => AtomicValue::untyped(value),
        Item::AnyUri { value } => AtomicValue::AnyUri(Rc::from(value.as_str())),
        Item::QName { name } => AtomicValue::QName(xdm::tree::QName::new(name.namespace.as_deref(), name.prefix.as_deref(), &name.local)),
        Item::Atomic { type_name, lexical } => cast(lexical, type_name)?,
        _ => return Err(XPathError::Dynamic { code: "XPTY0004".into(), message: "a map key is an atomic value".into() }),
    })
}

fn node_in<'d>(node: &Node, d: &Dyn<'d>) -> Result<NodeRef<'d>, XPathError> {
    let doc: &'d xdm::Document = match d.loaded.borrow().get(&node.owner.key()) {
        Some(doc) => doc,
        None => {
            // a tree of this evaluation's own arena (a node a host function
            // was given, handed back)
            let here = match &node.owner {
                Owner::Tree(t, p) => STATES.with(|s| s.borrow().last().is_some_and(|st| Arc::ptr_eq(&st.trees, t))).then_some(*p),
                Owner::Doc(_) => None,
            };
            match here.and_then(|p| d.arena.and_then(|a| a.find(p as *const xdm::Document))) {
                Some(doc) => doc,
                None => return Err(XPathError::Dynamic { code: "XPTY0004".into(), message: "a node of a tree this evaluation was not given".into() }),
            }
        }
    };
    Ok(node_at(doc, node.index, node.ns_parent))
}

fn item_to<'d>(item: &Item, d: &Dyn<'d>) -> Result<K<'d>, XPathError> {
    Ok(match item {
        Item::Node { node } => K::Node(node_in(node, d)?),
        Item::Map { entries } => {
            let mut m = rt::XMap::default();
            for e in entries {
                m.entries.push((atomic(&e.key)?, to_seq(&e.value, d)?));
            }
            rt::map_item(m)
        }
        Item::Array { members } => rt::array_item(members.iter().map(|s| to_seq(&s.items, d)).collect::<Result<_, _>>()?),
        Item::Function { .. } => return Err(XPathError::Unsupported { message: "a function item as an input".into() }),
        other => K::Atomic(atomic(other)?),
    })
}

/// The host's items as a kernel sequence in the evaluation D.
pub(crate) fn to_seq<'d>(items: &[Item], d: &Dyn<'d>) -> Result<Seq<'d>, XPathError> {
    items.iter().map(|i| item_to(i, d)).collect()
}

// ---------------------------------------------------------------------
// kernel to host

fn from_atomic(a: &AtomicValue) -> Item {
    match a {
        AtomicValue::Boolean(b) => Item::Boolean { value: *b },
        AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _) => match i.to_i64() {
            Some(v) => Item::Integer { value: v, type_name: a.type_name().to_string() },
            None => Item::Atomic { type_name: a.type_name().to_string(), lexical: a.string_value() },
        },
        AtomicValue::Decimal(_) => Item::Decimal { lexical: a.string_value() },
        AtomicValue::Double(x) => Item::Double { value: *x },
        AtomicValue::Float(x) => Item::Float { value: *x },
        AtomicValue::String(s, _) => Item::String { value: s.to_string(), type_name: a.type_name().to_string() },
        AtomicValue::UntypedAtomic(s) => Item::UntypedAtomic { value: s.to_string() },
        AtomicValue::AnyUri(s) => Item::AnyUri { value: s.to_string() },
        AtomicValue::QName(q) => Item::QName { name: qname(q) },
        other => Item::Atomic { type_name: other.type_name().to_string(), lexical: other.string_value() },
    }
}

fn node_from(n: NodeRef<'_>, d: &Dyn<'_>) -> Result<Arc<Node>, XPathError> {
    let ptr = n.document() as *const xdm::Document as usize;
    let owner = STATES.with(|s| {
        let s = s.borrow();
        let st = s.last().expect("an evaluation in force");
        let g = lock();
        if let Some(o) = st.owners.iter().find(|o| o.document(&g) as *const xdm::Document as usize == ptr) {
            return Some(o.clone());
        }
        d.arena.and_then(|a| a.find(ptr as *const xdm::Document)).map(|_| Owner::Tree(Arc::clone(&st.trees), ptr))
    });
    let owner = owner.ok_or_else(|| XPathError::Unsupported { message: "a node of a tree the evaluation does not hold (fn:doc)".into() })?;
    let ns_parent = (n.kind() == K2::Namespace).then(|| n.parent().map(|p| p.document_order())).flatten();
    Ok(Arc::new(Node { owner, index: n.document_order(), ns_parent }))
}

fn item_from(i: &K<'_>, d: &Dyn<'_>) -> Result<Item, XPathError> {
    Ok(match i {
        K::Atomic(a) => from_atomic(a),
        K::Node(n) => Item::Node { node: node_from(*n, d)? },
        K::Map(m) => Item::Map { entries: m.entries.iter().map(|(k, v)| Ok(MapEntry { key: from_atomic(k), value: from_seq(v, d)? })).collect::<Result<_, XPathError>>()? },
        K::Array(a) => Item::Array { members: a.iter().map(|m| Ok(ItemSequence { items: from_seq(m, d)? })).collect::<Result<_, XPathError>>()? },
        K::Function(f) => Item::Function { name: f.name.as_ref().map(qname), arity: f.arity as u32 },
    })
}

/// A kernel sequence of the evaluation D as the host's items.
pub(crate) fn from_seq(seq: &[K<'_>], d: &Dyn<'_>) -> Result<Vec<Item>, XPathError> {
    seq.iter().map(|i| item_from(i, d)).collect()
}

// ---------------------------------------------------------------------
// the host function's door

/// A host function's body: an `Expr::Ext` (plan-0039's door for a form
/// another front end compiles) that reads the declared function's
/// parameters — the first slots of its frame, as xqeval's call_body binds
/// them — calls the host, and hands its result back.
struct HostCall {
    name: String,
    arity: usize,
    function: Arc<dyn HostFunction>,
}

impl std::fmt::Debug for HostCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HostCall({}#{})", self.name, self.arity)
    }
}

impl Ext for HostCall {
    fn eval<'a, 'd>(&self, cx: &Cx<'a, 'd>) -> xdm::XdmResult<Seq<'d>> {
        let d = cx.dynx();
        let to_xdm = |e: XPathError| match e {
            XPathError::Static { code, message } | XPathError::Dynamic { code, message } | XPathError::Quota { code, message, .. } => xdm::XdmError::new(&code, message),
            XPathError::Unsupported { message } | XPathError::Host { message, .. } => xdm::XdmError::new("FOER0000", message),
        };
        let args = (0..self.arity).map(|i| from_seq(&cx.local(i), d).map(|items| ItemSequence { items })).collect::<Result<Vec<_>, _>>().map_err(to_xdm)?;
        let out = self.function.call(args).map_err(to_xdm)?;
        to_seq(&out, d).map_err(to_xdm)
    }

    fn kind(&self) -> &'static str {
        "host-function"
    }
}

/// The declared function a host function is: ARITY untyped parameters
/// (item()*, the host checks its own), an untyped result.
pub(crate) fn host_user_fn(uri: String, prefix: Option<String>, local: String, arity: usize, function: Arc<dyn HostFunction>) -> UserFn {
    let name = format!("Q{{{uri}}}{local}");
    let body = Expr::Ext(Arc::new(HostCall { name, arity, function }));
    let f = InlineFn { params: (0..arity).map(|i| (format!("arg{}", i + 1), None)).collect(), result: None, body, captures: Vec::new(), updating: false };
    UserFn { uri, prefix, local, f: Arc::new(f) }
}
