//! The host's XPath (plan-0213 S2): compile an XPath 3.1 expression — or,
//! asked for, an XPath 4.0 one (cl plan-0336) — once against an explicit
//! static context, evaluate it many times — from any
//! thread — over documents parsed from text or bytes, with external
//! variables, to typed results; errors carry their W3C codes. The front
//! end is crates/xpath-parse (the CL engine's parser, hand-written), the
//! back end xpath-ir's plan and evaluator, unchanged.
//!
//! - [`StaticContext`]: the statically known namespaces, the default
//!   element namespace, the variables in scope, the host's functions, the
//!   [`LanguageVersion`] the text is read under;
//! - [`XPath::compile`]: text to a reusable, `Send + Sync` handle;
//! - [`XPath::evaluate`]: the handle, a context item and variables to a
//!   sequence of [`Item`]s;
//! - [`Document`] and [`Node`]: XML parsed once, its nodes as handles;
//! - [`HostFunction`]: a function the host implements, callable from
//!   XPath by its expanded name (a declared function of the static context,
//!   the door an XQuery module's functions use, plan-0032; its body an
//!   `Expr::Ext` calling the host, plan-0039's door);
//! - [`Limits`]: the host's step budget, deadline and memory ceiling for
//!   an evaluation (cl plan-0445), none by default
//!   ([`StaticContext::set_limits`], [`XPath::evaluate_limited`]); a limit
//!   reached is [`XPathError::Quota`];
//! - [`HostPool`]: the host guard, admission reservation (cl plan-0526):
//!   [`XPath::evaluate_reserved`] reserves the evaluation's ceiling before
//!   it starts and releases it after; no room is [`XPathError::Host`].
//!
//! THE STACK. An evaluation's recursion is the expression's: a function
//! item recursing some 10,000-30,000 deep filled [`STACK`] and aborted the
//! process (cl plan-0445 S1). So every evaluation on a thread of this
//! library's is held to [`STACK`] less [`STACK_MARGIN`] — the one limit
//! set without the host asking, since past it is no answer but the
//! process's end — refused [`XPathError::Quota`] `quota-stack'. On
//! wasm32-wasip1 the evaluation runs on the caller's stack, whose size this
//! library does not know, and no stack limit is set.
//!
//! THE HEAP. This library installs xdm's counting allocator
//! ([`xdm::metered::Counting`]) as the program's, so a memory ceiling reads
//! what the evaluation's thread holds.
//!
//! THREADS. A compiled handle is plain data. Documents are not (xdm is
//! `Rc`), so every evaluation and every touch of a document or a node
//! runs under one process-wide lock ([`kernel`]): evaluations from many
//! threads are correct, and serialized. Each compile and evaluation runs
//! on a thread of its own with a [`STACK`]-sized stack (the parser's and
//! the evaluator's recursion are the expression's depth), unless it is
//! called from inside an evaluation (a host function), where it runs in
//! place.

pub mod kernel;
mod values;

uniffi::setup_scaffolding!();

use kernel::{lock, Locked};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use xpath_ir::ctx::Dyn;
use xpath_ir::plan::{self, CompileError, Plan};
use xpath_ir::xqeval::UserFn;

pub use values::{Item, ItemSequence, MapEntry, Variable};

/// The stack each compile and evaluation runs on: the parser's descent is
/// about 4 KB a nesting level in a release build (xpath-parse's
/// tests/depth.rs; MAX_DEPTH 1000), the evaluator's deeper. Reserved, not
/// committed: a thread's stack is touched only as deep as it is used.
pub const STACK: usize = 64 << 20;

/// The stack an evaluation leaves unused below its limit ([`STACK`] less
/// this): what one step's own frames and a function's own recursion
/// (serializing, comparing a deep tree) may still take after the meter's
/// last look.
pub const STACK_MARGIN: usize = 8 << 20;

