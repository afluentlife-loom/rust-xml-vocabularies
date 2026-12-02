//! The FormModel: its state, its construction from the compiled-form IR
//! and the source form, rebuild, recalculate over the compiled graph, the
//! model item properties and revalidate — form-model.lisp's, step for step.

use crate::dom::{Kind, NodeId, Store, XDoc};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
pub use xpath_parse::Generation;

pub const XFORMS_NS: &str = "http://www.w3.org/2002/xforms";
pub const XSD_NS: &str = "http://www.w3.org/2001/XMLSchema";

/// What stops an operation: the oracle's conditions.
#[derive(Clone, Debug, PartialEq)]
pub enum Halt {
    /// An XForms exception's default action (XFORMS-FATAL): processing halts.
    Fatal { event: String, message: String },
    /// LENS-REFUSED: a lens this FormModel does not serve.
    Lens { bind: String, lens: String },
    /// FORM-MODEL-UNSUPPORTED: the processor is short, not the form wrong.
    Unsupported { what: String, detail: String },
    /// PROBE-FAILED: a host's probe whose expression failed — the host's
    /// error alone, nothing dispatched, the form runs on (decision 459).
    Probe { expr: String, message: String },
    /// FORM-MODEL-HALTED: an operation a model halted by a fatal error
    /// refuses before anything runs (decision 495); EVENT the exception it
    /// halted on.
    Halted { event: String },
    /// Anything else (the oracle's plain ERROR).
    Error(String),
}

pub type R<T> = Result<T, Halt>;

pub fn unsupported<T>(what: &str, detail: impl Into<String>) -> R<T> {
    Err(Halt::Unsupported { what: what.into(), detail: detail.into() })
}

/// A computed model item property (FM-MIP).
#[derive(Clone, Debug)]
pub struct Mip {
    pub bind: String,
    pub aspect: String,
    pub expr: String,
    pub reads: Vec<(String, Vec<String>)>,
    pub dynamic: bool,
    pub indexes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Bind {
    pub key: String,
    pub nodeset: Option<String>,
    pub ty: Option<String>,
    pub ir: usize,
    /// Indices into the model's MIPS.
    pub mips: Vec<usize>,
    /// Indices into the model's BINDS.
    pub children: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub key: String,
    pub id: Option<String>,
    pub ir: Option<usize>,
    pub doc: Option<NodeId>,
}

/// One model (FM-MODEL): the IR's data and the processing model's tables.
pub struct Model {
    pub key: String,
    pub id: Option<String>,
    pub ir: usize,
    pub source: Option<usize>,
    /// Every bind, pre-order (ALL-BINDS).
    pub binds: Vec<Bind>,
    pub top: Vec<usize>,
    /// Every MIP, in ALL-BINDS order (MODEL-MIPS).
    pub mips: Vec<Mip>,
    pub instances: RefCell<Vec<Instance>>,
    pub st: RefCell<ModelState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    Valid,
    Pending,
    Invalid,
}

impl Validity {
    pub fn name(self) -> &'static str {
        match self {
            Validity::Valid => "valid",
            Validity::Pending => "pending",
            Validity::Invalid => "invalid",
        }
    }
}

#[derive(Default)]
pub struct ModelState {
    pub flags: Vec<Flag>,
    /// bind key → (node, its evaluation context), document order.
    pub bind_nodes: HashMap<String, Vec<(NodeId, NodeId)>>,
    /// node → (aspect, bind index), the binds that set each property.
    pub assigned: HashMap<NodeId, Vec<(String, usize)>>,
    /// node → (aspect → value) for the computed boolean properties.
    pub local: HashMap<NodeId, Vec<(String, bool)>>,
    pub validity: HashMap<NodeId, Validity>,
    pub unknown_types: HashMap<NodeId, String>,
    pub changed: Vec<NodeId>,
    pub changed_indexes: Vec<String>,
    pub full_recalc: bool,
    pub initial: Vec<Option<NodeId>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Rebuild,
    Recalculate,
    Revalidate,
    Refresh,
}

pub const DEFERRED: [Flag; 4] = [Flag::Rebuild, Flag::Recalculate, Flag::Revalidate, Flag::Refresh];

impl Flag {
    pub fn name(self) -> &'static str {
        match self {
            Flag::Rebuild => "rebuild",
            Flag::Recalculate => "recalculate",
            Flag::Revalidate => "revalidate",
            Flag::Refresh => "refresh",
        }
    }
}

/// A node's inherited state (NODE-STATE).
#[derive(Clone, Debug, PartialEq)]
pub struct NodeState {
    pub relevant: bool,
    pub readonly: bool,
    pub required: bool,
    pub valid: bool,
    pub validity: Validity,
    pub ty: Option<String>,
}

/// A run-time object's repeat context: (repeat key, item), innermost first.
pub type Rctx = Vec<(String, NodeId)>;

pub fn acons(key: &str, item: NodeId, rctx: &Rctx) -> Rctx {
    let mut v = Vec::with_capacity(rctx.len() + 1);
    v.push((key.to_string(), item));
    v.extend(rctx.iter().cloned());
    v
}

