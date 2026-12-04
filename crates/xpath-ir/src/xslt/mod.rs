//! The runtime XSLT 3.0 compiler (plan-0039), behind the `xslt' feature: a
//! stylesheet's text (or tree) compiled into this crate's plan, and run.
//!
//! THE COMPILER ([`compile`]) reads the stylesheet tree as the kernel
//! parses it: its modules (xsl:include, xsl:import and their precedence),
//! use-when and shadow attributes, the declarations, and every sequence
//! constructor as an [`ir::Instr`] tree. XPath expressions and patterns go
//! through the generated parser in XPath mode and the plan's own compiler
//! ([`crate::plan`]), in a static context the stylesheet element gives
//! (its in-scope namespaces, xpath-default-namespace, its version for
//! XPath 1.0 compatibility mode); a variable an XSLT instruction binds is
//! a slot of the plan's frame, as an XQuery FLWOR's is. Patterns
//! ([`pattern`]) are read as the XPath expressions they are written as
//! (XSLT 3.0 §5.5.2: every Pattern30 production is a restricted XPath
//! one), their restrictions checked on the parse, and matched by §5.5.3's
//! equivalent expression.
//!
//! THE EVALUATOR ([`exec`]) writes into the kernel's Builder by
//! destination passing, exactly as the AOT crate's generated code does,
//! and reuses the kernel's XSLT run-time (xdm::rt: built-in rules,
//! grouping, sorting, numbering, keys, copying); an XPath value enters
//! content by xsl:sequence's rules. Its dynamic state — the stylesheet,
//! current(), the current group, the rule in force, tunnel parameters — is
//! [`State`], a field of the plan's dynamic context, so XSLT's own XPath
//! functions ([`functions`]) reach it from inside an expression.

pub mod compile;
pub mod element_syntax;
pub mod exec;
pub mod functions;
pub mod ir;
pub mod notice;
pub mod pattern;
pub mod stream_usages;
pub mod streamability;
pub mod streamed;
pub mod transform;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use xdm::rt::{Item, Seq};
use xdm::XdmResult;

pub use compile::{compile_document, compile_text, streamability_report, Resources, Verdicts};
pub use ir::Stylesheet;

pub const XSL_NS: &str = "http://www.w3.org/1999/XSL/Transform";

/// What is told of a secondary result when it is finished (cl plan-0730).
pub type Completed = Rc<RefCell<dyn FnMut(&xdm::events::Complete, &Rc<xdm::Document>)>>;

/// What is told of each message an xsl:message, or an xsl:assert that fails,
/// sends (XSLT 3.0 §23.1, §23.2): the tree of its content, or why there is none,
/// which is not the transformation's error (cl plan-0737).
pub type Messages = Rc<dyn Fn(XdmResult<Rc<xdm::Document>>)>;