#[global_allocator]
static METER: xdm::metered::Counting = xdm::metered::Counting;

thread_local! {
    // the top of the stack of this library's evaluation thread (on_stack),
    // 0 on any other thread
    static STACK_TOP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub const FN_NS: &str = "http://www.w3.org/2005/xpath-functions";

/// Why an expression did not compile or evaluate.
#[derive(Clone, Debug, PartialEq, uniffi::Error)]
pub enum XPathError {
    /// A static error: the expression is not XPath 3.1 (or 4.0, asked
    /// for: [`LanguageVersion`]) (XPST0003), names
    /// an unbound prefix (XPST0081), an undeclared variable (XPST0008), an
    /// unknown function (XPST0017), an unknown type (XPST0051) …
    Static { code: String, message: String },
    /// A dynamic or type error raised while evaluating (FOAR0001,
    /// XPTY0004, FORG0001 …), or by a host function with its own code.
    Dynamic { code: String, message: String },
    /// A form this port does not evaluate yet, or an input it cannot take
    /// (a function item as a variable's value).
    Unsupported { message: String },
    /// A limit reached (cl plan-0445): CODE XPDY0130, XPath 3.1 §2.3.1's
    /// `implementation-dependent limit'; QUOTA its name, this library's —
    /// `quota-steps', `quota-deadline', `quota-memory', `quota-stack'. Once
    /// reached, every later step of the evaluation is refused, so no
    /// try/catch in the expression outlives it.
    Quota { code: String, quota: String, message: String },
    /// The HOST's refusal (cl plan-0526, decision 859): the [`HostPool`]
    /// an evaluation reserves from had no room, so it was not started —
    /// `quota-host: …; the machine is busy, retry'. Not a limit the
    /// evaluation reached: no code, no XPDY0130; RETRYABLE, the same
    /// evaluation admitted once the pool has room.
    Host { message: String, retryable: bool },
}

impl XPathError {
    pub fn code(&self) -> &str {
        match self {
            XPathError::Static { code, .. } | XPathError::Dynamic { code, .. } | XPathError::Quota { code, .. } => code,
            XPathError::Unsupported { .. } | XPathError::Host { .. } => "",
        }
    }

    fn of_static(e: xdm::XdmError) -> XPathError {
        XPathError::Static { code: e.code, message: e.message }
    }

    fn of_dynamic(e: xdm::XdmError) -> XPathError {
        XPathError::Dynamic { code: e.code, message: e.message }
    }
}

impl std::fmt::Display for XPathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            XPathError::Static { code, message } | XPathError::Dynamic { code, message } => write!(f, "[{code}] {message}"),
            XPathError::Unsupported { message } => write!(f, "unsupported: {message}"),
            XPathError::Quota { code, message, .. } => write!(f, "[{code}] {message}"),
            XPathError::Host { message, .. } => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for XPathError {}

/// The language generation an expression is read under (cl plan-0336, the
/// API cl plan-0325's R2 proposed): xpath-parse's [`xpath_parse::Generation`],
/// the engine's CK:*LANGUAGE-VERSION* :3.1 or :4.0. XPath 3.1 by default.
///
/// The choice is the PARSER'S: under 4.0 a text reads to the engine's 4.0
/// IR (cl plan-0230's census parts 0 cells there, plan-0325; cl plan-0325
/// R3's five productions since cl plan-0341), and what of that IR xpath-ir's
/// planner does not evaluate yet is refused as [`XPathError::Unsupported`]
/// (tests/language_version.rs, tests/xpath40_eval.rs: focus functions,
/// keyword arguments, QName literals, keyless map entries, enum, record and
/// choice types are evaluated since cl plan-0341). The same choice sets xpath-ir's own 4.0
/// (xp40, as its qt4 band does): F&O 4.0's function rows — a function the
/// kernel has no body for is Unsupported too (`missing function') — and
/// its signatures and coercion, the implicit casting table among them, and
/// the engine's two 4.0 comparison rules (CK:*IMPLEMENTED-40-RULES*, cl
/// plan-0341): `0.1e0 eq 0.1' is false under 4.0, as the engine's 4.0 says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum LanguageVersion {
    #[default]
    Xpath31,
    Xpath40,
}