/// One change recorded into the open batch (RECORD-CHANGE).
#[derive(Clone, Debug)]
pub enum Change {
    Value(NodeId),
    Inserted(NodeId),
    Deleted(NodeId),
    Rebuilt,
    /// A state (relevant, readonly, required, valid) a control rebound to
    /// this node now shows differently (refresh, decision 494).
    State(NodeId, &'static str),
}

/// A ChangeBatch (form-feed.lisp).
#[derive(Clone, Debug)]
pub struct Batch {
    pub revision: u64,
    pub values: Vec<(Option<String>, NodeId)>,
    pub states: Vec<(Option<String>, NodeId, &'static str, StateValue)>,
    pub inserted: Vec<(Option<String>, NodeId, Option<NodeId>)>,
    pub deleted: Vec<NodeId>,
    pub rebuilt: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StateValue {
    Bool(bool),
    Validity(Validity),
}

/// What refresh compares for a run-time UI object (CONTROL-SNAPSHOT).
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub value: Option<String>,
    pub node: Option<NodeId>,
    pub valid: bool,
    pub relevant: bool,
    pub required: bool,
    pub readonly: bool,
    pub in_range: Option<bool>,
}

#[derive(Default)]
pub struct FmState {
    pub revision: u64,
    pub messages: Vec<(String, String)>,
    pub trace: Vec<(String, String)>,
    pub outermost: bool,
    pub delayed: Vec<(String, usize, Rctx, bool, bool)>,
    pub listeners: Option<Rc<HashMap<usize, Vec<(usize, usize)>>>>,
    pub repeat_indexes: HashMap<(String, Vec<NodeId>), usize>,
    pub selected_cases: HashMap<(String, Vec<NodeId>), usize>,
    pub control_states: HashMap<(usize, Vec<NodeId>), Snapshot>,
    pub ui_ready: bool,
    pub batch: Vec<Change>,
    pub batches: Vec<Batch>,
    pub state_baseline: Vec<(String, NodeId, NodeState)>,
    pub failed_links: Vec<(usize, String)>,
    pub raising: Option<String>,
    pub focused: Option<(usize, Rctx)>,
    pub item_ids: HashMap<NodeId, String>,
    pub item_order: Vec<NodeId>,
    pub next_item_id: u64,
    /// The exception a fatal error halted the model on (decision 495).
    /// The crate's own: run_operation is its one writer, and a host reads
    /// it through [`FormModel::halted`] only, so no host un-halts a model
    /// (cl decision 528).
    pub(crate) halted_on: Option<String>,
    /// random()'s generator, a splitmix64 state seeded by the host
    /// (decision 461): the form's, not the thread's.
    pub rng: u64,
}

/// The expression profile a host asks for (MAKE-FORM-MODEL's
/// EXPRESSION-PROFILE). Stage 1 has XPath 3.1 only, the device engines'
/// language; XPath 1.0's compatibility profile is refused by name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    XPath31,
    XPath10Compat,
}

/// What the host gives a FormModel at creation (MAKE-FORM-MODEL's keys):
/// the local time zone in minutes east of UTC, -840 to 840, by default 0,
/// UTC — what local-date(), local-dateTime() and
/// adjust-dateTime-to-timezone() call local (decision 460); random()'s seed
/// (decision 461), a fixed one only in tests — none, and a seed is drawn
/// from the process's entropy, as the host; the expression profile; and
/// the language generation the form's expressions are read under
/// (cl plan-0336, as xpath-ffi's LanguageVersion: XPath 3.1 by default, 4.0
/// asked for — the parser's choice and xpath-ir's xp40; what the planner
/// does not evaluate of a 4.0 reading is the halt for a form the engine
/// does not have). The oracle's is MAKE-FORM-MODEL's :EXPRESSION-PROFILE
/// :XPATH-4.0 (cl plan-0342), its generation bound at the parse and the
/// evaluation; a replay script asks for it by its `language 4.0' line.
/// And the LIMITS every evaluation of the form's expressions is held to
/// (cl plan-0445, decision 717(c)): xpath-ir's [`Quota`], by default none;
/// a limit reached is XPDY0130 led by the quota's name, the form's
/// xforms-compute-exception (never a failed evaluation the form reads
/// past); a memory ceiling where xdm's counting allocator is not the
/// program's is refused at creation.
///
/// [`Quota`]: xpath_ir::ctx::Quota
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostOptions {
    pub timezone_minutes: i64,
    pub random_seed: Option<u64>,
    pub profile: Profile,
    pub language_version: Generation,
    pub limits: xpath_ir::ctx::Quota,
}

/// A seed from the process's entropy (std's per-process random keys): the
/// host's when it gives none.
fn entropy_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(0x9e37_79b9_7f4a_7c15);
    h.finish()
}

/// One running form (FORM-MODEL).
pub struct FormModel {
    pub ir: XDoc,
    pub source: XDoc,
    pub store: Store,
    pub models: Vec<Model>,
    pub namespaces: Vec<(String, String)>,
    pub edges: Vec<(String, String, String)>,
    pub cycle_binds: Vec<String>,
    /// The host's local time zone, minutes east of UTC (decision 460).
    pub timezone: i64,
    pub st: RefCell<FmState>,
    pub(crate) plans: RefCell<HashMap<String, Option<Rc<xpath_ir::plan::Plan>>>>,
    pub(crate) user: Arc<Vec<xpath_ir::xqeval::UserFn>>,
    /// The generation every expression of the form is read under
    /// ([`HostOptions::language_version`]), fixed at creation.
    pub(crate) language_version: Generation,
    /// Every evaluation's limits ([`HostOptions::limits`]), fixed at
    /// creation.
    pub(crate) limits: xpath_ir::ctx::Quota,
}

impl FormModel {
    /// A FormModel for the form SOURCE (text) with its compiled IR (text),
    /// initialized through xforms-ready (MAKE-FORM-MODEL). The profile is
    /// XPath 3.1's, the only one a device engine has (form-model.lisp's
    /// +DEFAULT-EXPRESSION-PROFILE+); its failure policy XForms 2.0's
    /// stand-ins. On a halt the model is returned with it (the oracle's
    /// XFORMS-FATAL-FORM-MODEL), when one was made — halted (decision 495).
    /// The host's options are [`HostOptions::default`]'s: UTC, a seed from
    /// the process's entropy.
    pub fn new(source: &str, ir: &str) -> Result<FormModel, (Halt, Option<Box<FormModel>>)> {
        FormModel::new_with(source, ir, HostOptions::default())
    }

