//! Evaluation (FM-EVAL and its family): an expression read at RUN TIME by
//! the port's own parser (xpath-parse), planned and evaluated by xpath-ir —
//! never the AOT path — over the instances' mirrors (dom.rs), with the
//! XForms function library in scope as declared functions (functions.rs).
//!
//! THE NAME CLAIM. XForms 1.1's functions are unprefixed. The oracle's
//! provider claims a BARE name in the call IR before fn: is asked
//! (form-functions.lisp's XFORMS-FUNCTION-PROVIDER), so `avg(…)' is
//! XForms's avg and `fn:avg(…)' stays fn's. The parser here builds the same
//! IR — an unprefixed call is `(:call "name" …)' — so [`claim`] rewrites
//! exactly those whose name and arity the table holds into a call of the
//! XForms namespace, before the IR is written to the wire.

use crate::dom::NodeId;
use crate::events::EvVal;
use crate::model::{FormModel, Halt, R};
use std::cell::RefCell;
use std::rc::Rc;
use xdm::rt::{Focus, Item, Seq};
use xdm::{AtomicValue, XdmError};
use xpath_ir::ctx::{Cx, Dyn, Frame};
use xpath_ir::plan::{self, CompileError, Plan};
use xpath_parse::Sx;

/// The XForms functions' namespace in the static context (a private name:
/// the form never writes it).
pub const XF_FN_NS: &str = "urn:x-cl-xml-vocabularies:xforms-functions";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnError {
    /// xforms-compute-exception.
    #[default]
    Compute,
    /// xforms-binding-exception.
    Binding,
    /// The empty string (XForms 1.1 §10.2).
    Value,
    /// A failed evaluation is the caller's (COMPUTED-VALUE's stand-in).
    Signal,
    /// A host's probe: [`Halt::Probe`] to the host, nothing dispatched
    /// (decision 459) — the form's failure policy is not the host's.
    Probe,
}

/// FM-EVAL's keys.
#[derive(Clone, Default)]
pub struct Opts {
    pub position: usize,
    pub size: usize,
    pub in_scope: Option<NodeId>,
    pub event: Option<Rc<Vec<(String, EvVal)>>>,
    pub model: Option<usize>,
    pub on_error: OnError,
    pub target: Option<usize>,
}

/// One item of a result: a store node, an atomic value, or anything else.
#[derive(Clone, Debug)]
pub enum XItem {
    Node(NodeId),
    Atom(AtomicValue),
    Other,
}

/// What an evaluation gives: its items, or (ON-ERROR :SIGNAL) a failure.
pub enum Evald {
    Items(Vec<XItem>),
    Failed,
}

/// What an XForms function needs of the evaluation calling it (XPATH-SITE).
pub struct Site {
    pub fm: *const FormModel,
    pub current: Option<NodeId>,
    pub context: Option<NodeId>,
    pub event: Option<Rc<Vec<(String, EvVal)>>>,
    pub model: usize,
    /// A halt met inside a function (a binding exception index() met):
    /// carried out past the evaluator, which knows only XdmErrors.
    pub halt: RefCell<Option<Halt>>,
}

thread_local! {
    static SITES: RefCell<Vec<Rc<Site>>> = const { RefCell::new(Vec::new()) };
}

/// The innermost evaluation's site.
pub fn site() -> Rc<Site> {
    SITES.with(|s| Rc::clone(s.borrow().last().expect("an XForms function called inside an evaluation")))
}

/// The FormModel of the innermost evaluation.
///
/// SAFETY: a site is pushed by [`FormModel::run_plan`] for exactly the
/// duration of an evaluation that borrows the FormModel (`&self`), and
/// popped before that borrow ends, so the pointer is live whenever a
/// function body (called only inside that evaluation) reads it.
pub fn site_fm(s: &Site) -> &FormModel {
    unsafe { &*s.fm }
}

struct SiteGuard;