impl From<LanguageVersion> for xpath_parse::Generation {
    fn from(v: LanguageVersion) -> xpath_parse::Generation {
        match v {
            LanguageVersion::Xpath31 => xpath_parse::Generation::Xpath31,
            LanguageVersion::Xpath40 => xpath_parse::Generation::Xpath40,
        }
    }
}

/// A host function that failed in a way its own binding cannot say (an
/// exception of the wrong type, a panic in the foreign code): FOER0000,
/// fn:error's unspecified error.
impl From<uniffi::UnexpectedUniFFICallbackError> for XPathError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> XPathError {
        XPathError::Dynamic { code: "FOER0000".into(), message: format!("a host function failed: {}", e.reason) }
    }
}

/// A function the host implements: its arguments, each a sequence, in
/// order; its result a sequence, or an error with the host's code.
#[uniffi::export(with_foreign)]
pub trait HostFunction: Send + Sync {
    fn call(&self, arguments: Vec<ItemSequence>) -> Result<Vec<Item>, XPathError>;
}

struct HostDecl {
    uri: String,
    prefix: Option<String>,
    local: String,
    arity: usize,
    function: Arc<dyn HostFunction>,
}

#[derive(Default)]
struct StaticInner {
    namespaces: Vec<(String, String)>,
    default_element_namespace: String,
    variables: Vec<String>,
    functions: Vec<HostDecl>,
    language_version: LanguageVersion,
    limits: Limits,
}

/// The host's limits on one evaluation (cl plan-0445, decision 717(c)):
/// None, no limit — the default. STEPS: evaluations of an expression;
/// DEADLINE_MS: wall time from the evaluation's start; MEMORY_BYTES: heap
/// held by the evaluation's thread above its level at the start. Each
/// reached is [`XPathError::Quota`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct Limits {
    pub steps: Option<u64>,
    pub deadline_ms: Option<u64>,
    pub memory_bytes: Option<u64>,
}

impl Limits {
    /// xpath-ir's quota for these limits, and the stack's where this thread
    /// is the library's own.
    fn quota(&self) -> xpath_ir::ctx::Quota {
        let top = STACK_TOP.with(std::cell::Cell::get);
        xpath_ir::ctx::Quota {
            steps: self.steps,
            deadline: self.deadline_ms.map(std::time::Duration::from_millis),
            memory: self.memory_bytes,
            stack: (top != 0).then_some(xpath_ir::ctx::StackLimit { top, bytes: STACK - STACK_MARGIN }),
        }
    }
}

/// A reservation's answer (cl plan-0526): granted, or the pool has no room
/// and the host is to wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Reservation {
    Granted,
    Wait,
}

impl From<xpath_ir::ctx::Reservation> for Reservation {
    fn from(r: xpath_ir::ctx::Reservation) -> Reservation {
        match r {
            xpath_ir::ctx::Reservation::Granted => Reservation::Granted,
            xpath_ir::ctx::Reservation::Wait => Reservation::Wait,
        }
    }
}

/// THE HOST GUARD (cl plan-0526, decision 859): a pool of bytes the host
/// sizes for the evaluations it runs at once, as the CL engine's pool is
/// (DOM's HOST-POOL). [`XPath::evaluate_reserved`] reserves an evaluation's
/// memory ceiling before it starts and releases it after; past the pool it
/// is refused [`XPathError::Host`], or waits. A host may also reserve and
/// release by hand ([`HostPool::reserve`], [`HostPool::release`]). Shared
/// between threads.
#[derive(Debug, uniffi::Object)]
pub struct HostPool {
    pool: xpath_ir::ctx::HostPool,
}