    /// [`FormModel::new`] with the host's OPTIONS (MAKE-FORM-MODEL's keys).
    /// Stage 1's refusals come first, before any model is made or any
    /// event runs ([`stage1_refusal`], decision 462).
    pub fn new_with(source: &str, ir: &str, options: HostOptions) -> Result<FormModel, (Halt, Option<Box<FormModel>>)> {
        if !(-840..=840).contains(&options.timezone_minutes) {
            return Err((Halt::Error(format!("{} is not a time zone (minutes east of UTC, -840 to 840)", options.timezone_minutes)), None));
        }
        let source = XDoc::parse(source).map_err(|e| (Halt::Error(e), None))?;
        let ir = XDoc::parse(ir).map_err(|e| (Halt::Error(e), None))?;
        let root = ir.root_element().ok_or((Halt::Error("an empty IR".into()), None))?;
        if let Some(h) = stage1_refusal(&source, &ir, options.profile) {
            return Err((h, None));
        }
        if options.limits.memory.is_some() && !xdm::metered::installed() {
            return Err((Halt::Unsupported { what: "a memory ceiling".into(), detail: format!("{}: the program's allocator is not xdm::metered::Counting", xpath_ir::ctx::QUOTA_MEMORY) }, None));
        }
        let namespaces = form_namespaces(&source);
        let st = FmState { rng: options.random_seed.unwrap_or_else(entropy_seed), ..FmState::default() };
        let mut fm = FormModel {
            ir,
            source,
            store: Store::default(),
            models: Vec::new(),
            namespaces,
            edges: Vec::new(),
            cycle_binds: Vec::new(),
            timezone: options.timezone_minutes,
            st: RefCell::new(st),
            plans: RefCell::new(HashMap::new()),
            user: Arc::new(crate::functions::user_functions()),
            language_version: options.language_version,
            limits: options.limits,
        };
        let source_models: Vec<usize> = fm.source_subtree().into_iter().filter(|e| fm.source.name(*e) == "model" && fm.source.ns(*e) == XFORMS_NS).collect();
        let model_irs = fm.ir.named_children(root, "model");
        let mut models = Vec::new();
        for (i, m) in model_irs.iter().enumerate() {
            match fm.read_model(i, *m, source_models.get(i).copied()) {
                Ok(model) => models.push(model),
                Err(h) => return Err((h, None)),
            }
        }
        fm.models = models;
        fm.edges = fm.ir.named_children(root, "edge").into_iter().map(|e| (fm.ir.attr(e, "from").unwrap_or_default(), fm.ir.attr(e, "to").unwrap_or_default(), fm.ir.attr(e, "aspect").unwrap_or_default())).collect();
        fm.cycle_binds = fm.ir.named_children(root, "warning").into_iter().filter_map(|w| fm.ir.attr(w, "bind")).collect();
        match fm.initialize_form() {
            Ok(()) => Ok(fm),
            Err(h) => Err((h, Some(Box::new(fm)))),
        }
    }

    fn source_subtree(&self) -> Vec<usize> {
        match self.source.root_element() {
            Some(r) => {
                let mut v = vec![r];
                v.extend(self.source.descendants(r));
                v
            }
            None => Vec::new(),
        }
    }

    fn read_model(&mut self, index: usize, model_ir: usize, source_model: Option<usize>) -> R<Model> {
        let mut binds = Vec::new();
        let mut mips = Vec::new();
        let mut top = Vec::new();
        for b in self.ir.named_children(model_ir, "bind") {
            let i = self.read_bind(b, &mut binds, &mut mips)?;
            top.push(i);
        }
        let source_instances: Vec<usize> = source_model.map(|m| self.source.element_children(m).into_iter().filter(|e| self.source.name(*e) == "instance" && self.source.ns(*e) == XFORMS_NS).collect()).unwrap_or_default();
        let mut instances = Vec::new();
        for (k, inst_ir) in self.ir.named_children(model_ir, "instance").into_iter().enumerate() {
            // the oracle pairs IR and source instances by position (LOOP … FOR … IN)
            let Some(&src) = source_instances.get(k) else { break };
            let doc = match self.initial_instance_document(src) {
                Ok(d) => Some(d),
                Err(Some(link)) => {
                    self.st.borrow_mut().failed_links.push((index, link));
                    None
                }
                Err(None) => None,
            };
            instances.push(Instance { key: self.ir.attr(inst_ir, "key").unwrap_or_default(), id: self.ir.attr(inst_ir, "id"), ir: Some(inst_ir), doc });
        }
        Ok(Model {
            key: self.ir.attr(model_ir, "key").unwrap_or_default(),
            id: self.ir.attr(model_ir, "id"),
            ir: model_ir,
            source: source_model,
            binds,
            top,
            mips,
            instances: RefCell::new(instances),
            st: RefCell::new(ModelState { full_recalc: true, ..Default::default() }),
        })
    }

    /// READ-BIND, with CHECK-BIND-LENS its one door; pre-order into BINDS.
    fn read_bind(&self, b: usize, binds: &mut Vec<Bind>, mips: &mut Vec<Mip>) -> R<usize> {
        let lens = self.ir.attr(b, "lens").unwrap_or_else(|| "xml-text".into());
        let key = self.ir.attr(b, "key").unwrap_or_default();
        if lens != "xml-text" {
            return Err(Halt::Lens { bind: key, lens });
        }
        let at = binds.len();
        let mut my_mips = Vec::new();
        for m in self.ir.named_children(b, "mip") {
            my_mips.push(mips.len());
            mips.push(Mip {
                bind: key.clone(),
                aspect: self.ir.attr(m, "aspect").unwrap_or_default(),
                expr: self.ir.attr(m, "expr").unwrap_or_default(),
                dynamic: self.ir.is(m, "dynamic", "true") || !self.ir.named_children(m, "dynamic").is_empty(),
                reads: self.ir.named_children(m, "read").into_iter().filter(|r| !self.ir.is(*r, "self", "true")).map(|r| parse_path(&self.ir.attr(r, "p").unwrap_or_default())).collect(),
                indexes: self.ir.named_children(m, "index").into_iter().filter_map(|i| self.ir.attr(i, "repeat")).collect(),
            });
        }
        binds.push(Bind { key: key.clone(), nodeset: self.ir.attr(b, "nodeset"), ty: self.ir.attr(b, "type"), ir: b, mips: my_mips, children: Vec::new() });
        let mut kids = Vec::new();
        for c in self.ir.named_children(b, "bind") {
            kids.push(self.read_bind(c, binds, mips)?);
        }
        binds[at].children = kids;
        Ok(at)
    }

    /// INITIAL-INSTANCE-DOCUMENT: the inline child (a src or resource is a
    /// link this FormModel has no base to traverse: Err(Some(uri))).
    fn initial_instance_document(&self, src: usize) -> Result<NodeId, Option<String>> {
        if let Some(uri) = self.source.attr(src, "src") {
            return Err(Some(uri));
        }
        if let Some(child) = self.source.element_children(src).first() {
            let e = self.store.copy_from_xdm(self.source.node(*child), true);
            let doc = self.store.new_document();
            self.store.append_child(doc, e);
            return Ok(doc);
        }
        if let Some(uri) = self.source.attr(src, "resource") {
            return Err(Some(uri));
        }
        Err(None)
    }