impl Drop for SiteGuard {
    fn drop(&mut self) {
        SITES.with(|s| s.borrow_mut().pop());
    }
}

/// The key a store document's mirror is loaded under for an evaluation.
pub fn mirror_key(root: NodeId) -> String {
    format!("urn:x-xforms-instance:{root}")
}

/// An unprefixed call the XForms table holds, claimed (the module header).
pub fn claim(sx: &Sx) -> Sx {
    match sx {
        Sx::List(items) => {
            let mut out: Vec<Sx> = items.iter().map(claim).collect();
            if let (Some(Sx::Kw("call")), Some(Sx::Str(name))) = (items.first(), items.get(1)) {
                let arity = items.len() - 2;
                if crate::functions::is_xforms_function(name, arity) {
                    out[1] = Sx::form("qfunc", vec![Sx::form("uri", vec![Sx::str(XF_FN_NS)]), Sx::str(name.clone())]);
                }
            }
            Sx::List(out)
        }
        Sx::Pair(a, b) => Sx::Pair(Box::new(claim(a)), Box::new(claim(b))),
        other => other.clone(),
    }
}

/// Why an expression did not become a plan.
enum NoPlan {
    /// Not readable text (XPST0003): EXPRESSION-UNREADABLE.
    Unreadable(String),
    /// A static error of the form's (an unbound prefix …).
    Static(String),
    /// What the engine does not have (XPST0017, a form not yet here).
    Engine(String),
}

impl FormModel {
    /// COMPILED-EXPRESSION: EXPR read (under the form's language version)
    /// and planned once per text.
    fn plan(&self, expr: &str) -> Result<Rc<Plan>, NoPlan> {
        if let Some(p) = self.plans.borrow().get(expr) {
            return p.clone().ok_or_else(|| NoPlan::Unreadable("unreadable".into()));
        }
        let r = self.compile(expr);
        self.plans.borrow_mut().insert(expr.to_string(), r.as_ref().ok().cloned());
        r
    }

    fn compile(&self, expr: &str) -> Result<Rc<Plan>, NoPlan> {
        let sx = xpath_parse::parse_in(expr, self.language_version).map_err(|e| if e.code == "XPST0003" { NoPlan::Unreadable(e.message) } else { NoPlan::Static(format!("[{}] {}", e.code, e.message)) })?;
        let sx = claim(&sx);
        let host: Vec<(String, String)> = self.namespaces.iter().rev().cloned().collect();
        let st = xpath_parse::statics(&host, "");
        let json = st.ir(&sx).map_err(|u| NoPlan::Engine(format!("an IR shape the wire does not carry: {}", u.0)))?;
        let ir = xpath_ir::ir::Ir::decode(&json).map_err(|e| NoPlan::Engine(format!("{e:?}")))?;
        let mut sc = plan::StaticContext::default();
        sc.namespaces.extend(self.namespaces.iter().cloned());
        sc.functions = self.user.iter().map(|u| (u.uri.clone(), u.local.clone(), u.f.params.len())).collect();
        sc.xp40 = self.xp40();
        plan::compile(&ir, &sc).map(Rc::new).map_err(|e| match e {
            CompileError::Static(e) if e.code == "XPST0017" => NoPlan::Engine(format!("[{}] {}", e.code, e.message)),
            CompileError::Static(e) if e.code == "XPST0003" => NoPlan::Unreadable(e.message),
            CompileError::Static(e) => NoPlan::Static(format!("[{}] {}", e.code, e.message)),
            CompileError::NotYet { bucket, key } => NoPlan::Engine(format!("{bucket}: {key}")),
        })
    }

    /// xpath-ir's own 4.0 (F&O 4.0's rows, signatures and coercion), on the
    /// plan and the Dyn together, when the form's expressions are read as
    /// XPath 4.0.
    fn xp40(&self) -> bool {
        self.language_version == xpath_parse::Generation::Xpath40
    }