/// The XSLT processor's dynamic state while a stylesheet runs.
#[derive(Default)]
pub struct State<'d> {
    pub sheet: RefCell<Option<Arc<Stylesheet>>>,
    /// current() (XSLT 3.0 §20.4.1): the context item when the innermost
    /// instruction began evaluating an expression.
    pub current: RefCell<Option<Item<'d>>>,
    /// The current group and its grouping key (§14.2), when one is.
    pub group: RefCell<Option<Rc<(Seq<'d>, Seq<'d>)>>>,
    /// The current merge group: (its items with their source's name), and
    /// the current merge key (§15.6).
    pub merge: RefCell<Option<Rc<(Vec<(Option<String>, Item<'d>)>, Seq<'d>, Vec<Option<String>>)>>>,
    /// The template rule in force (§6.8: xsl:apply-imports, xsl:next-match).
    pub rule: RefCell<Option<RuleCtx<'d>>>,
    /// The current mode (§6.6).
    pub mode: Cell<usize>,
    /// The tunnel parameters passed down (§10.1.3).
    pub tunnel: RefCell<Rc<Vec<(String, Seq<'d>)>>>,
    /// xsl:result-document's serialization of the principal result, when it
    /// gave one (§25.1).
    pub output: RefCell<Option<crate::serfn::Params>>,
    /// The principal result an xsl:result-document with no href wrote while
    /// a secondary result was being built (§25.1), and how deep in
    /// secondary results the evaluation is.
    pub deferred: RefCell<Option<xdm::builder::Builder>>,
    pub secondary_depth: Cell<usize>,
    /// Secondary results: (href, the tree, its serialization parameters).
    pub secondary: RefCell<Vec<(String, Rc<xdm::Document>, crate::serfn::Params)>>,
    /// Told of each secondary result the moment its xsl:result-document
    /// closes it (cl plan-0730): its [`xdm::events::Complete`] and its tree.
    /// Set by the host ([`transform::run_observed`] sets it for its event
    /// sink); one for the whole run, its scopes included.
    pub completed: RefCell<Option<Completed>>,
    /// Told of each message as it is raised, those of a stylesheet fn:transform
    /// runs too (cl plan-0737); None, and they are dropped.
    pub messages: RefCell<Option<Messages>>,
    /// An xsl:next-iteration's or xsl:break's values on their way up.
    pub iterate: RefCell<Option<Seq<'d>>>,
    pub iterate_params: RefCell<Vec<(String, Seq<'d>)>>,
    /// The principal result's URIs claimed (XTDE1490).
    pub hrefs: RefCell<Vec<String>>,
    /// Key indexes: (key name, document address) → value → nodes.
    pub keys: RefCell<std::collections::HashMap<(String, usize), Rc<Vec<(xdm::AtomicValue, Item<'d>)>>>>,
    /// Is xsl:evaluate enabled (§10.4.1: `dynamic evaluation may be
    /// disabled')? Off unless the host enables it, as the engine's
    /// TRANSFORM is (:enable-dynamic-evaluation).
    pub evaluate_enabled: Cell<bool>,
    /// The BROWSER PROFILE (cl plan-0628, decision 1058; cl plan-0619's
    /// drop-in for libxslt's seat): off unless the host turns it on, as the
    /// engine's FN::*DOCUMENT-FAILURES-IGNORED* is. On, the answers a
    /// browser's XSLT gives where the specifications leave the choice to
    /// the processor and CL's default differs from it.
    pub browser_profile: Cell<bool>,
    /// The principal result's output definition came from an
    /// xsl:result-document that named no method: the default rule (§26)
    /// chooses it from the result tree.
    pub method_by_default: Cell<bool>,
    /// The accumulators' values, per tree (the kernel's walk).
    pub accumulators: xdm::rt::AccCache<'d>,
    /// The documents fn:document and xsl:source-document read, by URI.
    pub documents: RefCell<std::collections::HashMap<String, &'d xdm::Document>>,
    /// A positional pattern step's siblings (cl plan-0630): (the step's id,
    /// the parent's order key) → the document order of each child the
    /// step's test and earlier predicates keep, counted once a parent.
    pub positions: RefCell<std::collections::HashMap<(u64, (u64, u64)), Rc<Vec<usize>>>>,
    /// Where the principal result is written as it is made: its builder's
    /// address, and what takes a finished part of it (cl plan-0699).
    pub parts: RefCell<Option<(usize, TakesPart)>>,
    /// The parameters, and the tunnel parameters, of the xsl:apply-templates
    /// being streamed, the innermost last: a scope sees them as its own.
    #[allow(clippy::type_complexity)]
    pub(crate) carried: RefCell<Vec<(Vec<(String, Seq<'d>)>, Rc<Vec<(String, Seq<'d>)>>)>>,
    /// What was read as a stream, and what of it was held; and how streamed
    /// evaluation goes about each expression and constructor it has met
    /// (super::xslt::streamed).
    pub streamed: Rc<RefCell<streamed::Streamed>>,
    /// How much a streamed evaluation makes before it lets its trees go.
    pub scope_bytes: streamed::ScopeBytes,
    pub(crate) shapes: streamed::Shapes,
    pub(crate) moving: streamed::Moving,
    /// The notices of the transformations this one ran (cl plan-0727).
    pub(crate) noticed: RefCell<Vec<notice::Notice>>,
}

/// What takes the finished part of the principal result's builder.
pub type TakesPart = Rc<dyn Fn(&crate::ctx::Dyn<'_>, &mut xdm::builder::Builder) -> XdmResult<()>>;

/// The template rule in force: its mode, its position in the mode's rule
/// list, its import precedence, and the item it matched.
#[derive(Clone)]
pub struct RuleCtx<'d> {
    pub mode: usize,
    pub index: usize,
    pub precedence: usize,
    pub item: Item<'d>,
}

/// The code of the error xsl:break and xsl:next-iteration raise to leave
/// the body they are in; never a spec code, never seen outside xsl:iterate.
pub const ITERATE_BREAK: &str = "XSLT-BREAK";
pub const ITERATE_NEXT: &str = "XSLT-NEXT";