#[uniffi::export]
impl HostPool {
    /// A pool of BYTES.
    #[uniffi::constructor]
    pub fn new(bytes: u64) -> Arc<HostPool> {
        Arc::new(HostPool { pool: xpath_ir::ctx::HostPool::new(bytes) })
    }

    /// The bytes the pool grants in all.
    pub fn capacity(&self) -> u64 {
        self.pool.capacity()
    }

    /// The bytes reserved now.
    pub fn reserved(&self) -> u64 {
        self.pool.reserved()
    }

    /// Reserve BYTES: Granted while the pool has room, else Wait — or,
    /// with WAIT, block until a release makes room.
    pub fn reserve(&self, bytes: u64, wait: bool) -> Reservation {
        self.pool.reserve(bytes, wait).into()
    }

    /// Release BYTES reserved, waking every host waiting to reserve.
    pub fn release(&self, bytes: u64) {
        self.pool.release(bytes)
    }
}

/// The static context an expression is compiled in: XPath's predeclared
/// prefixes (fn, xs, map, array, math, err, xml) and what the host adds.
#[derive(Default, uniffi::Object)]
pub struct StaticContext {
    inner: Mutex<StaticInner>,
}

/// A name the host writes: `local', `prefix:local' (in the context's
/// namespaces) or `Q{uri}local'.
fn expanded(name: &str, namespaces: &[(String, String)]) -> Result<(String, Option<String>, String), XPathError> {
    let bad = |m: String| XPathError::Static { code: "XPST0081".into(), message: m };
    if let Some(rest) = name.strip_prefix("Q{") {
        let close = rest.find('}').ok_or_else(|| XPathError::Static { code: "XPST0003".into(), message: format!("{name} is not an EQName") })?;
        return Ok((rest[..close].trim().to_string(), None, rest[close + 1..].to_string()));
    }
    match name.split_once(':') {
        Some((p, l)) => {
            let uri = namespaces.iter().rev().find(|(q, _)| q == p).map(|(_, u)| u.clone()).ok_or_else(|| bad(format!("the prefix {p} of {name} is not bound")))?;
            Ok((uri, Some(p.to_string()), l.to_string()))
        }
        None => Ok((String::new(), None, name.to_string())),
    }
}

fn predeclared() -> Vec<(String, String)> {
    plan::StaticContext::default().namespaces
}

#[uniffi::export]
impl StaticContext {
    #[uniffi::constructor]
    pub fn new() -> Arc<StaticContext> {
        Arc::new(StaticContext::default())
    }

    /// Bind PREFIX to URI (a later binding of a prefix hides an earlier
    /// one, a predeclared one included).
    pub fn add_namespace(&self, prefix: String, uri: String) {
        self.inner.lock().unwrap().namespaces.push((prefix, uri));
    }

    pub fn set_default_element_namespace(&self, uri: String) {
        self.inner.lock().unwrap().default_element_namespace = uri;
    }

    /// Read the expressions compiled in this context under VERSION (by
    /// default XPath 3.1).
    pub fn set_language_version(&self, version: LanguageVersion) {
        self.inner.lock().unwrap().language_version = version;
    }

    /// Hold every evaluation of the expressions compiled in this context to
    /// LIMITS (by default none); [`XPath::evaluate_limited`] sets an
    /// evaluation's own.
    pub fn set_limits(&self, limits: Limits) {
        self.inner.lock().unwrap().limits = limits;
    }

    /// Declare an external variable, by its name (`x`, `p:x`, `Q{u}x`):
    /// one an evaluation must then bind.
    pub fn declare_variable(&self, name: String) -> Result<(), XPathError> {
        let mut s = self.inner.lock().unwrap();
        let mut ns = predeclared();
        ns.extend(s.namespaces.iter().cloned());
        let (uri, _, local) = expanded(&name, &ns)?;
        s.variables.push(wire_name(&uri, &local));
        Ok(())
    }