    /// Every store document an evaluation may reach: each instance's, and
    /// the roots of the nodes it is given.
    fn reachable_roots(&self, extra: &[NodeId]) -> Vec<NodeId> {
        let mut roots: Vec<NodeId> = Vec::new();
        for m in &self.models {
            for i in m.instances.borrow().iter() {
                if let Some(d) = i.doc {
                    if !roots.contains(&d) {
                        roots.push(d);
                    }
                }
            }
        }
        for n in extra {
            let r = self.store.root(*n);
            if !roots.contains(&r) {
                roots.push(r);
            }
        }
        roots
    }

    /// PLAN with CONTEXT, POSITION and SIZE in SITE's evaluation: its items
    /// as store nodes and atomic values.
    fn run_plan(&self, plan: &Plan, context: Option<NodeId>, position: usize, size: usize, site: Site) -> Result<Vec<XItem>, XdmError> {
        let mut extra: Vec<NodeId> = context.into_iter().chain(site.current).chain(site.context).collect();
        if let Some(ev) = &site.event {
            for (_, v) in ev.iter() {
                if let EvVal::Nodes(ns) = v {
                    extra.extend(ns.iter().copied());
                }
            }
        }
        let roots = self.reachable_roots(&extra);
        let mirrors: Vec<(NodeId, Rc<crate::dom::Mirror>)> = roots.iter().map(|r| (*r, self.store.mirror(*r))).collect();
        let arena = xdm::arena::TreeArena::new();
        let mut d = Dyn::empty();
        d.xp40.set(self.xp40());
        d.arena = Some(&arena);
        for (r, m) in &mirrors {
            d.loaded.borrow_mut().insert(mirror_key(*r), &*m.doc);
        }
        *d.user.borrow_mut() = std::sync::Arc::clone(&self.user);
        // the host's limits (cl plan-0445); a memory ceiling's allocator
        // was asked for at creation
        d.meter.arm(self.limits).map_err(|m| XdmError::new(xpath_ir::ctx::QUOTA_CODE, m))?;
        let site = Rc::new(site);
        SITES.with(|s| s.borrow_mut().push(Rc::clone(&site)));
        let _guard = SiteGuard;
        let item = context.map(|n| node_item(&mirrors, n));
        let focus = match item {
            Some(i) => Focus { item: Some(i), position, size },
            None => Focus::absent(),
        };
        let frame = Frame::new(&d);
        let out = plan.root().eval(&Cx::new(focus, &frame));
        if let Some(h) = site.halt.borrow_mut().take() {
            return Err(XdmError::new("XFHALT", format!("{h:?}"))).inspect_err(|_| HALTED.with(|x| *x.borrow_mut() = Some(h)));
        }
        let out = out?;
        Ok(out.iter().map(|i| to_xitem(&mirrors, i)).collect())
    }

    /// FM-EVAL: EXPR evaluated with CONTEXT as context node; an error is
    /// the exception ON-ERROR names, the empty string for :VALUE, or
    /// (:SIGNAL) a failed evaluation [`Evald::Failed`].
    pub fn fm_eval(&self, expr: &str, context: Option<NodeId>, o: Opts) -> R<Evald> {
        let model = o.model.or_else(|| self.node_model(context)).unwrap_or(0);
        let fail = |text: &str| -> R<Evald> {
            if o.on_error == OnError::Value {
                return Ok(Evald::Items(vec![XItem::Atom(AtomicValue::string(""))]));
            }
            if o.on_error == OnError::Probe {
                return Err(Halt::Probe { expr: expr.to_string(), message: text.to_string() });
            }
            let target = o.target.or_else(|| self.models.get(model).map(|m| m.ir));
            Err(self.raise_exception(if o.on_error == OnError::Binding { "xforms-binding-exception" } else { "xforms-compute-exception" }, target, &format!("{expr}: {text}")))
        };
        let plan = match self.plan(expr) {
            Ok(p) => p,
            Err(NoPlan::Unreadable(m)) | Err(NoPlan::Static(m)) => return fail(&m),
            Err(NoPlan::Engine(m)) => return crate::model::unsupported("a function the engine does not have", format!("{expr}: {m}")),
        };
        let site = Site { fm: self as *const FormModel, current: context, context: o.in_scope.or(context), event: o.event.clone(), model, halt: RefCell::new(None) };
        let (position, size) = (o.position.max(1), o.size.max(1));
        match self.run_plan(&plan, context, position, size, site) {
            Ok(items) => Ok(Evald::Items(items)),
            Err(e) if e.code == "XFHALT" => Err(HALTED.with(|x| x.borrow_mut().take()).unwrap_or(Halt::Error(e.message))),
            Err(e) => {
                let static_code = e.code.starts_with("XPST") || e.code.starts_with("XQST");
                // a quota reached is the host's limit, never a failed
                // evaluation the form reads past (cl plan-0445)
                let quota = xpath_ir::ctx::quota_of(&e).is_some();
                if !static_code && !quota && o.on_error == OnError::Signal {
                    Ok(Evald::Failed)
                } else {
                    fail(&format!("[{}] {}", e.code, e.message))
                }
            }
        }
    }