    // ------------------------------------------------------------ lookups

    pub fn ir_root(&self) -> usize {
        self.ir.root_element().expect("the IR's element")
    }

    pub fn find_model(&self, key: Option<&str>) -> Option<usize> {
        let key = key?;
        self.models.iter().position(|m| m.key == key)
    }

    pub fn find_bind(&self, key: &str) -> Option<(usize, usize)> {
        for (mi, m) in self.models.iter().enumerate() {
            if let Some(bi) = m.binds.iter().position(|b| b.key == key) {
                return Some((mi, bi));
            }
        }
        None
    }

    pub fn default_root(&self, model: usize) -> Option<NodeId> {
        let doc = self.models[model].instances.borrow().first().and_then(|i| i.doc)?;
        self.store.document_element(doc)
    }

    /// The (model, instance index) whose document holds NODE (NODE-INSTANCE).
    pub fn node_instance(&self, node: NodeId) -> Option<(usize, usize)> {
        let root = self.store.root(node);
        for (mi, m) in self.models.iter().enumerate() {
            if let Some(ii) = m.instances.borrow().iter().position(|i| i.doc == Some(root)) {
                return Some((mi, ii));
            }
        }
        None
    }

    pub fn node_model(&self, node: Option<NodeId>) -> Option<usize> {
        node.and_then(|n| self.node_instance(n)).map(|(m, _)| m)
    }

    pub fn instance_key(&self, node: NodeId) -> Option<String> {
        self.node_instance(node).map(|(m, i)| self.models[m].instances.borrow()[i].key.clone())
    }

    fn node_step(&self, n: NodeId) -> String {
        let q = format!("Q{{{}}}{}", self.store.namespace_uri(n), self.store.local_name(n));
        if self.store.kind(n) == Kind::Attribute {
            format!("@{q}")
        } else {
            q
        }
    }

    /// NODE-PATH: (instance key, steps).
    pub fn node_path(&self, n: NodeId) -> (Option<String>, Vec<String>) {
        let mut steps = Vec::new();
        let mut x = Some(n);
        while let Some(y) = x {
            if !matches!(self.store.kind(y), Kind::Element | Kind::Attribute) {
                break;
            }
            steps.push(self.node_step(y));
            x = self.store.parent(y);
        }
        steps.reverse();
        (self.instance_key(n), steps)
    }

    // ------------------------------------------------------------ rebuild

    pub fn bind_properties(&self, model: usize, bind: usize) -> Vec<String> {
        let b = &self.models[model].binds[bind];
        let mut v = Vec::new();
        if b.ty.is_some() {
            v.push("type".to_string());
        }
        v.extend(b.mips.iter().map(|m| self.models[model].mips[*m].aspect.clone()));
        v
    }

    fn apply_bind(&self, model: usize, bind: usize, node: NodeId, context: NodeId) -> R<()> {
        for aspect in self.bind_properties(model, bind) {
            let clash = self.models[model].st.borrow().assigned.get(&node).is_some_and(|v| v.iter().any(|(a, _)| *a == aspect));
            if clash {
                let b = &self.models[model].binds[bind];
                return Err(self.raise_exception("xforms-binding-exception", Some(b.ir), &format!("bind {} sets {} on a node a prior bind set it on", b.key, aspect)));
            }
            self.models[model].st.borrow_mut().assigned.entry(node).or_default().insert(0, (aspect, bind));
        }
        let key = self.models[model].binds[bind].key.clone();
        self.models[model].st.borrow_mut().bind_nodes.entry(key).or_default().insert(0, (node, context));
        Ok(())
    }

    fn rebuild_binds(&self, model: usize, binds: &[usize], context: NodeId) -> R<()> {
        for &b in binds {
            let bind = self.models[model].binds[b].clone();
            let nodes = match &bind.nodeset {
                Some(ns) => self.fm_nodes(ns, Some(context), crate::eval::Opts { on_error: crate::eval::OnError::Binding, target: Some(bind.ir), ..Default::default() })?,
                None => vec![context],
            };
            for n in nodes {
                self.apply_bind(model, b, n, context)?;
                self.rebuild_binds(model, &bind.children, n)?;
            }
        }
        Ok(())
    }

    /// REBUILD (XForms 1.1 §4.3.1).
    pub fn rebuild(&self, model: usize) -> R<()> {
        {
            let mut st = self.models[model].st.borrow_mut();
            st.bind_nodes.clear();
            st.assigned.clear();
        }
        if let Some(root) = self.default_root(model) {
            let top = self.models[model].top.clone();
            self.rebuild_binds(model, &top, root)?;
        }
        let mut st = self.models[model].st.borrow_mut();
        for b in &self.models[model].binds {
            if let Some(v) = st.bind_nodes.get_mut(&b.key) {
                v.reverse();
            }
        }
        // ASSIGNED was pushed (newest first), as the oracle's alist is
        st.full_recalc = true;
        Ok(())
    }

    pub fn bind_node_list(&self, model: usize, key: &str) -> Vec<NodeId> {
        self.models[model].st.borrow().bind_nodes.get(key).map(|v| v.iter().map(|(n, _)| *n).collect()).unwrap_or_default()
    }

    // ------------------------------------------------------------ recalculate

    fn seeded(&self, model: usize, mip: &Mip, paths: &[(Option<String>, Vec<String>)], changed: &[NodeId]) -> bool {
        if mip.dynamic {
            return true;
        }
        if paths.iter().any(|(k, s)| mip.reads.iter().any(|(rk, pattern)| Some(rk) == k.as_ref() && steps_match(pattern, s))) {
            return true;
        }
        let ci = self.models[model].st.borrow().changed_indexes.clone();
        if mip.indexes.iter().any(|i| ci.contains(i)) {
            return true;
        }
        self.bind_node_list(model, &mip.bind).iter().any(|n| changed.contains(n))
    }