    /// Register FUNCTION as NAME#ARITY, NAME in a namespace (`p:f` or
    /// `Q{u}f`; an unprefixed name would be fn:'s, which is the engine's).
    pub fn register_function(&self, name: String, arity: u32, function: Arc<dyn HostFunction>) -> Result<(), XPathError> {
        let mut s = self.inner.lock().unwrap();
        let mut ns = predeclared();
        ns.extend(s.namespaces.iter().cloned());
        let (uri, prefix, local) = expanded(&name, &ns)?;
        if uri.is_empty() || uri == FN_NS {
            return Err(XPathError::Static { code: "XQST0045".into(), message: format!("a host function needs a namespace of its own, not {name}'s") });
        }
        s.functions.retain(|f| !(f.uri == uri && f.local == local && f.arity == arity as usize));
        s.functions.push(HostDecl { uri, prefix, local, arity: arity as usize, function });
        Ok(())
    }
}

fn wire_name(uri: &str, local: &str) -> String {
    if uri.is_empty() {
        local.to_string()
    } else {
        format!("Q{{{uri}}}{local}")
    }
}

/// Run F with [`STACK`] by the host's recursion strategy (xdm::host::deep;
/// cl plan-0559) — natively a thread named `xpath', whose top the stack
/// quota measures from; on a target with no threads (wasm32-wasip1, a
/// page) the caller's stack (xquery_parser::on_stack's reason; cl
/// plan-0234) — or here when this thread is inside an evaluation already
/// (a host function's call back in).
fn on_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    if kernel::held() {
        return f();
    }
    let f = move |own: bool| {
        if own {
            STACK_TOP.with(|t| t.set(xpath_ir::ctx::stack_here()));
        }
        f()
    };
    match xdm::host::deep("xpath", STACK, f) {
        Ok(v) => v,
        Err(p) => std::panic::resume_unwind(p),
    }
}

/// A compiled expression: reusable, `Send + Sync`.
#[derive(uniffi::Object)]
pub struct XPath {
    plan: Plan,
    /// The host's functions as declared functions (Dyn::user), in the
    /// order the static context numbers them.
    user: Arc<Vec<UserFn>>,
    /// The external variables in scope, by wire name.
    variables: Vec<String>,
    namespaces: Vec<(String, String)>,
    text: String,
    /// Compiled under XPath 4.0: the evaluation's xp40 (xpath-ir's 4.0
    /// signatures and coercion), as the plan's.
    xp40: bool,
    /// The static context's limits, every evaluation's but
    /// [`XPath::evaluate_limited`]'s.
    limits: Limits,
}