    pub fn fm_items(&self, expr: &str, context: Option<NodeId>, o: Opts) -> R<Vec<XItem>> {
        match self.fm_eval(expr, context, o)? {
            Evald::Items(v) => Ok(v),
            Evald::Failed => Ok(Vec::new()),
        }
    }

    /// FM-NODES: EXPR's nodes.
    pub fn fm_nodes(&self, expr: &str, context: Option<NodeId>, o: Opts) -> R<Vec<NodeId>> {
        Ok(self.fm_items(expr, context, o)?.into_iter().filter_map(|i| if let XItem::Node(n) = i { Some(n) } else { None }).collect())
    }

    /// FM-STRING under XPath 3.1: the engine's fn:string of EXPR.
    pub fn fm_string(&self, expr: &str, context: Option<NodeId>, o: Opts) -> R<String> {
        Ok(self.fm_string_signal(expr, context, o)?.unwrap_or_default())
    }

    pub fn fm_string_signal(&self, expr: &str, context: Option<NodeId>, o: Opts) -> R<Option<String>> {
        match self.fm_eval(&format!("string({expr})"), context, o)? {
            Evald::Items(v) => Ok(Some(first_string(&v))),
            Evald::Failed => Ok(None),
        }
    }

    /// FM-BOOLEAN: boolean(EXPR).
    pub fn fm_boolean(&self, expr: &str, context: Option<NodeId>, o: Opts) -> R<bool> {
        Ok(self.fm_boolean_signal(expr, context, o)?.unwrap_or(false))
    }

    pub fn fm_boolean_signal(&self, expr: &str, context: Option<NodeId>, o: Opts) -> R<Option<bool>> {
        match self.fm_eval(&format!("boolean({expr})"), context, o)? {
            Evald::Items(v) => Ok(Some(matches!(v.first(), Some(XItem::Atom(AtomicValue::Boolean(true)))))),
            Evald::Failed => Ok(None),
        }
    }

    /// FM-NUMBER: number(EXPR), NaN as NaN.
    pub fn fm_number(&self, expr: &str, context: Option<NodeId>, o: Opts) -> R<f64> {
        match self.fm_items(&format!("number({expr})"), context, o)?.first() {
            Some(XItem::Atom(AtomicValue::Double(x))) => Ok(*x),
            Some(XItem::Atom(AtomicValue::String(..))) => Ok(f64::NAN),
            _ => Ok(f64::NAN),
        }
    }
}

thread_local! {
    static HALTED: RefCell<Option<Halt>> = const { RefCell::new(None) };
}

fn first_string(v: &[XItem]) -> String {
    match v.first() {
        Some(XItem::Atom(a)) => a.string_value(),
        _ => String::new(),
    }
}