    fn find_mip(&self, model: usize, bind: &str, aspect: &str) -> Option<usize> {
        self.models[model].mips.iter().position(|m| m.bind == bind && m.aspect == aspect)
    }

    fn close_over_edges(&self, model: usize, pertinent: Vec<usize>) -> Vec<usize> {
        let mut set = pertinent.clone();
        let mut work = pertinent;
        if !set.is_empty() {
            for (from, to, aspect) in &self.edges {
                if from == "*" {
                    if let Some(m) = self.find_mip(model, to, aspect) {
                        if !set.contains(&m) {
                            set.push(m);
                            work.push(m);
                        }
                    }
                }
            }
        }
        while let Some(mip) = work.pop() {
            let m = &self.models[model].mips[mip];
            if m.aspect == "calculate" {
                for (from, to, aspect) in &self.edges {
                    if *from == m.bind {
                        if let Some(x) = self.find_mip(model, to, aspect) {
                            if !set.contains(&x) {
                                set.push(x);
                                work.push(x);
                            }
                        }
                    }
                }
            }
        }
        set
    }

    fn order_calculates(&self, model: usize, calculates: Vec<usize>) -> R<Vec<usize>> {
        let mips = &self.models[model].mips;
        let keys: Vec<&str> = calculates.iter().map(|c| mips[*c].bind.as_str()).collect();
        let deps: Vec<(usize, Vec<String>)> = calculates
            .iter()
            .map(|c| {
                let mut d: Vec<String> = Vec::new();
                for (from, to, aspect) in &self.edges {
                    if *to == mips[*c].bind && aspect == "calculate" && keys.contains(&from.as_str()) && !d.contains(from) {
                        d.push(from.clone());
                    }
                }
                (*c, d)
            })
            .collect();
        let mut done: Vec<String> = Vec::new();
        let mut order: Vec<usize> = Vec::new();
        loop {
            let ready = deps.iter().find(|(c, d)| !order.contains(c) && d.iter().all(|k| done.contains(k)));
            let Some((c, _)) = ready else { break };
            order.push(*c);
            done.push(mips[*c].bind.clone());
        }
        let left: Vec<usize> = calculates.iter().copied().filter(|c| !order.contains(c)).collect();
        if left.iter().any(|c| self.cycle_binds.contains(&mips[*c].bind)) {
            let names: Vec<&str> = left.iter().map(|c| mips[*c].bind.as_str()).collect();
            return Err(self.raise_exception("xforms-compute-exception", Some(self.models[model].ir), &format!("a cycle of calculates through {}", names.join(", "))));
        }
        order.extend(left);
        Ok(order)
    }

    fn pertinent_computes(&self, model: usize) -> R<Vec<usize>> {
        let all: Vec<usize> = (0..self.models[model].mips.len()).collect();
        let (full, changed) = {
            let st = self.models[model].st.borrow();
            (st.full_recalc, st.changed.clone())
        };
        let set = if full {
            all.clone()
        } else {
            let paths = self.changed_paths(&changed);
            let seed: Vec<usize> = all.iter().copied().filter(|m| self.seeded(model, &self.models[model].mips[*m], &paths, &changed)).collect();
            self.close_over_edges(model, seed)
        };
        let ordered: Vec<usize> = all.into_iter().filter(|m| set.contains(m)).collect();
        let calcs: Vec<usize> = ordered.iter().copied().filter(|m| self.models[model].mips[*m].aspect == "calculate").collect();
        let mut out = self.order_calculates(model, calcs)?;
        out.extend(ordered.into_iter().filter(|m| self.models[model].mips[*m].aspect != "calculate"));
        Ok(out)
    }