#[uniffi::export]
impl XPath {
    /// TEXT read by xpath-parse under CONTEXT's language version and
    /// planned by xpath-ir in CONTEXT.
    #[uniffi::constructor]
    pub fn compile(text: String, context: Arc<StaticContext>) -> Result<Arc<XPath>, XPathError> {
        let (namespaces, default, variables, functions, gen, limits) = {
            let s = context.inner.lock().unwrap();
            let decls: Vec<(String, Option<String>, String, usize, Arc<dyn HostFunction>)> =
                s.functions.iter().map(|f| (f.uri.clone(), f.prefix.clone(), f.local.clone(), f.arity, Arc::clone(&f.function))).collect();
            (s.namespaces.clone(), s.default_element_namespace.clone(), s.variables.clone(), decls, s.language_version.into(), s.limits)
        };
        on_stack(move || {
            let ir = xpath_parse::parse_in(&text, gen).map_err(|e| XPathError::Static { code: e.code, message: e.message })?;
            // the wire's statically known namespaces: the host's first (a
            // later host binding first of all), then XPath's
            let host: Vec<(String, String)> = namespaces.iter().rev().filter(|(p, _)| !p.is_empty()).cloned().collect();
            let st = xpath_parse::statics(&host, &default);
            let json = st.ir(&ir).map_err(|u| XPathError::Unsupported { message: format!("an IR shape the wire does not carry: {}", u.0) })?;
            let ir = xpath_ir::ir::Ir::decode(&json).map_err(|e| XPathError::Unsupported { message: format!("{e:?}") })?;
            let mut sc = plan::StaticContext::default();
            sc.namespaces.extend(namespaces.iter().cloned());
            sc.default_element = default;
            sc.globals = variables.clone();
            sc.functions = functions.iter().map(|(u, _, l, k, _)| (u.clone(), l.clone(), *k)).collect();
            // xpath-ir's own 4.0 (F&O 4.0's rows, signatures and coercion;
            // set together with the Dyn's, as the qt4 band sets them)
            sc.xp40 = gen == xpath_parse::Generation::Xpath40;
            let user = functions.into_iter().map(|(uri, prefix, local, arity, function)| values::host_user_fn(uri, prefix, local, arity, function)).collect();
            let plan = plan::compile(&ir, &sc).map_err(|e| match e {
                CompileError::Static(e) => XPathError::of_static(e),
                CompileError::NotYet { bucket, key } => XPathError::Unsupported { message: format!("{bucket}: {key}") },
            })?;
            Ok(Arc::new(XPath { plan, user: Arc::new(user), variables, namespaces: sc.namespaces, text, xp40: sc.xp40, limits }))
        })
    }

    /// The expression's text, as compiled.
    pub fn text(&self) -> String {
        self.text.clone()
    }

    /// Evaluate with CONTEXT as the context item (none: the focus is
    /// absent) and VARIABLES bound; every declared variable must be bound.
    pub fn evaluate(&self, context: Option<Item>, variables: Vec<Variable>) -> Result<Vec<Item>, XPathError> {
        self.evaluate_limited(context, variables, self.limits)
    }

    /// [`XPath::evaluate`] held to LIMITS rather than the static context's.
    pub fn evaluate_limited(&self, context: Option<Item>, variables: Vec<Variable>, limits: Limits) -> Result<Vec<Item>, XPathError> {
        on_stack(move || {
            let _g = lock();
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.evaluate_locked(context, variables, limits)))
                .unwrap_or_else(|p| Err(XPathError::Unsupported { message: format!("the evaluator panicked: {}", panic_text(&p)) }))
        })
    }

    /// [`XPath::evaluate_limited`] ADMITTED BY POOL (cl plan-0526, decision
    /// 859): LIMITS' memory ceiling reserved before the evaluation starts —
    /// before its thread, its lock or its meter — and released after,
    /// whatever it answers. No room: [`XPathError::Host`], the evaluation
    /// not started — or, with WAIT, blocked until a release. LIMITS with
    /// no memory ceiling are refused: the pool's bytes are ceilings the
    /// meter enforces.
    pub fn evaluate_reserved(&self, context: Option<Item>, variables: Vec<Variable>, limits: Limits, pool: Arc<HostPool>, wait: bool) -> Result<Vec<Item>, XPathError> {
        let Some(bytes) = limits.memory_bytes else {
            return Err(XPathError::Unsupported { message: "a reserved evaluation reserves its memory ceiling, and its limits set none".into() });
        };
        let _reserved = pool.pool.admit(bytes, wait).map_err(|e| XPathError::Host { retryable: e.retryable(), message: e.to_string() })?;
        self.evaluate_limited(context, variables, limits)
    }

    /// Evaluate with DOCUMENT's root as the context item.
    pub fn evaluate_document(&self, document: Arc<Document>, variables: Vec<Variable>) -> Result<Vec<Item>, XPathError> {
        self.evaluate(Some(Item::Node { node: document.root() }), variables)
    }
}