/// The store node N as an item of an evaluation over MIRRORS.
fn node_item<'d>(mirrors: &'d [(NodeId, Rc<crate::dom::Mirror>)], n: NodeId) -> Item<'d> {
    for (_, m) in mirrors {
        if let Some(i) = m.to_index.get(&n) {
            return Item::Node(m.doc.node_ref(*i));
        }
    }
    panic!("a node every mirror misses");
}

fn to_xitem(mirrors: &[(NodeId, Rc<crate::dom::Mirror>)], i: &Item<'_>) -> XItem {
    match i {
        Item::Atomic(a) => XItem::Atom(a.clone()),
        Item::Node(n) => {
            for (_, m) in mirrors {
                if std::ptr::eq(n.document(), &*m.doc) {
                    return match m.to_id.get(n.document_order()).copied().flatten() {
                        Some(id) => XItem::Node(id),
                        None => XItem::Other,
                    };
                }
            }
            XItem::Other
        }
        _ => XItem::Other,
    }
}

/// The store node N as a node of the evaluation CX (its mirror loaded by
/// [`FormModel::run_plan`]); None for a node no loaded mirror holds.
pub fn store_node<'d>(cx: &Cx<'_, 'd>, fm: &FormModel, n: NodeId) -> Option<Item<'d>> {
    let root = fm.store.root(n);
    let doc: &'d xdm::Document = cx.dynx().loaded.borrow().get(&mirror_key(root)).copied()?;
    let m = fm.store.mirror(n);
    let i = *m.to_index.get(&n)?;
    if !std::ptr::eq(doc, &*m.doc) {
        return None;
    }
    Some(Item::Node(doc.node_ref(i)))
}

/// An evaluation item as a store node, when it is one.
pub fn item_node(fm: &FormModel, i: &Item<'_>) -> Option<NodeId> {
    let n = i.as_node()?;
    let doc = n.document();
    // every loaded mirror is a store root's current mirror
    for r in fm.all_roots() {
        let m = fm.store.mirror(r);
        if std::ptr::eq(doc, &*m.doc) {
            return m.to_id.get(n.document_order()).copied().flatten();
        }
    }
    None
}

impl FormModel {
    fn all_roots(&self) -> Vec<NodeId> {
        let s = site();
        let mut extra: Vec<NodeId> = s.current.into_iter().chain(s.context).collect();
        if let Some(ev) = &s.event {
            for (_, v) in ev.iter() {
                if let EvVal::Nodes(ns) = v {
                    extra.extend(ns.iter().copied());
                }
            }
        }
        self.reachable_roots(&extra)
    }
}

/// A standalone evaluation (no form): EXPR over nothing, its first value.
/// EXPR is this crate's own text (castable, matches), never a form's, so it
/// is read under XPath 3.1 whatever the form's language version.
fn standalone(expr: &str) -> Option<Seq<'static>> {
    let sx = xpath_parse::parse(expr).ok()?;
    let st = xpath_parse::statics(&[], "");
    let json = st.ir(&sx).ok()?;
    let ir = xpath_ir::ir::Ir::decode(&json).ok()?;
    let p = plan::compile(&ir, &plan::StaticContext::default()).ok()?;
    p.evaluate(None).ok()
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// `$v castable as xs:LOCAL' with V a string (TYPE-VALID-P); None when the
/// type is not one the engine casts to.
pub fn castable(value: &str, local: &str) -> Option<bool> {
    let r = standalone(&format!("{} castable as Q{{{}}}{}", quote(value), crate::model::XSD_NS, local))?;
    Some(matches!(r.first(), Some(Item::Atomic(AtomicValue::Boolean(true)))))
}

/// fn:matches(VALUE, PATTERN): the XForms-only types' patterns.
pub fn regex_matches(value: &str, pattern: &str) -> bool {
    standalone(&format!("matches({}, {})", quote(value), quote(pattern))).is_some_and(|r| matches!(r.first(), Some(Item::Atomic(AtomicValue::Boolean(true)))))
}