    fn changed_paths(&self, nodes: &[NodeId]) -> Vec<(Option<String>, Vec<String>)> {
        let mut out: Vec<(Option<String>, Vec<String>)> = Vec::new();
        for n in nodes {
            let p = self.node_path(*n);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// COMPUTED-VALUE: a calculate's string, any other aspect's boolean,
    /// under the XForms 2.0 stand-in policy.
    fn computed_value(&self, model: usize, mip: &Mip, node: NodeId, position: usize, size: usize) -> R<Computed> {
        use crate::eval::{OnError, Opts};
        let stand_in = match mip.aspect.as_str() {
            "calculate" | "initial" => Some(Computed::Str(String::new())),
            "relevant" | "constraint" => Some(Computed::Bool(false)),
            "readonly" | "required" => Some(Computed::Bool(true)),
            _ => None,
        };
        let on_error = if stand_in.is_some() { OnError::Signal } else { OnError::Compute };
        let opts = Opts { position, size, model: Some(model), on_error, ..Default::default() };
        let r = if mip.aspect == "calculate" { self.fm_string_signal(&mip.expr, Some(node), opts).map(|v| v.map(Computed::Str)) } else { self.fm_boolean_signal(&mip.expr, Some(node), opts).map(|v| v.map(Computed::Bool)) };
        match r? {
            Some(v) => Ok(v),
            None => Ok(stand_in.expect("a failure is signalled only under a stand-in")),
        }
    }

    fn compute(&self, model: usize, mip_index: usize) -> R<()> {
        let mip = self.models[model].mips[mip_index].clone();
        let entries = self.models[model].st.borrow().bind_nodes.get(&mip.bind).cloned().unwrap_or_default();
        let size = entries.len();
        for (k, (node, _)) in entries.into_iter().enumerate() {
            match self.computed_value(model, &mip, node, k + 1, size)? {
                Computed::Str(s) => {
                    self.write_node_value(node, &s)?;
                }
                Computed::Bool(b) => {
                    let mut st = self.models[model].st.borrow_mut();
                    let l = st.local.entry(node).or_default();
                    l.retain(|(a, _)| *a != mip.aspect);
                    l.push((mip.aspect.clone(), b));
                }
            }
        }
        Ok(())
    }

    /// RECALCULATE (XForms 1.1 §4.3.2, Appendix C).
    pub fn recalculate(&self, model: usize) -> R<()> {
        let full = self.models[model].st.borrow().full_recalc;
        let computes = self.pertinent_computes(model)?;
        let mips = &self.models[model].mips;
        let calculates: Vec<usize> = computes.iter().copied().filter(|m| mips[*m].aspect == "calculate").collect();
        let others: Vec<usize> = computes.iter().copied().filter(|m| !calculates.contains(m)).collect();
        {
            let mut st = self.models[model].st.borrow_mut();
            if full {
                st.local.clear();
            }
            st.changed.clear();
            st.changed_indexes.clear();
            st.full_recalc = false;
        }
        for m in &calculates {
            self.compute(model, *m)?;
        }
        let calculated = self.models[model].st.borrow().changed.clone();
        for m in 0..mips.len() {
            if mips[m].aspect != "calculate" && (others.contains(&m) || self.bind_node_list(model, &mips[m].bind).iter().any(|n| calculated.contains(n))) {
                self.compute(model, m)?;
            }
        }
        self.models[model].st.borrow_mut().changed.clear();
        Ok(())
    }

    // ------------------------------------------------------------ values

    /// WRITE-NODE-VALUE (XForms 1.1 §10.2).
    pub fn write_node_value(&self, node: NodeId, value: &str) -> R<()> {
        let old = self.store.string_value(node);
        if old != value {
            match self.store.kind(node) {
                Kind::Element => {
                    if !self.store.element_children(node).is_empty() {
                        return Err(self.raise_exception("xforms-binding-exception", None, "setvalue on an element with element children"));
                    }
                    let texts = self.store.children(node);
                    if texts.len() == 1 && self.store.kind(texts[0]) == Kind::Text && !value.is_empty() {
                        self.store.set_value(texts[0], value);
                    } else {
                        let kids = if value.is_empty() { Vec::new() } else { vec![self.store.new_text(value)] };
                        self.store.replace_children(node, kids);
                    }
                }
                Kind::Attribute | Kind::Text => self.store.set_value(node, value),
                Kind::Document => return Err(self.raise_exception("xforms-binding-exception", None, "setvalue on the root node")),
                _ => return Err(Halt::Error("ECASE: a node kind setvalue does not write".into())),
            }
            self.note_value_change(node);
        }
        Ok(())
    }

    fn note_value_change(&self, node: NodeId) {
        if let Some(m) = self.node_model(Some(node)) {
            let mut st = self.models[m].st.borrow_mut();
            if !st.changed.contains(&node) {
                st.changed.insert(0, node);
            }
        }
        self.record_change(Change::Value(node));
    }

    // ------------------------------------------------------------ MIPs

    fn assigning_bind(&self, model: usize, node: NodeId, aspect: &str) -> Option<usize> {
        self.models[model].st.borrow().assigned.get(&node).and_then(|v| v.iter().find(|(a, _)| a == aspect).map(|(_, b)| *b))
    }

    fn local_property(&self, model: usize, node: NodeId, aspect: &str, default: bool) -> bool {
        if self.assigning_bind(model, node, aspect).is_some() {
            if let Some((_, v)) = self.models[model].st.borrow().local.get(&node).and_then(|l| l.iter().find(|(a, _)| a == aspect)) {
                return *v;
            }
        }
        default
    }

    fn local_readonly(&self, model: usize, node: NodeId) -> bool {
        let default = self.assigning_bind(model, node, "calculate").is_some();
        self.local_property(model, node, "readonly", default)
    }

    pub fn relevant_p(&self, node: NodeId) -> bool {
        match self.node_model(Some(node)) {
            None => true,
            Some(m) => std::iter::once(node).chain(self.store.ancestors(node)).all(|n| self.local_property(m, n, "relevant", true)),
        }
    }

    pub fn readonly_p(&self, node: NodeId) -> bool {
        match self.node_model(Some(node)) {
            None => false,
            Some(m) => std::iter::once(node).chain(self.store.ancestors(node)).any(|n| self.local_readonly(m, n)),
        }
    }

    pub fn required_p(&self, node: NodeId) -> bool {
        match self.node_model(Some(node)) {
            None => false,
            Some(m) => self.local_property(m, node, "required", false),
        }
    }

    // ------------------------------------------------------------ revalidate

    fn type_valid(&self, node: NodeId, eqname: &str) -> TypeOk {
        let close = eqname.find('}').unwrap_or(1);
        let uri = &eqname[2.min(eqname.len())..close];
        let local = &eqname[(close + 1).min(eqname.len())..];
        let value = self.store.string_value(node);
        let xforms_only = XFORMS_ONLY_TYPES.iter().find(|(l, _)| *l == local);
        if uri == XFORMS_NS && value.is_empty() {
            return TypeOk::Yes;
        }
        if let (true, Some((_, pattern))) = (uri == XFORMS_NS, xforms_only) {
            return if crate::eval::regex_matches(&value, pattern) { TypeOk::Yes } else { TypeOk::No };
        }
        if uri == XSD_NS || uri == XFORMS_NS {
            if matches!(local, "anyType" | "anySimpleType" | "string") {
                return TypeOk::Yes;
            }
            return match crate::eval::castable(&value, local) {
                Some(true) => TypeOk::Yes,
                Some(false) => TypeOk::No,
                None => TypeOk::Unknown,
            };
        }
        TypeOk::Unknown
    }

    fn xsi_type(&self, node: NodeId) -> Option<String> {
        if self.store.kind(node) != Kind::Element {
            return None;
        }
        let a = self.store.attributes(node).into_iter().find(|a| self.store.local_name(*a) == "type" && self.store.namespace_uri(*a).contains("XMLSchema-instance"))?;
        let q = self.store.string_value(a);
        let (uri, local) = match q.split_once(':') {
            Some((p, l)) => (self.store.in_scope_namespaces(node).into_iter().find(|(pp, _)| pp == p).map(|(_, u)| u).unwrap_or_default(), l.to_string()),
            None => (String::new(), q.clone()),
        };
        Some(format!("Q{{{uri}}}{local}"))
    }

    pub fn node_types(&self, model: usize, node: NodeId) -> Vec<String> {
        if self.store.kind(node) == Kind::Element && !self.store.element_children(node).is_empty() {
            return Vec::new();
        }
        let mut v = Vec::new();
        if let Some(b) = self.assigning_bind(model, node, "type") {
            if let Some(t) = &self.models[model].binds[b].ty {
                v.push(t.clone());
            }
        }
        if let Some(t) = self.xsi_type(node) {
            v.push(t);
        }
        v
    }

    fn compute_validity(&self, model: usize, node: NodeId) -> R<bool> {
        if !self.local_property(model, node, "constraint", true) {
            return Ok(false);
        }
        if self.local_property(model, node, "required", false) && self.store.string_value(node).is_empty() {
            return Ok(false);
        }
        for ty in self.node_types(model, node) {
            match self.type_valid(node, &ty) {
                TypeOk::Yes => {}
                TypeOk::No => return Ok(false),
                TypeOk::Unknown => {
                    self.models[model].st.borrow_mut().unknown_types.insert(node, ty.clone());
                    return unsupported("a type no built-in names (an author schema's)", ty);
                }
            }
        }
        Ok(true)
    }

    fn compute_validity_state(&self, model: usize, node: NodeId) -> R<Validity> {
        // no schema: COMPUTE-VALIDITY's two (a schema is refused at
        // construction, CHECK-SCHEMA-LINKS's door here)
        Ok(if self.compute_validity(model, node)? { Validity::Valid } else { Validity::Invalid })
    }

    pub fn instance_nodes(&self, model: usize) -> Vec<NodeId> {
        let docs: Vec<NodeId> = self.models[model].instances.borrow().iter().filter_map(|i| i.doc).collect();
        let mut out = Vec::new();
        for d in docs {
            for e in self.store.subtree_elements(d) {
                out.push(e);
                out.extend(self.store.attributes(e));
            }
        }
        out
    }

    /// REVALIDATE (XForms 1.1 §4.3.3).
    pub fn revalidate(&self, model: usize) -> R<()> {
        {
            let mut st = self.models[model].st.borrow_mut();
            st.validity.clear();
            st.unknown_types.clear();
        }
        for node in self.instance_nodes(model) {
            let v = self.compute_validity_state(model, node)?;
            self.models[model].st.borrow_mut().validity.insert(node, v);
        }
        Ok(())
    }

    pub fn validity(&self, node: NodeId) -> R<Validity> {
        match self.node_model(Some(node)) {
            None => Ok(Validity::Valid),
            Some(m) => {
                let v = self.models[m].st.borrow().validity.get(&node).copied();
                match v {
                    Some(v) => Ok(v),
                    None => self.compute_validity_state(m, node),
                }
            }
        }
    }

    pub fn valid_p(&self, node: NodeId) -> R<bool> {
        Ok(self.validity(node)? == Validity::Valid)
    }

    pub fn node_state(&self, node: NodeId) -> R<NodeState> {
        let model = self.node_model(Some(node));
        Ok(NodeState {
            relevant: self.relevant_p(node),
            readonly: self.readonly_p(node),
            required: self.required_p(node),
            valid: self.valid_p(node)?,
            validity: self.validity(node)?,
            ty: model.and_then(|m| self.node_types(m, node).into_iter().next()),
        })
    }

    // ------------------------------------------------------------ read surface

    /// FORM-MODEL-HALTED-P: the host's reader of the halted state (cl
    /// decision 505) — the XForms exception event a fatal error halted the
    /// model on, or None while it runs. A halted model still answers its
    /// probes and its scene frames; every operation is refused,
    /// [`Halt::Halted`] (decision 495). The halt is one-way from outside
    /// (cl decision 528): a host cannot write the halted state, so it
    /// cannot un-halt a model.
    ///
    /// ```compile_fail
    /// fn unhalt(fm: &weft_xforms::FormModel) {
    ///     fm.st.borrow_mut().halted_on = None;
    /// }
    /// ```
    pub fn halted(&self) -> Option<String> {
        self.st.borrow().halted_on.clone()
    }

    pub fn bind_nodes_in(&self, key: &str, within: Option<NodeId>) -> R<Vec<NodeId>> {
        let Some((m, _)) = self.find_bind(key) else { return unsupported("no bind", key) };
        let entries = self.models[m].st.borrow().bind_nodes.get(key).cloned().unwrap_or_default();
        Ok(entries.into_iter().filter(|(n, c)| within.is_none_or(|i| *c == i || self.store.ancestors(*n).contains(&i) || *n == i)).map(|(n, _)| n).collect())
    }

    pub fn form_model_value(&self, key: &str) -> R<Option<String>> {
        Ok(self.bind_nodes_in(key, None)?.first().map(|n| self.store.string_value(*n)))
    }

    /// PROBE-CONTEXT, with neither model, instance nor context given.
    pub fn probe_context(&self) -> (Option<NodeId>, usize) {
        (self.default_root(0), 0)
    }

    /// FORM-MODEL-EVAL: EXPR in PROBE-CONTEXT's context, a host's probe. A
    /// failure is [`Halt::Probe`], the host's alone: no exception is
    /// dispatched into the form, which keeps running (decision 459). A
    /// halted model is still read.
    pub fn form_model_eval(&self, expr: &str) -> R<Vec<crate::eval::XItem>> {
        let (ctx, m) = self.probe_context();
        self.fm_items(expr, ctx, crate::eval::Opts { model: Some(m), on_error: crate::eval::OnError::Probe, ..Default::default() })
    }

    /// FORM-MODEL-STRING: EXPR's string as a control shows it, a host's
    /// probe as [`FormModel::form_model_eval`] is.
    pub fn form_model_string(&self, expr: &str) -> R<String> {
        let (ctx, m) = self.probe_context();
        self.fm_string(expr, ctx, crate::eval::Opts { model: Some(m), on_error: crate::eval::OnError::Probe, ..Default::default() })
    }

    /// VALIDATE: (bind key, kind) for each invalid node.
    pub fn validate(&self) -> R<Vec<(Option<String>, &'static str)>> {
        let mut out = Vec::new();
        for m in 0..self.models.len() {
            for node in self.instance_nodes(m) {
                if !self.valid_p(node)? {
                    let kind = if !self.local_property(m, node, "constraint", true) {
                        "constraint"
                    } else if self.local_property(m, node, "required", false) && self.store.string_value(node).is_empty() {
                        "required"
                    } else {
                        "type"
                    };
                    let aspect = if kind == "type" { "type" } else { kind };
                    let b = self.assigning_bind(m, node, aspect).or_else(|| self.models[m].st.borrow().assigned.get(&node).and_then(|v| v.first().map(|(_, b)| *b)));
                    out.push((b.map(|b| self.models[m].binds[b].key.clone()), kind));
                }
            }
        }
        Ok(out)
    }

    /// ELEMENT-ID (XForms 1.1 §7.10.3).
    pub fn element_id(&self, element: NodeId) -> Option<String> {
        if let Some(a) = self.store.attributes(element).into_iter().find(|a| self.store.local_name(*a) == "id" && self.store.namespace_uri(*a) == "http://www.w3.org/XML/1998/namespace") {
            return Some(self.store.string_value(a));
        }
        let model = self.node_model(Some(element))?;
        let id_type = format!("Q{{{XSD_NS}}}ID");
        let id_typed = |n: NodeId| self.node_types(model, n).contains(&id_type);
        for a in self.store.attributes(element) {
            if id_typed(a) {
                return Some(self.store.string_value(a).trim_matches(' ').to_string());
            }
        }
        if id_typed(element) {
            return Some(self.store.string_value(element).trim_matches(' ').to_string());
        }
        None
    }

    /// Record one change into the open batch (RECORD-CHANGE).
    pub fn record_change(&self, c: Change) {
        self.st.borrow_mut().batch.insert(0, c);
    }

    pub fn set_flags(&self, model: Option<usize>, flags: &[Flag]) {
        if let Some(m) = model {
            let mut st = self.models[m].st.borrow_mut();
            for f in flags {
                if !st.flags.contains(f) {
                    st.flags.insert(0, *f);
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Computed {
    Str(String),
    Bool(bool),
}

enum TypeOk {
    Yes,
    No,
    Unknown,
}

const XFORMS_ONLY_TYPES: [(&str, &str); 4] = [
    ("listItem", "^\\S+$"),
    ("listItems", "^(\\S+(\\s+\\S+)*)?$"),
    ("email", "^[A-Za-z0-9!#-'*+\\-/=?^_`{-~]+(\\.[A-Za-z0-9!#-'*+\\-/=?^_`{-~]+)*@[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?(\\.[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?)+$"),
    ("card-number", "^[0-9]{12,19}$"),
];

/// STAGE 1's REFUSALS (decision 462; the port's QUESTIONS Q6 of cl
/// plan-0240), made at model creation, before any event, each by name:
/// what the oracle runs and this FormModel would otherwise drop silently or
/// meet half way through initialization. In order: the XPath 1.0
/// compatibility profile (device engines have none); a model's XML Schema,
/// inline or by its schema attribute (the oracle partially validates, afl-fp
/// P5); an attribute value template, which the compiler makes a host binding
/// in the IR (stage 2, the authored scene). Submission is refused when used
/// (a send, a submit control), an instance's src or resource is the
/// oracle's xforms-link-exception: those are the oracle's own answers.
pub fn stage1_refusal(source: &XDoc, ir: &XDoc, profile: Profile) -> Option<Halt> {
    let refuse = |what: &str, detail: String| Some(Halt::Unsupported { what: what.into(), detail });
    if profile == Profile::XPath10Compat {
        return refuse("the XPath 1.0 compatibility profile", "XForms 1.1's own XPath 1.0 (the W3C XForms 1.1 suite's)".into());
    }
    let r = source.root_element()?;
    for m in std::iter::once(r).chain(source.descendants(r)).filter(|e| source.name(*e) == "model" && source.ns(*e) == XFORMS_NS) {
        if let Some(schemas) = source.attr(m, "schema") {
            return refuse("a model's XML Schema", schemas);
        }
        if source.element_children(m).into_iter().any(|e| source.name(e) == "schema" && source.ns(e) == XSD_NS) {
            return refuse("a model's XML Schema", "an inline xs:schema".into());
        }
    }
    let root = ir.root_element()?;
    if let Some(host) = ir.descendants(root).into_iter().find(|e| ir.name(*e) == "host") {
        return refuse("attribute value templates", format!("host {} ({})", ir.attr(host, "key").unwrap_or_default(), ir.attr(host, "element").unwrap_or_default()));
    }
    None
}

/// FORM-NAMESPACES: every prefix the form declares, outermost first wins.
fn form_namespaces(source: &XDoc) -> Vec<(String, String)> {
    let mut acc: Vec<(String, String)> = Vec::new();
    let Some(r) = source.root_element() else { return acc };
    let mut all = vec![r];
    all.extend(source.descendants(r));
    for e in all {
        for (p, u) in source.node(e).in_scope_namespaces() {
            if p.is_empty() || &*p == "xml" || acc.iter().any(|(q, _)| *q == *p) {
                continue;
            }
            acc.push((p.to_string(), u.to_string()));
        }
    }
    acc
}

/// PARSE-PATH: INSTANCE-KEY#/STEP/… as (key, steps); a braced URI may
/// hold slashes.
pub fn parse_path(p: &str) -> (String, Vec<String>) {
    let Some(hash) = p.find('#') else { return (p.to_string(), Vec::new()) };
    let key = p[..hash].to_string();
    let chars: Vec<char> = p.chars().collect();
    let hash_c = p[..hash].chars().count();
    let mut steps = Vec::new();
    let mut depth = 0i32;
    let mut start = hash_c + 2;
    for i in start..chars.len() {
        match chars[i] {
            '{' => depth += 1,
            '}' => depth -= 1,
            '/' if depth == 0 => {
                steps.push(chars[start..i].iter().collect());
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < chars.len() {
        steps.push(chars[start..].iter().collect());
    }
    (key, steps)
}

fn step_match(x: &str, y: &str) -> bool {
    x == y || (x == "*" && !y.starts_with('@')) || (x == "@*" && y.starts_with('@'))
}

/// STEPS-MATCH: a compiled pattern (`**' any number of steps).
pub fn steps_match(pattern: &[String], steps: &[String]) -> bool {
    match pattern.first() {
        None => steps.is_empty(),
        Some(p) if p == "**" => steps_match(&pattern[1..], steps) || (!steps.is_empty() && steps_match(pattern, &steps[1..])),
        Some(p) => !steps.is_empty() && step_match(p, &steps[0]) && steps_match(&pattern[1..], &steps[1..]),
    }
}