impl XPath {
    fn evaluate_locked(&self, context: Option<Item>, variables: Vec<Variable>, limits: Limits) -> Result<Vec<Item>, XPathError> {
        let g = lock();
        let mut names = Vec::with_capacity(variables.len());
        for v in &variables {
            let (uri, _, local) = expanded(&v.name, &self.namespaces)?;
            names.push(wire_name(&uri, &local));
        }
        if let Some(missing) = self.variables.iter().find(|n| !names.contains(n)) {
            return Err(XPathError::Dynamic { code: "XPDY0002".into(), message: format!("the external variable ${missing} is declared and not bound") });
        }
        // every document an input node lives in, held for the evaluation
        let mut owners: Vec<values::Owner> = Vec::new();
        context.iter().chain(variables.iter().flat_map(|v| v.value.iter())).for_each(|i| values::owners_of(i, &mut owners));
        let trees = Arc::new(values::Trees::new(&g));
        xdm::rt::current_datetime_reset();
        let mut d = Dyn::empty();
        d.xp40.set(self.xp40);
        d.arena = Some(trees.arena(&g));
        for o in &owners {
            d.loaded.borrow_mut().insert(o.key(), o.document(&g));
        }
        *d.user.borrow_mut() = Arc::clone(&self.user);
        d.meter.arm(limits.quota()).map_err(|message| XPathError::Unsupported { message })?;
        let state = values::State { owners: owners.clone(), trees: Arc::clone(&trees) };
        let _scope = values::enter(state);
        let result = (|| {
            for (name, v) in names.into_iter().zip(&variables) {
                let seq = values::to_seq(&v.value, &d)?;
                d.globals.borrow_mut().insert(name, seq);
            }
            let item = match &context {
                None => None,
                Some(i) => {
                    let mut s = values::to_seq(std::slice::from_ref(i), &d)?;
                    Some(s.remove(0))
                }
            };
            let out = self.plan.evaluate_in(item, &d).map_err(|e| match d.meter.tripped().or_else(|| xpath_ir::ctx::quota_of(&e)) {
                Some(quota) => XPathError::Quota { code: e.code, quota: quota.into(), message: e.message },
                None => XPathError::of_dynamic(e),
            })?;
            values::from_seq(&out, &d)
        })();
        drop(d);
        result
    }
}

fn panic_text(p: &Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
}

/// A parsed XML document.
#[derive(uniffi::Object)]
pub struct Document {
    doc: Locked<Option<Rc<xdm::Document>>>,
}

#[uniffi::export]
impl Document {
    /// Parse TEXT, an XML document.
    #[uniffi::constructor]
    pub fn parse(text: String) -> Result<Arc<Document>, XPathError> {
        let g = lock();
        let doc = xdm::Document::parse(&text).map_err(|e| XPathError::Dynamic { code: e.code, message: e.message })?;
        Ok(Arc::new(Document { doc: Locked::new(Some(doc), &g) }))
    }

    /// Parse BYTES, UTF-8 (a byte order mark allowed) or UTF-16 with its
    /// byte order mark.
    #[uniffi::constructor]
    pub fn parse_bytes(bytes: Vec<u8>) -> Result<Arc<Document>, XPathError> {
        let text = xpath_ir::ctx::decode_text(&bytes).ok_or_else(|| XPathError::Dynamic { code: "FODC0002".into(), message: "the bytes are not UTF-8 or UTF-16 text".into() })?;
        Document::parse(text)
    }

    /// The document node.
    pub fn root(self: &Arc<Self>) -> Arc<Node> {
        Arc::new(Node { owner: values::Owner::Doc(Arc::clone(self)), index: 0, ns_parent: None })
    }
}

impl Document {
    pub(crate) fn rc<'a>(&'a self, g: &'a kernel::Guard) -> &'a xdm::Document {
        self.doc.get(g).as_ref().expect("a document is dropped only with its handle")
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        let g = lock();
        self.doc.get_mut(&g).take();
    }
}

pub use values::{Node, NodeKind, QName};
