//! The resolved plan: the raw IR compiled once into an expression tree
//! whose names are resolved, whose steps carry their axis and node test,
//! and whose constant subtrees are folded — then evaluated by `match`
//! ([`crate::eval`]) against an arena document, with a context borrowed
//! per call.
//!
//! A [`Plan`] owns no document and holds no `Rc`: it is `Send + Sync`
//! (asserted below), so one compiled plan can serve every thread and
//! every document. Folded constants are kept [`Frozen`] for that reason
//! and thawed into the kernel's `Rc`-carrying values per evaluation.

use crate::funcs::{self, Builtin};
use crate::ir::{Atom, Ir, IrNode};
use crate::json::Json;
use std::cell::RefCell;
use std::sync::Arc;
use crate::types::{self, ItemT, KindT, SeqType};
use xdm::rt::{Arith, Axis, Cmp, Item, NodeCmp};
use xdm::value::{DateTimeValue, Decimal, Int, StrType};
use xdm::{AtomicValue, XdmError};
use xdm_generated::function_table::{DECLARED_NOT_IMPLEMENTED, FUNCTION_TABLE};

pub const FN_NS: &str = "http://www.w3.org/2005/xpath-functions";
pub const MAP_NS: &str = "http://www.w3.org/2005/xpath-functions/map";
pub const ARRAY_NS: &str = "http://www.w3.org/2005/xpath-functions/array";
pub const MATH_NS: &str = "http://www.w3.org/2005/xpath-functions/math";
pub const ERR_NS: &str = "http://www.w3.org/2005/xqt-errors";
pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// The fn: functions XSLT 3.0 adds, which xdm-generated's table holds and
/// an XPath 3.1 static context does not (XSLT 3.0 §20-21).
pub const XSLT_ONLY: &[&str] = &[
    "document",
    "key",
    "current",
    "current-group",
    "current-grouping-key",
    "current-merge-group",
    "current-merge-key",
    "current-output-uri",
    "system-property",
    "unparsed-entity-uri",
    "unparsed-entity-public-id",
    "element-available",
    "function-available",
    "type-available",
    "regex-group",
    "accumulator-before",
    "accumulator-after",
    "copy-of",
    "snapshot",
    "available-system-properties",
];

/// The static context a case is compiled in: the statically known
/// namespaces (XPath 3.1 §2.1.1, Appendix C.1's predeclared prefixes, then
/// an environment's), and the external variables in scope (an
/// environment's `$name` sources and params, an assertion's `$result`) by
/// the name the wire writes (`local` or `Q{uri}local`).
#[derive(Clone, Debug)]
pub struct StaticContext {
    pub namespaces: Vec<(String, String)>,
    pub globals: Vec<String>,
    /// XPath 1.0 compatibility mode (XPath 3.1 §3.1.5.2's function
    /// conversion rules).
    pub xpath10: bool,
    /// An XQuery module's declared functions (plan-0032), by (namespace
    /// URI, local name, arity): a call's slot in the evaluation's table.
    pub functions: Vec<(String, String, usize)>,
    /// An XQuery module's default element namespace (its prolog's, else
    /// the environment's), for a constructor's unprefixed name.
    pub default_element: String,
    /// The prolog's `declare default order empty greatest`.
    pub order_empty_greatest: bool,
    /// The prolog's copy-namespaces mode: (preserve, inherit).
    pub copy_namespaces: (bool, bool),
    /// An XQuery module, not an XPath expression: where the two languages
    /// name a static error differently (a cast target: XQuery 3.1 §3.18.3
    /// XQST0052 where XPath 3.1 §3.14.2 says XPST0051).
    pub xquery: bool,
    /// XML 1.1's names (the case's xml-version dependency): a direct
    /// constructor may undeclare a prefix (xmlns:p="").
    pub xml11: bool,
    /// An XPath expression of an XSLT stylesheet (plan-0039): XSLT's own
    /// functions (current, key, document …) are in its static context.
    pub xslt: bool,
    /// The stylesheet's version is above 3.0 (cl plan-0628): XSLT 3.0
    /// §21.4's XTDE3365 for a map constructor's duplicate key is a 3.0
    /// stylesheet's; XSLT 4.0 has no map-constructor section, so a 4.0 one
    /// raises XPath's XQDY0137 (cl plan-0609 F5; the engine's
    /// MAP-CONSTRUCTOR-DUPLICATE-CODE).
    pub xslt40: bool,
    /// A 4.0 static context (plan-0099 S3): F&O 4.0's functions are in it
    /// (funcs::function_id), and their declared types are F&O 4.0's. Set
    /// for a case of the QT4 corpus (judge::Suite::xp40); every other
    /// static context this port builds is 3.1's.
    pub xp40: bool,
    /// EXPath Binary 4.0's functions are in it (crate::binary): the CL
    /// engine loads the module, an optional system, beside the qt4 corpus
    /// alone (CALL-WITH-QT4-CORPUS's optional extensions), so the QT4
    /// suites set it with xp40 and nothing else does (cl plan-0353 G2).
    pub expath_binary: bool,
    /// cl plan-0573: the prolog's `declare construction strip' (XQuery 3.1
    /// §4.6): a constructed element xs:untyped, else xs:anyType (XQuery
    /// 3.1 §3.9.1.1).
    pub construction_strip: bool,
    /// cl plan-0573: the revalidation mode in the static context (XQUF 3.0
    /// §3.1, its prolog's declaration, XQUF 3.0 §4.1): `skip', `strict' or
    /// `lax', the mode a list is made in.
    pub revalidation: &'static str,
    /// cl plan-0573: the module's declared %updating functions, (namespace
    /// URI, local name, arity), whose calls make a body updating.
    pub updating_functions: Vec<(String, String, usize)>,
    /// cl plan-0666: the default collation in the static context (XQuery
    /// 3.1's default collation declaration, XSLT 3.0 §3.7.1's [xsl:]default-collation, a
    /// case's environment), None for the codepoint collation: what a
    /// comparison folded at compile time compares two strings in (XPath 3.1
    /// §3.7.1, XPath 3.1 §3.7.2).
    pub default_collation: Option<String>,
}

impl Default for StaticContext {
    fn default() -> Self {
        let ns = [
            ("fn", FN_NS),
            ("xs", types::XS_NS),
            ("map", MAP_NS),
            ("array", ARRAY_NS),
            ("math", MATH_NS),
            ("err", ERR_NS),
            ("xml", XML_NS),
        ];
        StaticContext { namespaces: ns.iter().map(|(p, u)| (p.to_string(), u.to_string())).collect(), globals: Vec::new(), xpath10: false, functions: Vec::new(), default_element: String::new(), order_empty_greatest: false, copy_namespaces: (true, true), xquery: false, xml11: false, xslt: false, xslt40: false, xp40: false, expath_binary: false, construction_strip: false, revalidation: "skip", updating_functions: Vec::new(), default_collation: None }
    }
}

impl StaticContext {
    pub fn namespace(&self, prefix: &str) -> Option<&str> {
        self.namespaces.iter().rev().find(|(p, _)| p == prefix).map(|(_, u)| u.as_str())
    }
}

/// Why an expression did not compile.
#[derive(Clone, Debug, PartialEq)]
pub enum CompileError {
    /// A static error the spec defines (XPST0017, XPST0081, …): a result,
    /// judged like any other error.
    Static(XdmError),
    /// Not yet covered: a bucket ("missing function", "missing head",
    /// "type rule") and its key. Counted, never answered.
    NotYet { bucket: &'static str, key: String },
}

impl CompileError {
    pub fn not_yet(bucket: &'static str, key: impl Into<String>) -> CompileError {
        CompileError::NotYet { bucket, key: key.into() }
    }
}

/// The code an evaluation raises when it reaches a value the kernel does
/// not represent yet; the message is "BUCKET: KEY". Never a spec code, so
/// it can never be judged a pass.
pub const NOT_YET: &str = "NOTYET";

/// The mark of an error raised at the kernel's own limit rather than by
/// the spec: a decimal past i128 or an arity past usize (FOAR0002, which
/// F&O 3.1 §4.2 lets an implementation raise for a value past its
/// limits), a range too long to materialize (XPDY0130, XPath 3.1's
/// implementation-dependent limit). The judge passes it only where the
/// case accepts the code, and otherwise reads it as not yet, keyed by
/// WHAT: a smaller kernel's answer, not a wrong one.
pub const KERNEL_LIMIT: &str = "[the kernel's limit]";

/// CODE at the kernel's limit (KERNEL_LIMIT), WHAT the limit.
pub fn limit_error(code: &str, what: &str) -> XdmError {
    XdmError::new(code, format!("{what} {KERNEL_LIMIT}"))
}

/// The key of an integer the kernel cannot use where it needs a machine
/// integer — a function's arity past usize (KERNEL_LIMIT). xs:integer
/// itself has no limit since plan-0025 S1.
pub const I64_LIMIT: &str = "integer beyond the kernel's i64";

/// The XQuery Update Facility's causes, as (bucket, key). Decision 613 (cl
/// plan-0368) gave every row of a qt4tests set under upd/ and every call of
/// fn:put ONE not-yet cause, `xquf'; cl plan-0444 (decision 717(b)) makes it
/// cl plan-0433 F1's three. The RECEIVER is built (src/pul.rs, behind
/// `xquf': a pending update list decoded, checked and applied, held case by
/// case to the CL engine's export) and is no cause. A form of the facility
/// was not yet for the EVALUATOR until cl plan-0573 built it for every
/// form: XQUF_EVAL, keyed by the form — since cl plan-0490 (decision 791) a rule on the
/// EXPRESSION, not on its set: the reader reads the facility's grammar and
/// refuses each updating form by its name (xquery-parser's
/// actions::XQUF_EVAL; the XQuery run's `refused'), and an IR holding an
/// `xquf-' head is not yet by that head ([`crate::judge::decode_not_yet`]),
/// so an upd/ row holding no updating expression is judged. Until then
/// every upd/ row was XQUF_EVAL before its text was read (xquf_set).
/// fn:put is REFUSED where the host has granted no storage —
/// XQUF_PUT_UNGRANTED: a put is a capability a host grants (cl plan-0433
/// F3), never a default, so this is a refusal, not a not-yet; since cl
/// plan-0573 an XQuery module's put is evaluated and refused by the
/// receiver when the host has no writer (xdm::host::Writer), and this
/// compile-time refusal is an XPath expression's.
/// Before cl plan-0368 such a row's verdict was whatever its text met first
/// (an updating expression XPST0003 in the reader, fn:put XPST0017).
pub const XQUF_EVAL: (&str, &str) = ("xquf-eval", "the XQuery Update Facility's evaluator, which this port has not built (its receiver is: src/pul.rs; cl plan-0444)");
pub const XQUF_PUT_UNGRANTED: (&str, &str) = ("xquf-put-ungranted", "fn:put stores a document, and the host has granted no storage (cl plan-0433 F3, plan-0444)");

pub fn not_yet_error(bucket: &str, key: impl std::fmt::Display) -> XdmError {
    XdmError::new(NOT_YET, format!("{bucket}: {key}"))
}

/// A folded atomic value without `Rc`, so a plan can cross threads.
#[derive(Clone, Debug, PartialEq)]
pub enum Frozen {
    Str(Box<str>, StrType),
    Untyped(Box<str>),
    Boolean(bool),
    Integer(i64),
    /// An integer past i64 (an `Int::Big` frozen: its BigInt is plain data).
    BigInteger(xdm::bigint::BigInt),
    /// A decimal's unscaled value (as plain data) and scale.
    Decimal(xdm::bigint::BigInt, u32),
    Double(f64),
    Date(DateTimeValue),
    Time(DateTimeValue),
    DateTime(DateTimeValue),
    Other(FrozenExt),
}

pub use crate::eval::FrozenExt;

impl Frozen {
    pub fn freeze(a: &AtomicValue) -> Option<Frozen> {
        Some(match a {
            AtomicValue::String(s, t) => Frozen::Str(s.as_ref().into(), *t),
            AtomicValue::UntypedAtomic(s) => Frozen::Untyped(s.as_ref().into()),
            AtomicValue::Boolean(b) => Frozen::Boolean(*b),
            AtomicValue::Integer(Int::Small(i)) => Frozen::Integer(*i),
            AtomicValue::Integer(Int::Big(b)) => Frozen::BigInteger((**b).clone()),
            AtomicValue::Decimal(d) => Frozen::Decimal(d.unscaled.to_bigint(), d.scale),
            AtomicValue::Double(x) => Frozen::Double(*x),
            AtomicValue::Date(v) => Frozen::Date(*v),
            AtomicValue::Time(v) => Frozen::Time(*v),
            AtomicValue::DateTime(v) => Frozen::DateTime(*v),
            other => Frozen::Other(FrozenExt::freeze(other)?),
        })
    }

    pub fn thaw(&self) -> AtomicValue {
        match self {
            Frozen::Str(s, t) => AtomicValue::String(s.as_ref().into(), *t),
            Frozen::Untyped(s) => AtomicValue::UntypedAtomic(s.as_ref().into()),
            Frozen::Boolean(b) => AtomicValue::Boolean(*b),
            Frozen::Integer(i) => AtomicValue::Integer(Int::Small(*i)),
            Frozen::BigInteger(b) => AtomicValue::Integer(b.clone().into()),
            Frozen::Decimal(u, s) => AtomicValue::Decimal(Decimal { unscaled: u.clone().into(), scale: *s }),
            Frozen::Double(x) => AtomicValue::Double(*x),
            Frozen::Date(v) => AtomicValue::Date(*v),
            Frozen::Time(v) => AtomicValue::Time(*v),
            Frozen::DateTime(v) => AtomicValue::DateTime(*v),
            Frozen::Other(x) => x.thaw(),
        }
    }
}

/// A name test on a step (XPath 3.1 §2.5.5): matched against the axis's
/// principal node kind.
#[derive(Clone, Debug, PartialEq)]
pub enum NameT {
    Any,
    /// An unprefixed name: no namespace (no default element namespace is
    /// declared in this static context).
    Local(String),
    Q(String, String),
    /// `p:*`.
    Ns(String),
    /// `*:local`.
    LocalAny(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum NodeTest {
    Name(NameT),
    Kind(KindT),
    /// A dynamic node test {E}'s keys, E evaluated for the step
    /// (EVAL::%DYNAMIC-NODE-TEST-KEYS; cl plan-0360): each an xs:QName
    /// key's name or a string-like key's local name; a key of any other
    /// type, which selects nothing, is not kept.
    Keys(Vec<NameT>),
}

/// A lookup key specifier (XPath 3.1 §3.11.3.1).
#[derive(Clone, Debug)]
pub enum LookupKey {
    Wildcard,
    Expr(Box<Expr>),
}

#[derive(Clone, Debug)]
pub enum Expr {
    Const(Vec<Frozen>),
    /// An error raised when evaluated: (code, what) for a literal past the
    /// kernel's numbers (KERNEL_LIMIT).
    Limit(&'static str, &'static str),
    /// An argument converted by XPath 1.0 compatibility mode's rules: its
    /// first item, then fn:string or fn:number of it by the parameter's
    /// type.
    Compat10(Box<Expr>, Compat),
    Empty,
    ContextItem,
    /// `/` at the head of a path: the root of the context node's tree,
    /// which must be a document node.
    Root,
    Seq(Vec<Expr>),
    Arith(Arith, Box<Expr>, Box<Expr>),
    Unary { negate: bool, operand: Box<Expr> },
    General(Cmp, Box<Expr>, Box<Expr>),
    /// A general comparison in XPath 1.0 compatibility mode (XPath 3.1
    /// §3.7.2's rules for it: a single boolean operand makes the other its
    /// effective boolean value, `< <= > >=' put every item through
    /// fn:number, a pair with a number compares as two doubles;
    /// rt::general_compare_bc) — cl plan-0666: until then an XSLT 1.0
    /// stylesheet's comparison took 3.1's rules, `@k = true()' FORG0001
    /// where CL answers by the effective boolean value. No join index takes
    /// it (its scan is the comparison).
    GeneralBc(Cmp, Box<Expr>, Box<Expr>),
    /// `V op (A to B)` or `(A to B) op V` (RANGE_LEFT): a general
    /// comparison with a range on exactly one side, outside XPath 1.0
    /// compatibility mode. When V is one xs:integer and A, B are integers
    /// with A <= B, the range's bounds decide without materialising it —
    /// the CL engine's %RANGE-GENERAL-COMPARE (XPath 3.1 §3.7.2 is existential, so
    /// the extreme member decides): `1000000000000000020001 = 10^21 to
    /// 10^21+10^13+3' (RangeExpr-409c). Anything else is the general
    /// comparison of the materialised range.
    GeneralRange { op: Cmp, value: Box<Expr>, from: Box<Expr>, to: Box<Expr>, range_left: bool },
    Value(Cmp, Box<Expr>, Box<Expr>),
    Node(NodeCmp, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Range(Box<Expr>, Box<Expr>),
    Concat(Box<Expr>, Box<Expr>),
    SimpleMap(Box<Expr>, Box<Expr>),
    Union(Box<Expr>, Box<Expr>),
    Intersect(Box<Expr>, Box<Expr>),
    Except(Box<Expr>, Box<Expr>),
    /// `E1/E2/…`: the first evaluated in the focus, each later one once per
    /// item of the previous result.
    Path(Vec<Expr>),
    Step { axis: Axis, test: NodeTest, preds: Vec<Expr> },
    /// An axis step with a dynamic node test {E} (spec:xpath-40#id-selectors-for-xnodes
    /// “Selectors for XNodes”): E evaluated once with an absent focus,
    /// its atomized values the names selected (cl plan-0360).
    DynStep { axis: Axis, keys: Box<Expr>, preds: Vec<Expr> },
    /// An item-axis step (spec:xpath-40#axes “Axes”), whose origins in this port
    /// all refuse (cl plan-0356 group I): see [`Compiler::item_step`].
    ItemStep,
    Filter(Box<Expr>, Vec<Expr>),
    /// A postfix lookup `E?K` as a filter on E (the parser's shape).
    Lookup(Box<Expr>, LookupKey),
    Call(Builtin, Vec<Expr>),
    FnRef(Builtin, usize),
    InstanceOf(Box<Expr>, SeqType),
    Treat(Box<Expr>, SeqType),
    /// `E coerce as T': `let $V as T := E return $V', V converted by the
    /// coercion rules (spec:xpath-40#id-coerce “Coerce”; cl plan-0360).
    Coerce(Box<Expr>, SeqType),
    Cast { operand: Box<Expr>, target: &'static str, optional: bool },
    Castable { operand: Box<Expr>, target: &'static str, optional: bool },
    /// `cast as` (CASTABLE false) or `castable as` (true) an enumeration
    /// type (cl plan-0341): xs:string's cast, then one of VALUES or FORG0001.
    CastEnum { operand: Box<Expr>, values: Vec<String>, optional: bool, castable: bool },
    /// `cast as' / `castable as' an array, map, record or choice type
    /// (EVAL::CAST-TO-ITEM-TYPE; cl plan-0360).
    CastItem { operand: Box<Expr>, target: ItemT, optional: bool, castable: bool },
    /// `map { K: V, … }`; a None key is 4.0's keyless entry, whose value's
    /// maps are merged in (cl plan-0341); the code a duplicate key raises
    /// (cl plan-0628: XTDE3365 in an XSLT 3.0 stylesheet, else XQDY0137).
    MapCtor(Vec<(Option<Expr>, Expr)>, &'static str),
    SquareArray(Vec<Expr>),
    CurlyArray(Box<Expr>),
    /// A binding of the current function body: its slot in the frame.
    Local(usize),
    /// A variable of an enclosing function, copied into the function item.
    Captured(usize),
    /// An external variable, by its wire name.
    Global(String),
    /// `let $v := VALUE return BODY` (one binding; several nest).
    Let(Box<Expr>, Box<Expr>),
    /// `for $v in INPUT return BODY` (one binding; several nest).
    For(Box<Expr>, Box<Expr>),
    /// `for member $v in INPUT` / `for key $k [value $v]` / `for value $v`
    /// (spec:xpath-40#id-for-expressions “For Expressions”, cl plan-0366):
    /// BODY once for each component of INPUT, each binding the body's next
    /// local — and, for an entry with a value variable, the one after it
    /// (FOR-BINDING-COMPONENTS).
    ForOver(Box<ForOver>),
    /// `some` / `every $v in INPUT satisfies BODY` (one binding; several nest).
    Quant { every: bool, input: Box<Expr>, body: Box<Expr> },
    /// `VALUE -> BODY` (cl plan-0341): VALUE bound as the body's next local,
    /// which its `.` reads, and the focus its one item at position 1 of 1
    /// — absent when it has none or several, which only `.' reads.
    Pipeline(Box<Expr>, Box<Expr>),
    /// `function($p…) as T { body }`.
    InlineFn(Arc<InlineFn>),
    /// `E(args)`: a dynamic call; a None argument is a placeholder (`?`),
    /// which makes it a partial application.
    DynCall(Box<Expr>, Vec<Option<Expr>>),
    /// `f(a, ?, …)`: a static call with placeholders, a function item.
    Partial(Builtin, Vec<Option<Expr>>),
    /// An XQuery form (plan-0032): FLWOR, constructors, typeswitch,
    /// switch, try/catch, a declared function's call or reference.
    Xq(Arc<crate::xqeval::Xq>),
    /// A form another front end compiled into the plan (plan-0039: an XSLT
    /// sequence constructor, an XSLT function's call), evaluated by its own
    /// code. Never folded, assumed to read the focus and the dynamic
    /// context.
    Ext(Arc<dyn Ext>),
}

/// An [`Expr::Ext`] form: its evaluation in a context.
pub trait Ext: Send + Sync + std::fmt::Debug {
    fn eval<'a, 'd>(&self, cx: &crate::ctx::Cx<'a, 'd>) -> xdm::XdmResult<xdm::rt::Seq<'d>>;
    /// What the form is, for a front end that inspects its own (an XSLT
    /// pattern's head may be a call of fn:key).
    fn kind(&self) -> &'static str {
        ""
    }
    /// Whether the form reads the focus it is evaluated in (cl plan-0645):
    /// assumed so, unless the front end knows otherwise (XSLT's current(),
    /// whose item is the instruction's, not the inner focus).
    fn uses_focus(&self) -> bool {
        true
    }
    /// What the form is made of, for an analysis that looks inside it (cl
    /// plan-0699); None where it does not say.
    fn part(&self) -> Option<Part<'_>> {
        None
    }
    /// The form's call with its one argument the context item.
    fn on_context(&self) -> Option<Expr> {
        None
    }
    /// Whether the form reads the context position or size (cl plan-0645):
    /// assumed so, unless the front end knows otherwise.
    fn uses_position(&self) -> bool {
        true
    }
}

/// What an [`Expr::Ext`] form is made of ([`Ext::part`]).
pub enum Part<'e> {
    /// An expression evaluated with that static base URI.
    Base(&'e str, &'e Expr),
    /// An expression evaluated with that default collation.
    Collation(&'e str, &'e Expr),
    /// A call of one of the front end's functions, by its local name.
    Call(&'static str, &'e [Expr]),
}

/// An inline function, compiled: its parameters (names kept for messages)
/// with their declared types, its declared result type, its body (whose
/// Local slots are the parameters, then its own bindings), and what it
/// captures — expressions of the enclosing body, evaluated when the
/// function item is made.
#[derive(Debug)]
pub struct InlineFn {
    pub params: Vec<(String, Option<SeqType>)>,
    pub result: Option<SeqType>,
    pub body: Expr,
    pub captures: Vec<Expr>,
    /// cl plan-0573: an UPDATING function (XQUF 3.0 §2.3): declared
    /// %updating, fn:put#2 or #3, or an inline function written %updating or
    /// whose body is updating under no %simple (XQUF 3.0 §7.9) — whose
    /// dynamic call is XUDY0038 (XQUF 3.0 §7.11), `invoke updating' its door.
    pub updating: bool,
}

/// cl plan-0573: is the IR an updating expression (XQUF 3.0 §2.2; CL's
/// XQUF-CATEGORY, for an inline function's body): a basic updating
/// expression, a static call of fn:put#2 or #3 or of a declared %updating
/// function that is no partial application, or an expression holding one —
/// not inside a nested inline function (a simple expression), nor a copy
/// modify's modify clause (its category is its copy and return clauses').
pub fn ir_updating(ir: &Ir, sc: &StaticContext) -> bool {
    match ir {
        Ir::List(l) => l.iter().any(|x| ir_updating(x, sc)),
        Ir::Node(n) => match n.name() {
            "xquf-insert" | "xquf-delete" | "xquf-replace-node" | "xquf-replace-value" | "xquf-rename" | "xquf-invoke-updating" => true,
            "inline-fn" => false,
            "xquf-modify" => n.args.get(2).is_some_and(|r| ir_updating(r, sc)),
            "call" => {
                let partial = n.args.iter().any(|a| a.node().is_some_and(|x| x.name() == "placeholder"));
                let named = match (n.call.as_ref(), n.resolved()) {
                    (Some(c), Some(Ok(uri))) => (uri == FN_NS && c.local == "put" && matches!(n.args.len(), 2 | 3)) || sc.updating_functions.iter().any(|(u, l, a)| u == uri && *l == c.local && *a == n.args.len()),
                    _ => false,
                };
                (named && !partial) || n.args.iter().any(|x| ir_updating(x, sc))
            }
            _ => n.args.iter().any(|x| ir_updating(x, sc)),
        },
        _ => false,
    }
}

/// What a `for` binding iterates over besides items (cl plan-0366,
/// decision 606): the exporter's binding field "over".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Members,
    Keys,
    Values,
    Entries,
}

impl Over {
    pub fn of(s: &str) -> Option<Over> {
        Some(match s {
            "members" => Over::Members,
            "keys" => Over::Keys,
            "values" => Over::Values,
            "entries" => Over::Entries,
            _ => return None,
        })
    }
}

/// A `for` binding over members or entries: what it iterates over, its
/// binding collection, the range variable's declared type, the value
/// variable's (Some when there is one: `for key $k value $v`), the body.
#[derive(Clone, Debug)]
pub struct ForOver {
    pub over: Over,
    pub input: Expr,
    pub ty: Option<SeqType>,
    pub value: Option<Option<SeqType>>,
    pub body: Expr,
}

/// A compiled expression.
///
/// The technique: spec:doc-rust-plans#pipeline (implements) “The pipeline”.
#[derive(Clone, Debug)]
pub struct Plan {
    pub(crate) root: Expr,
}

// A plan crosses threads and outlives every document it is run over.
const _: () = {
    const fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Plan>();
};

impl Plan {
    pub fn root(&self) -> &Expr {
        &self.root
    }
}

/// Compile raw IR into a plan in the static context SC.
pub fn compile(ir: &Ir, sc: &StaticContext) -> Result<Plan, CompileError> {
    let root = Compiler::new(sc).expr(ir)?;
    Ok(Plan { root: crate::eval::fold_under(root, sc.xp40, sc.default_collation.as_deref()) })
}

/// One function body's names at compile time: its open bindings (slot =
/// index), and the variables of enclosing bodies it reads, in capture order.
#[derive(Default)]
pub struct Scope {
    pub locals: Vec<String>,
    pub captures: Vec<(String, Expr)>,
}

pub(crate) struct Compiler<'a> {
    pub(crate) sc: &'a StaticContext,
    pub(crate) scopes: RefCell<Vec<Scope>>,
    /// The namespace declarations of the direct element constructors
    /// being compiled, innermost last (plan-0032): what a constructor's
    /// lexical name is resolved in, before the static context.
    pub(crate) ns: RefCell<Vec<(String, String)>>,
    /// What `.` reads where it is compiled, innermost last (cl plan-0341):
    /// a pipeline's body reads its context VALUE, the local named here
    /// (Some); a predicate, a later path step, a simple map's right side
    /// or an inline function's body has a focus of its own (None). Empty
    /// outside every pipeline: `.` is the context item.
    pub(crate) dot: RefCell<Vec<Option<&'static str>>>,
}

/// The local a pipeline binds its left value to, which `.` in its body
/// reads (the engine's EVAL-PIPELINE binds it as the context value); in
/// the implicit namespace PARSE:FOCUS-FUNCTION's parameter is in, which
/// no expression declares.
const CONTEXT_VALUE: &str = "Q{urn:cl-xml-vocabularies:implicit}context-value";

fn static_error(code: &str, msg: impl Into<String>) -> CompileError {
    CompileError::Static(XdmError::new(code, msg.into()))
}

fn missing_head(name: &str) -> CompileError {
    CompileError::not_yet("missing head", name.to_string())
}

/// A parameter's declared default value expression (F&O 4.0's text,
/// FUNCTION_PARAMETERS_40), read as XPath 4.0 in XPath's predeclared
/// namespaces, as the engine reads it (KEYWORD-CALL-POSITIONAL-ARGUMENTS).
fn default_ir(text: &str) -> Result<Ir, CompileError> {
    use crate::parse::{peg::Mode, write::{Statics, IMPLICIT_NAMESPACES}, ReadOptions};
    let (sx, _) = crate::parse::read(text, ReadOptions { mode: Mode::XPath, xml11: false, v40: true, update: false }).map_err(|e| missing_head(&format!("a default value {text}: {}", e.message)))?;
    let st = Statics { namespaces: IMPLICIT_NAMESPACES.iter().map(|(p, u)| (p.to_string(), u.to_string())).collect(), default_element_namespace: String::new() };
    let json = st.ir(&sx).map_err(|u| missing_head(&format!("a default value {text}: {}", u.0)))?;
    Ir::decode(&json).map_err(|e| missing_head(&format!("a default value {text}: {e:?}")))
}

fn num_text(ir: &Ir) -> Option<&str> {
    match ir {
        Ir::Atom(Atom::Num(n)) => Some(n),
        _ => None,
    }
}

fn str_atom(ir: &Ir) -> Option<&str> {
    match ir {
        Ir::Atom(Atom::Str(s)) => Some(s),
        Ir::Node(n) if n.name() == "literal" => match n.args.first() {
            Some(Ir::Atom(Atom::Str(s))) => Some(s),
            _ => None,
        },
        _ => None,
    }
}

impl<'a> Compiler<'a> {
    pub(crate) fn new(sc: &'a StaticContext) -> Compiler<'a> {
        Compiler { sc, scopes: RefCell::new(vec![Scope::default()]), ns: RefCell::default(), dot: RefCell::default() }
    }

    /// The local a pipeline's body reads as its context value, where the
    /// expression being compiled is in that body's own focus (cl plan-0341).
    fn context_value(&self) -> Option<&'static str> {
        self.dot.borrow().last().copied().flatten()
    }

    /// A call reading the focus where it is a pipeline's context VALUE
    /// (cl plan-0341; spec:xpath-40#id-pipeline-operator “Pipeline operator”: `the context value set to S', `the
    /// context position is 1 (one), and the context size is 1 (one)'):
    /// position() and last() are 1, and a function whose omitted argument
    /// is the context value (f() for f(.), lang(L) for lang(L, .)) is
    /// called with VALUE, the whole sequence — the engine's reading, which
    /// binds S itself as the focus (EVAL-PIPELINE). None for any other call.
    fn context_value_call(&self, n: &IrNode, b: &Builtin, value: &'static str) -> Result<Option<Expr>, CompileError> {
        if !b.uses_focus() {
            return Ok(None);
        }
        if b.reads_position() {
            return Ok(Some(Expr::Const(vec![Frozen::freeze(&AtomicValue::Integer(Int::from(1))).expect("an integer freezes")])));
        }
        let c = n.call.as_ref().ok_or_else(|| missing_head("call without a name"))?;
        let Ok((_, with_value)) = self.node_function(n, &c.prefix, &c.local, n.args.len() + 1) else { return Ok(None) };
        let mut args = self.all(&n.args)?;
        let mut dot = self.variable(value)?;
        // string-length() and normalize-space() take fn:string(.) (F&O 3.1
        // §5.4.4, §5.4.5)
        if b.takes_string_of_context() {
            let (_, string) = self.resolve_uri(FN_NS, "fn", "string", 1)?;
            dot = Expr::Call(string, vec![dot]);
        }
        args.push(dot);
        Ok(Some(Expr::Call(with_value.with_elision(&args, self.sc.xp40), args)))
    }

    /// BODY compiled with `.` reading DOT (a pipeline's local, or None for
    /// a focus of the construct's own).
    pub(crate) fn with_dot<T>(&self, dot: Option<&'static str>, body: impl FnOnce() -> T) -> T {
        self.dot.borrow_mut().push(dot);
        let r = body();
        self.dot.borrow_mut().pop();
        r
    }

    /// A variable reference: the innermost binding of NAME in the current
    /// body, else one captured from an enclosing body, else an external
    /// variable, else XPST0008.
    pub(crate) fn variable(&self, name: &str) -> Result<Expr, CompileError> {
        // the exporter keeps a name whose prefix nothing binds lexical
        // (`p:x`, never `Q{…}x`): XPST0081
        if !name.starts_with("Q{") {
            if let Some((p, _)) = name.split_once(':') {
                return Err(static_error("XPST0081", format!("the prefix {p} of ${name} is not bound")));
            }
        }
        let depth = self.scopes.borrow().len();
        self.variable_at(name, depth - 1)
    }

    fn variable_at(&self, name: &str, level: usize) -> Result<Expr, CompileError> {
        {
            let scopes = self.scopes.borrow();
            let s = &scopes[level];
            if let Some(i) = s.locals.iter().rposition(|n| n == name) {
                return Ok(Expr::Local(i));
            }
            if let Some(i) = s.captures.iter().position(|(n, _)| n == name) {
                return Ok(Expr::Captured(i));
            }
        }
        if level == 0 {
            return if self.sc.globals.iter().any(|g| g == name) {
                Ok(Expr::Global(name.to_string()))
            } else {
                Err(static_error("XPST0008", format!("the variable ${name} is not declared")))
            };
        }
        match self.variable_at(name, level - 1)? {
            Expr::Global(g) => Ok(Expr::Global(g)),
            outer => {
                let mut scopes = self.scopes.borrow_mut();
                let s = &mut scopes[level];
                s.captures.push((name.to_string(), outer));
                Ok(Expr::Captured(s.captures.len() - 1))
            }
        }
    }

    /// BODY compiled with NAME bound as the next local of the current body.
    pub(crate) fn with_local<T>(&self, name: &str, body: impl FnOnce() -> Result<T, CompileError>) -> Result<T, CompileError> {
        self.scopes.borrow_mut().last_mut().expect("a scope").locals.push(name.to_string());
        let r = body();
        self.scopes.borrow_mut().last_mut().expect("a scope").locals.pop();
        r
    }

    /// `let`, `for`, `some`, `every`: ((binding name value)…) body, each
    /// binding in scope for the ones after it; several nest.
    fn bindings(&self, n: &IrNode) -> Result<Expr, CompileError> {
        let (list, body) = match n.args.as_slice() {
            [Ir::List(l), b] => (l.as_slice(), b),
            _ => return Err(missing_head(&format!("{} shape", n.name()))),
        };
        self.nest(n.name(), list, body)
    }

    fn nest(&self, head: &str, list: &[Ir], body: &Ir) -> Result<Expr, CompileError> {
        let Some((first, rest)) = list.split_first() else {
            return self.expr(body);
        };
        let b = first.node().filter(|b| b.name() == "binding").ok_or_else(|| missing_head("binding shape"))?;
        let (name, value) = match b.args.as_slice() {
            [Ir::Atom(Atom::Str(name)), value] => (name.as_str(), value),
            _ => return Err(missing_head("binding shape")),
        };
        if !name.starts_with("Q{") {
            if let Some((p, _)) = name.split_once(':') {
                return Err(static_error("XPST0081", format!("the prefix {p} of ${name} is not bound")));
            }
        }
        let value = self.bx(value)?;
        // a for binding over members or entries keeps what it is over beside
        // "a" (the exporter's :binding clause since cl plan-0366)
        if let Some(over) = b.field_str("over").filter(|_| head == "for") {
            let over = Over::of(over).ok_or_else(|| missing_head("binding over"))?;
            let ty = self.field_type(b, "type")?;
            let vname = match b.field("value") {
                Some(Json::Str(v)) => Some(v.as_str()),
                Some(_) => return Err(missing_head("binding value")),
                None => None,
            };
            let value_ty = self.field_type(b, "value-type")?;
            let body = self.with_local(name, || match vname {
                Some(v) => self.with_local(v, || self.nest(head, rest, body)),
                None => self.nest(head, rest, body),
            })?;
            return Ok(Expr::ForOver(Box::new(ForOver { over, input: *value, ty, value: vname.map(|_| value_ty), body })));
        }
        let inner = Box::new(self.with_local(name, || self.nest(head, rest, body))?);
        Ok(match head {
            "let" => Expr::Let(value, inner),
            "for" => Expr::For(value, inner),
            "some" => Expr::Quant { every: false, input: value, body: inner },
            _ => Expr::Quant { every: true, input: value, body: inner },
        })
    }

    /// The declared type a binding's field KEY carries (a seq-type as the
    /// exporter writes one), or None.
    fn field_type(&self, b: &IrNode, key: &str) -> Result<Option<SeqType>, CompileError> {
        match b.field(key) {
            Some(j) => {
                let t = Ir::decode(j).map_err(|_| missing_head("binding type"))?;
                Ok(Some(types::seq_type(&t, self.sc)?))
            }
            None => Ok(None),
        }
    }

    /// `(:inline-fn (params…) result-type body)`: a new body whose first
    /// locals are the parameters; what it reads of enclosing bodies is
    /// captured.
    fn inline_fn(&self, n: &IrNode) -> Result<Expr, CompileError> {
        let [params, result, body] = types::strip_annotations(&n.args) else { return Err(missing_head("inline-fn shape")) };
        let body_ir = body;
        let params = match params {
            Ir::List(l) => l.as_slice(),
            Ir::Node(e) if e.name() == "empty-sequence" => &[],
            _ => return Err(missing_head("inline-fn parameters")),
        };
        let mut ps = Vec::with_capacity(params.len());
        for p in params {
            let p = p.node().filter(|p| p.name() == "fn-param").ok_or_else(|| missing_head("fn-param shape"))?;
            let name = match p.args.first() {
                Some(Ir::Atom(Atom::Str(s))) => s.clone(),
                _ => return Err(missing_head("fn-param shape")),
            };
            let t = match p.args.get(1) {
                Some(t) if t.node().is_some_and(|t| t.name() == "seq-type") => Some(types::seq_type(t, self.sc)?),
                _ => None,
            };
            if ps.iter().any(|(n, _)| *n == name) {
                return Err(static_error("XQST0039", format!("the parameter ${name} appears twice")));
            }
            ps.push((name, t));
        }
        let result = match result.node() {
            Some(t) if t.name() == "seq-type" => Some(types::seq_type(result, self.sc)?),
            _ => None,
        };
        self.scopes.borrow_mut().push(Scope { locals: ps.iter().map(|(n, _)| n.clone()).collect(), captures: Vec::new() });
        let body = self.with_dot(None, || self.expr(body));
        let scope = self.scopes.borrow_mut().pop().expect("the inline function's scope");
        let body = crate::eval::fold_under(body?, self.sc.xp40, self.sc.default_collation.as_deref());
        // cl plan-0573: XQUF 3.0 §7.9 — %updating, or an updating body under
        // no %simple, returns an updating function (CL's walker marks it)
        let annotated = |local: &str| types::annotation_names(&n.args).iter().any(|(u, l)| u == "http://www.w3.org/2012/xquery" && l == local);
        let updating = annotated("updating") || (!annotated("simple") && self.sc.xquery && ir_updating(body_ir, self.sc));
        Ok(Expr::InlineFn(Arc::new(InlineFn { params: ps, result, body, captures: scope.captures.into_iter().map(|(_, e)| e).collect(), updating })))
    }

    /// IR's expression as an arithmetic operand: converted by XPath 1.0
    /// compatibility mode's rules when it is in force (XPath 3.1 §3.5;
    /// [`Compat::Arith`]).
    fn bx_compat_arith(&self, ir: &Ir) -> Result<Box<Expr>, CompileError> {
        let e = self.bx(ir)?;
        Ok(if self.sc.xpath10 { compat_arith(e) } else { e })
    }

    pub(crate) fn bx(&self, ir: &Ir) -> Result<Box<Expr>, CompileError> {
        Ok(Box::new(self.expr(ir)?))
    }

    fn two(&self, n: &IrNode) -> Result<(Box<Expr>, Box<Expr>), CompileError> {
        match n.args.as_slice() {
            [a, b] => Ok((self.bx(a)?, self.bx(b)?)),
            _ => Err(CompileError::not_yet("missing head", format!("{}/{}", n.name(), n.args.len()))),
        }
    }

    pub(crate) fn all(&self, args: &[Ir]) -> Result<Vec<Expr>, CompileError> {
        args.iter().map(|a| self.expr(a)).collect()
    }

    pub fn expr(&self, ir: &Ir) -> Result<Expr, CompileError> {
        let n = match ir {
            Ir::Node(n) => n,
            Ir::Atom(Atom::Str(s)) => return Ok(Expr::Const(vec![Frozen::Str(s.as_str().into(), StrType::Str)])),
            Ir::Atom(_) => return Err(missing_head("a bare number or boolean as an expression")),
            Ir::List(_) => return Err(missing_head("a list as an expression")),
        };
        let h = n.name();
        if let Some(e) = self.xquery(n)? {
            return Ok(e);
        }
        Ok(match h {
            "literal" => match n.args.first() {
                Some(Ir::Atom(Atom::Str(s))) => Expr::Const(vec![Frozen::Str(s.as_str().into(), StrType::Str)]),
                Some(Ir::Atom(Atom::Bool(b))) => Expr::Const(vec![Frozen::Boolean(*b)]),
                _ => return Err(missing_head("literal shape")),
            },
            "integer" => {
                let t = n.args.first().and_then(num_text).ok_or_else(|| missing_head("integer shape"))?;
                match Int::parse(t) {
                    Some(i) => Expr::Const(vec![Frozen::freeze(&AtomicValue::Integer(i)).expect("an integer freezes")]),
                    None => return Err(missing_head("integer text")),
                }
            }
            "decimal" => {
                let t = n.args.first().and_then(str_atom).ok_or_else(|| missing_head("decimal shape"))?;
                match Decimal::parse(t) {
                    Some(d) => Expr::Const(vec![Frozen::freeze(&AtomicValue::Decimal(d)).expect("a decimal freezes")]),
                    None => return Err(missing_head("decimal text")),
                }
            }
            "number" => {
                let t = n.args.first().and_then(num_text).ok_or_else(|| missing_head("number shape"))?;
                Expr::Const(vec![Frozen::Double(t.parse::<f64>().map_err(|_| missing_head("number text"))?)])
            }
            "empty-sequence" => Expr::Empty,
            "sequence" => Expr::Seq(self.all(&n.args)?),
            "context-item" => match self.context_value() {
                Some(value) => self.variable(value)?,
                None => Expr::ContextItem,
            },
            // `LEFT -> RIGHT' and a focus function's body (PARSE:PIPELINE,
            // PARSE:FOCUS-FUNCTION; spec:xpath-40#id-pipeline-operator “Pipeline operator”, cl plan-0341): RIGHT in
            // the focus LEFT's value provides, `.' that value
            "pipeline" => match n.args.as_slice() {
                [value, body] => {
                    let value = self.bx(value)?;
                    let body = self.with_local(CONTEXT_VALUE, || self.with_dot(Some(CONTEXT_VALUE), || self.bx(body)))?;
                    Expr::Pipeline(value, body)
                }
                _ => return Err(missing_head("pipeline shape")),
            },
            "call" => self.call(n)?,
            "+" | "-" | "*" | "div" | "idiv" | "mod" if n.args.len() == 2 => {
                let op = match h {
                    "+" => Arith::Add,
                    "-" => Arith::Sub,
                    "*" => Arith::Mul,
                    "div" => Arith::Div,
                    "idiv" => Arith::IDiv,
                    _ => Arith::Mod,
                };
                let (a, b) = self.two(n)?;
                // XPath 1.0 compatibility mode converts each operand (XPath
                // 3.1 §3.5): an XSLT 1.0 stylesheet's `($s = 1) * $h' and
                // `$text + 1' (XT-Speedo xsltmark-tower, -queens; cl plan-0729)
                if self.sc.xpath10 {
                    Expr::Arith(op, compat_arith(a), compat_arith(b))
                } else {
                    Expr::Arith(op, a, b)
                }
            }
            "-" | "neg" if n.args.len() == 1 => Expr::Unary { negate: true, operand: self.bx_compat_arith(&n.args[0])? },
            "+" | "pos" if n.args.len() == 1 => Expr::Unary { negate: false, operand: self.bx_compat_arith(&n.args[0])? },
            "=" | "/=" | "<" | "<=" | ">" | ">=" => {
                let (a, b) = self.two(n)?;
                let op = cmp_of(h);
                match (*a, *b) {
                    (Expr::Range(from, to), value) if !self.sc.xpath10 && !matches!(value, Expr::Range(..)) => {
                        Expr::GeneralRange { op, value: Box::new(value), from, to, range_left: true }
                    }
                    (value, Expr::Range(from, to)) if !self.sc.xpath10 && !matches!(value, Expr::Range(..)) => {
                        Expr::GeneralRange { op, value: Box::new(value), from, to, range_left: false }
                    }
                    (a, b) if self.sc.xpath10 => Expr::GeneralBc(op, Box::new(a), Box::new(b)),
                    (a, b) => Expr::General(op, Box::new(a), Box::new(b)),
                }
            }
            "eq" | "ne" | "lt" | "le" | "gt" | "ge" => {
                let (a, b) = self.two(n)?;
                Expr::Value(cmp_of(h), a, b)
            }
            "is" | "is-not" | "precedes" | "follows" => {
                let (a, b) = self.two(n)?;
                let op = match h {
                    "is" => NodeCmp::Is,
                    // XPath 4.0's (EVAL::EVAL-NODE-COMPARISON; cl plan-0360)
                    "is-not" => NodeCmp::IsNot,
                    "precedes" => NodeCmp::Precedes,
                    _ => NodeCmp::Follows,
                };
                Expr::Node(op, a, b)
            }
            "and" => {
                let (a, b) = self.two(n)?;
                Expr::And(a, b)
            }
            "or" => {
                let (a, b) = self.two(n)?;
                Expr::Or(a, b)
            }
            "if" => match n.args.as_slice() {
                [c, t, e] => Expr::If(self.bx(c)?, self.bx(t)?, self.bx(e)?),
                _ => return Err(missing_head("if shape")),
            },
            "to" => {
                let (a, b) = self.two(n)?;
                Expr::Range(a, b)
            }
            "string-concat" => {
                let (a, b) = self.two(n)?;
                Expr::Concat(a, b)
            }
            "simple-map" => match n.args.as_slice() {
                [a, b] => Expr::SimpleMap(self.bx(a)?, self.with_dot(None, || self.bx(b))?),
                _ => return Err(missing_head(&format!("simple-map/{}", n.args.len()))),
            },
            "union" => {
                let (a, b) = self.two(n)?;
                Expr::Union(a, b)
            }
            "intersect" => {
                let (a, b) = self.two(n)?;
                Expr::Intersect(a, b)
            }
            "except" => {
                let (a, b) = self.two(n)?;
                Expr::Except(a, b)
            }
            "instance-of" => match n.args.as_slice() {
                [e, t] => Expr::InstanceOf(self.bx(e)?, types::seq_type(t, self.sc)?),
                _ => return Err(missing_head("instance-of shape")),
            },
            "treat" => match n.args.as_slice() {
                [e, t] => Expr::Treat(self.bx(e)?, types::seq_type(t, self.sc)?),
                _ => return Err(missing_head("treat shape")),
            },
            // XPath 4.0's `E coerce as T' (EVAL::EVAL-COERCE; cl plan-0360)
            "coerce" => match n.args.as_slice() {
                [e, t] => Expr::Coerce(self.bx(e)?, types::seq_type(t, self.sc)?),
                _ => return Err(missing_head("coerce shape")),
            },
            "cast" | "castable" => match n.args.as_slice() {
                // an array, map, record or choice type (cl plan-0360)
                [e, t] if types::cast_item_target(t, self.sc)?.is_some() => {
                    let (target, optional) = types::cast_item_target(t, self.sc)?.expect("a cast target");
                    Expr::CastItem { operand: self.bx(e)?, target, optional, castable: h == "castable" }
                }
                [e, t] if types::enum_single_type(t, self.sc)?.is_some() => {
                    let (values, optional) = types::enum_single_type(t, self.sc)?.expect("an enumeration");
                    Expr::CastEnum { operand: self.bx(e)?, values, optional, castable: h == "castable" }
                }
                [e, t] => {
                    let (target, optional) = types::single_type(t, self.sc)?;
                    funcs::check_cast_target(target)?;
                    let operand = self.bx(e)?;
                    if h == "cast" {
                        Expr::Cast { operand, target, optional }
                    } else {
                        Expr::Castable { operand, target, optional }
                    }
                }
                _ => return Err(missing_head("cast shape")),
            },
            "path" => self.path(n)?,
            "root" => match self.context_value() {
                // `/' from each node of a pipeline's context value
                Some(value) => Expr::Path(vec![self.variable(value)?, Expr::Root]),
                None => Expr::Root,
            },
            "child" | "descendant" | "descendant-or-self" | "parent" | "ancestor" | "ancestor-or-self"
            | "following-sibling" | "preceding-sibling" | "following" | "preceding" | "self" | "attribute" | "namespace" => self.step(n)?,
            "item" => self.item_step(n)?,
            "filter" => {
                let base = self.bx(n.args.first().ok_or_else(|| missing_head("filter shape"))?)?;
                let mut out = *base;
                let mut preds = Vec::new();
                // predicates, `?key` lookups and `(args)` calls in the order
                // written, each applying to what the ones before produced
                for p in &n.args[1..] {
                    match p.node() {
                        Some(l) if l.name() == "lookup-op" => {
                            if !preds.is_empty() {
                                out = Expr::Filter(Box::new(out), std::mem::take(&mut preds));
                            }
                            out = Expr::Lookup(Box::new(out), self.lookup_key(l)?);
                        }
                        Some(c) if c.name() == "dynamic-call" => {
                            if !preds.is_empty() {
                                out = Expr::Filter(Box::new(out), std::mem::take(&mut preds));
                            }
                            out = Expr::DynCall(Box::new(out), self.call_args(&c.args)?);
                        }
                        _ => preds.push(self.with_dot(None, || self.expr(p))?),
                    }
                }
                if preds.is_empty() {
                    out
                } else {
                    Expr::Filter(Box::new(out), preds)
                }
            }
            "named-fn-ref" => self.fn_ref(n)?,
            "qname-literal" => self.qname_literal(n)?,
            "variable" => match n.args.first() {
                Some(Ir::Atom(Atom::Str(name))) => self.variable(name)?,
                _ => return Err(missing_head("variable shape")),
            },
            "let" | "for" | "some" | "every" => self.bindings(n)?,
            "inline-fn" => self.inline_fn(n)?,
            // the CL parser refused the text: its verdict crosses as the
            // static error the CL driver scores it as
            "static-error" => {
                let code = n.args.first().and_then(str_atom).unwrap_or("XPST0003");
                return Err(static_error(code, "the CL parser refused the expression"));
            }
            "paren" => match n.args.first() {
                Some(e) => self.expr(e)?,
                None => Expr::Empty,
            },
            "map-ctor" => Expr::MapCtor(
                n.args
                    .iter()
                    .map(|e| match e.node() {
                        // a keyless entry (spec:xpath-40#id-map-constructors “Map Constructors”), its key (:entries)
                        Some(m) if m.name() == "map-entry" && m.args.len() == 2 => {
                            let keyless = m.args[0].node().is_some_and(|k| k.name() == "entries");
                            Ok((if keyless { None } else { Some(self.expr(&m.args[0])?) }, self.expr(&m.args[1])?))
                        }
                        _ => Err(missing_head("map-entry shape")),
                    })
                    .collect::<Result<_, _>>()?,
                // XSLT 3.0 §21.4: `If two or more entries have the same key
                // then a dynamic error occurs [see ERR XTDE3365]'; XPath
                // 3.1 §3.11.1.1 and every other host: XQDY0137
                if self.sc.xslt && !self.sc.xslt40 { "XTDE3365" } else { "XQDY0137" },
            ),
            "square-array" => Expr::SquareArray(self.all(&n.args)?),
            "curly-array" => Expr::CurlyArray(match n.args.first() {
                Some(a) => self.bx(a)?,
                None => Box::new(Expr::Empty),
            }),
            other => return Err(missing_head(other)),
        })
    }

    /// A call's arguments, a placeholder as None.
    pub(crate) fn call_args(&self, args: &[Ir]) -> Result<Vec<Option<Expr>>, CompileError> {
        args.iter().map(|a| if a.node().is_some_and(|x| x.name() == "placeholder") { Ok(None) } else { self.expr(a).map(Some) }).collect()
    }

    fn lookup_key(&self, l: &IrNode) -> Result<LookupKey, CompileError> {
        match l.args.first() {
            Some(Ir::Node(k)) if k.name() == "wildcard" => Ok(LookupKey::Wildcard),
            Some(Ir::Atom(Atom::Str(s))) => Ok(LookupKey::Expr(Box::new(Expr::Const(vec![Frozen::Str(s.as_str().into(), StrType::Str)])))),
            Some(k) => Ok(LookupKey::Expr(self.bx(k)?)),
            None => Err(missing_head("lookup-op shape")),
        }
    }

    /// A function name as written: the namespace it resolves to.
    pub(crate) fn function_namespace(&self, prefix: &str) -> Result<String, CompileError> {
        let p = if prefix.is_empty() { "fn" } else { prefix };
        self.sc
            .namespace(p)
            .map(str::to_string)
            .ok_or_else(|| CompileError::Static(XdmError::new("XPST0081", format!("the prefix {p} is not bound"))))
    }

    pub(crate) fn resolve(&self, prefix: &str, local: &str, arity: usize) -> Result<(usize, Builtin), CompileError> {
        let uri = self.function_namespace(prefix)?;
        self.resolve_uri(&uri, prefix, local, arity)
    }

    /// A function by its namespace URI: XPST0017 when the table has no such
    /// name and arity, NOT YET when the kernel has no body for it.
    pub(crate) fn resolve_uri(&self, uri: &str, prefix: &str, local: &str, arity: usize) -> Result<(usize, Builtin), CompileError> {
        let uri = uri.to_string();
        // the bucket key names the function by its namespace, not by the
        // prefix a case happened to write
        let _ = prefix;
        let prefix = funcs::conventional_prefix(&uri);
        // EXPath Binary, where the static context has it (cl plan-0353 G2)
        if uri == crate::expath_binary_40::BINARY_NS && self.sc.expath_binary {
            let id = funcs::binary_id(local, arity).ok_or_else(|| CompileError::Static(XdmError::new("XPST0017", format!("no function {{{uri}}}{local}#{arity}"))))?;
            let b = Builtin::from_id(id, arity).ok_or_else(|| CompileError::not_yet("missing function", format!("{prefix}:{local}#{arity}")))?;
            return Ok((id, b));
        }
        // a function the engine declares and does not implement is not yet
        // here either, rather than XPST0017 (xdm-generated's
        // DECLARED_NOT_IMPLEMENTED)
        if let Some(id) = funcs::extra_id(&uri, local, arity) {
            let b = Builtin::resolve(&uri, local, arity, id).ok_or_else(|| CompileError::not_yet("missing function", format!("{prefix}:{local}#{arity}")))?;
            return Ok((id, b));
        }
        if DECLARED_NOT_IMPLEMENTED.iter().any(|(ns, names)| *ns == uri && names.contains(&local)) {
            return Err(CompileError::not_yet("missing function", format!("{prefix}:{local}#{arity} (declared, not implemented)")));
        }
        // XSLT's own functions are no XPath 3.1 static context's: XPST0017
        // as the CL engine's XPath route answers (fn:document, fn:key …);
        // a stylesheet's are compiled by the XSLT front end (Self::call)
        // fn:put, the XQuery Update Facility's (XQUF)
        if uri == FN_NS && local == "put" && matches!(arity, 2 | 3) {
            return Err(CompileError::not_yet(XQUF_PUT_UNGRANTED.0, XQUF_PUT_UNGRANTED.1));
        }
        if uri == FN_NS && XSLT_ONLY.contains(&local) {
            return Err(CompileError::Static(XdmError::new("XPST0017", format!("no function {{{uri}}}{local}#{arity} in XPath"))));
        }
        // a 3.1 static context has no F&O 4.0-only row (funcs::function_id_31:
        // format-date#3/#4, doc#2, parse-xml#2 … XPST0017, plan-0064 S3);
        // a 4.0 one has every row (plan-0099 S3).
        // in-scope-prefixes#0 is an ENGINE row, not 4.0's by the table, and
        // 3.1 has only #1 (K-InScopePrefixesFunc-1)
        let gap = uri == FN_NS && local == "in-scope-prefixes" && arity == 0;
        // map:new, the XSLT 3.0 drafts' map constructor function, named as
        // such: the code stays XPST0017 (XPath 3.1 §3.1.5; cl plan-0729 item 3)
        let drafts = if uri == "http://www.w3.org/2005/xpath-functions/map" && local == "new" {
            "; declined:pre-recommendation-map-syntax — map:new is the XSLT 3.0 drafts' function, not the Recommendation's (use map:merge)"
        } else {
            ""
        };
        let id = funcs::function_id(&uri, local, arity, self.sc.xp40)
            .filter(|_| !gap)
            .ok_or_else(|| CompileError::Static(XdmError::new("XPST0017", format!("no function {{{uri}}}{local}#{arity}{drafts}"))))?;
        let row = &FUNCTION_TABLE[id];
        let b = Builtin::resolve(row.namespace_uri, row.local_name, arity, id)
            .ok_or_else(|| CompileError::not_yet("missing function", format!("{prefix}:{local}#{arity}")))?;
        Ok((id, b))
    }

    /// A node's function name resolved: version 2's `uri` (or XPST0081 for
    /// `unbound`), else the prefix looked up in the static context.
    fn node_function(&self, n: &IrNode, prefix: &str, local: &str, arity: usize) -> Result<(usize, Builtin), CompileError> {
        match n.resolved() {
            Some(Ok(uri)) => self.resolve_uri(uri, prefix, local, arity),
            Some(Err(p)) => Err(static_error("XPST0081", format!("the prefix {p} is not bound"))),
            None => self.resolve(prefix, local, arity),
        }
    }

    fn call(&self, n: &IrNode) -> Result<Expr, CompileError> {
        let c = n.call.as_ref().ok_or_else(|| missing_head("call without a name"))?;
        if let Some(e) = self.user_call(n, &c.local)? {
            return Ok(e);
        }
        #[cfg(feature = "xslt")]
        if self.sc.xslt {
            if let Some(e) = crate::xslt::functions::call(self, n, &c.prefix, &c.local)? {
                return Ok(e);
            }
        }
        // a prefix an XQuery prolog bound to "" is undeclared (plan-0032)
        if n.resolved() == Some(Ok("")) && !c.prefix.is_empty() {
            return Err(static_error("XPST0081", format!("the prefix {} of {}() is not bound", c.prefix, c.local)));
        }
        if n.args.iter().any(|a| a.node().is_some_and(|x| x.name() == "keyword-argument")) {
            return self.keyword_call(n);
        }
        // cl plan-0573 (decision 959): XQUF 3.0 §6.1's one built-in in an
        // XQuery module, a static call evaluated into the pending update
        // list (crate::update::put) — what it stores is the host's to write
        let put = match n.resolved() {
            Some(Ok(u)) => u == FN_NS,
            Some(Err(_)) => false,
            None => self.function_namespace(&c.prefix).is_ok_and(|u| u == FN_NS),
        };
        if put && self.sc.xquery && c.local == "put" && matches!(n.args.len(), 2 | 3) && !n.args.iter().any(|a| a.node().is_some_and(|x| x.name() == "placeholder")) {
            let mut args = self.all(&n.args)?.into_iter();
            let node = Box::new(args.next().expect("an argument"));
            let uri = Box::new(args.next().expect("an argument"));
            return Ok(Expr::Xq(std::sync::Arc::new(crate::xqeval::Xq::Put { node, uri, params: args.next().map(Box::new) })));
        }
        let (_, b) = match self.node_function(n, &c.prefix, &c.local, n.args.len()) {
            // XSLT 1.0 behavior (XSLT 3.0 §3.9, §24.1.2): a call on an
            // extension function no implementation of which is available —
            // in no W3C namespace — is bound to a function that raises
            // XTDE1425 if it is evaluated, not XPST0017 now; docbook's
            // stylesheets guard exsl and dyn calls by function-available()
            // (XT-Speedo docbook-tests-001; cl plan-0729)
            Err(CompileError::Static(e)) if e.code == "XPST0017" && self.sc.xpath10 => {
                let uri = match n.resolved() {
                    Some(Ok(u)) => u.to_string(),
                    _ => self.function_namespace(&c.prefix).unwrap_or_default(),
                };
                if uri.starts_with("http://www.w3.org/") {
                    return Err(CompileError::Static(e));
                }
                return Ok(Expr::Ext(std::sync::Arc::new(Unavailable(format!("{{{uri}}}{}#{}", c.local, n.args.len())))));
            }
            r => r?,
        };
        if let Some(value) = self.context_value() {
            if let Some(e) = self.context_value_call(n, &b, value)? {
                return Ok(e);
            }
        }
        if n.args.iter().any(|a| a.node().is_some_and(|x| x.name() == "placeholder")) {
            return Ok(Expr::Partial(b, self.call_args(&n.args)?));
        }
        let args = self.all(&n.args)?;
        if self.sc.xpath10 {
            return Ok(Expr::Call(b, compat10_args(b.id, args, self.sc.xp40)));
        }
        // a conversion the arguments' static types already satisfy is
        // elided here, once (plan-0134 H3)
        Ok(Expr::Call(b.with_elision(&args, self.sc.xp40), args))
    }

    /// A static call with keyword arguments (spec:xpath-40#id-function-calls “Static Function Call Syntax”, the
    /// engine's KEYWORD-CALL-POSITIONAL-ARGUMENTS; cl plan-0341): the
    /// parameters F&O 4.0 declares for the call's arity (P positional and K
    /// keyword arguments: arity P+K), from xdm-generated's
    /// FUNCTION_PARAMETERS_40, the engine's own reading; the positional
    /// arguments matched to the first P, each keyword to the parameter it
    /// names — one naming none or one already matched, or a required
    /// parameter left unmatched, XPST0017; an optional parameter before the
    /// last one supplied takes its declared default, read as XPath 4.0 and
    /// evaluated where the call is. The call is then the positional call it
    /// binds to. Placeholders bind in the order written, so a keyword call's
    /// holes out of parameter order are not yet here.
    fn keyword_call(&self, n: &IrNode) -> Result<Expr, CompileError> {
        use xdm_generated::function_parameters_40::FUNCTION_PARAMETERS_40;
        let c = n.call.as_ref().ok_or_else(|| missing_head("call without a name"))?;
        let uri = match n.resolved() {
            Some(Ok(u)) => u.to_string(),
            Some(Err(p)) => return Err(static_error("XPST0081", format!("the prefix {p} is not bound"))),
            None => self.function_namespace(&c.prefix)?,
        };
        let key = format!("{}:{}", funcs::conventional_prefix(&uri), c.local);
        let arity = n.args.len();
        let params = FUNCTION_PARAMETERS_40
            .iter()
            .find(|(k, low, high, _)| *k == key && *low <= arity && arity <= *high)
            .map(|r| r.3)
            .ok_or_else(|| static_error("XPST0017", format!("no function {key} with {arity} arguments has parameter names a keyword argument can be matched to")))?;
        let keyword = |a: &Ir| a.node().is_some_and(|x| x.name() == "keyword-argument");
        let positional = n.args.iter().take_while(|a| !keyword(a)).count();
        if positional > params.len() {
            return Err(static_error("XPST0017", format!("{key} takes {} arguments; {positional} were supplied positionally", params.len())));
        }
        // each slot the argument and where it was written
        let mut slots: Vec<Option<(&Ir, usize)>> = vec![None; params.len()];
        for (written, a) in n.args.iter().enumerate() {
            let i = if written < positional {
                written
            } else {
                let k = a.node().filter(|_| keyword(a)).ok_or_else(|| missing_head("a positional argument after a keyword argument"))?;
                let [name, _] = k.args.as_slice() else { return Err(missing_head("keyword-argument shape")) };
                let name = str_atom(name).ok_or_else(|| missing_head("keyword-argument name"))?;
                // a parameter's name is in no namespace
                let local = name.strip_prefix("Q{}").unwrap_or(name);
                let i = params.iter().position(|p| p.name == local).ok_or_else(|| static_error("XPST0017", format!("{key} has no parameter named {name}")))?;
                if slots[i].is_some() {
                    return Err(static_error("XPST0017", format!("the parameter {name} of {key} is matched to more than one argument")));
                }
                i
            };
            let arg = if written < positional { a } else { &a.node().expect("a keyword argument").args[1] };
            slots[i] = Some((arg, written));
        }
        if let Some(p) = params.iter().zip(&slots).find(|(p, s)| s.is_none() && p.default.is_none()) {
            return Err(static_error("XPST0017", format!("the required parameter {} of {key} is matched to no argument", p.0.name)));
        }
        let supplied = slots.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        let mut args = Vec::with_capacity(supplied);
        let mut holes = Vec::new();
        for (p, slot) in params.iter().zip(&slots).take(supplied) {
            match slot {
                Some((a, written)) => {
                    if a.node().is_some_and(|x| x.name() == "placeholder") {
                        holes.push(*written);
                    }
                    args.push((*a).clone());
                }
                None => args.push(default_ir(p.default.expect("an optional parameter"))?),
            }
        }
        if holes.windows(2).any(|w| w[0] > w[1]) {
            return Err(missing_head("keyword placeholders out of their parameters' order"));
        }
        let mut positional_call = n.clone();
        positional_call.args = args;
        self.call(&positional_call)
    }

    /// `#name' (:qname-literal QUALIFIER LOCAL), PARSE:QNAME-LITERAL (XPath
    /// 4.0 spec:xpath-40#id-qname-literals “QName Literals”, the engine's EVAL-QNAME-LITERAL; cl plan-0341): an
    /// xs:QName, its prefix resolved as a node test's — the constructors'
    /// namespace declarations, then the static context; XPST0081 when none
    /// binds it — and kept on the value; an unprefixed literal in no
    /// namespace (no default namespace, unlike xs:QName). The value is
    /// fn:QName(URI, LEXICAL)'s, which keeps the prefix as written.
    fn qname_literal(&self, n: &IrNode) -> Result<Expr, CompileError> {
        let [qualifier, local] = n.args.as_slice() else { return Err(missing_head("qname-literal shape")) };
        let local = str_atom(local).ok_or_else(|| missing_head("qname-literal shape"))?;
        let (uri, prefix) = match qualifier.node() {
            Some(q) if q.name() == "empty-sequence" => (String::new(), None),
            // `#Q{U}L', and 4.0's (:uri U P), whose P the value keeps
            Some(q) if q.name() == "uri" => (q.args.first().and_then(str_atom).unwrap_or("").to_string(), q.args.get(1).and_then(str_atom)),
            _ => {
                let p = str_atom(qualifier).ok_or_else(|| missing_head("qname-literal qualifier"))?;
                let bound = self.ns.borrow().iter().rev().find(|(b, _)| b == p).map(|(_, u)| u.clone());
                let uri = bound.or_else(|| self.sc.namespace(p).map(str::to_string)).filter(|u| !u.is_empty());
                (uri.ok_or_else(|| static_error("XPST0081", format!("the prefix {p} of #{p}:{local} is not bound")))?, Some(p))
            }
        };
        let lexical = match prefix {
            Some(p) if !p.is_empty() => format!("{p}:{local}"),
            _ => local.to_string(),
        };
        let (_, qname) = self.resolve_uri(FN_NS, "fn", "QName", 2)?;
        let text = |t: &str| Expr::Const(vec![Frozen::Str(t.into(), StrType::Str)]);
        Ok(Expr::Call(qname, vec![text(&uri), text(&lexical)]))
    }

    fn fn_ref(&self, n: &IrNode) -> Result<Expr, CompileError> {
        let text = n.args.get(1).and_then(Ir::node).and_then(|a| a.args.first()).and_then(num_text).ok_or_else(|| missing_head("named-fn-ref shape"))?;
        let Ok(arity) = text.parse::<usize>() else {
            // an arity past the kernel's integers (fn-function-arity-017)
            return Ok(Expr::Limit("FOAR0002", I64_LIMIT));
        };
        // cl plan-0573: fn:put#2 and #3 in an XQuery module (XQUF 3.0 §6.1,
        // `fn:put is an updating function'; CL's FN-PUT-ITEM): an updating
        // function item whose body is the static call's
        if self.sc.xquery && matches!(arity, 2 | 3) && n.field_str("name") == Some("put") && n.resolved() == Some(Ok(FN_NS)) {
            let param = |i: usize| Box::new(Expr::Local(i));
            let body = Expr::Xq(Arc::new(crate::xqeval::Xq::Put { node: param(0), uri: param(1), params: (arity == 3).then(|| param(2)) }));
            let params = ["node", "uri", "params"][..arity].iter().map(|p| (p.to_string(), None)).collect();
            return Ok(Expr::InlineFn(Arc::new(InlineFn { params, result: None, body, captures: Vec::new(), updating: true })));
        }
        if let (Some(local), Some(_)) = (n.field_str("name"), n.resolved()) {
            if let Some(e) = self.user_ref(n, local, arity) {
                return Ok(e);
            }
            let (_, b) = self.node_function(n, "", local, arity)?;
            return Ok(Expr::FnRef(b, arity));
        }
        let (prefix, local) = match n.args.first() {
            Some(Ir::Node(q)) if q.name() == "qfunc" && q.args.len() == 2 => (
                str_atom(&q.args[0]).unwrap_or("fn").to_string(),
                str_atom(&q.args[1]).ok_or_else(|| missing_head("qfunc shape"))?.to_string(),
            ),
            Some(other) => ("fn".to_string(), str_atom(other).ok_or_else(|| missing_head("named-fn-ref name"))?.to_string()),
            None => return Err(missing_head("named-fn-ref shape")),
        };
        let (_, b) = self.resolve(&prefix, &local, arity)?;
        Ok(Expr::FnRef(b, arity))
    }

    fn path(&self, n: &IrNode) -> Result<Expr, CompileError> {
        let Some((first, rest)) = n.args.split_first() else {
            return Err(missing_head("empty path"));
        };
        // each later step in the focus of the one before
        let mut steps = vec![self.expr(first)?];
        steps.extend(self.with_dot(None, || self.all(rest))?);
        Ok(Expr::Path(steps))
    }

    pub(crate) fn name_test(&self, ir: &Ir) -> Result<NodeTest, CompileError> {
        if let Some(s) = str_atom(ir) {
            return Ok(NodeTest::Name(NameT::Local(s.to_string())));
        }
        let t = ir.node().ok_or_else(|| missing_head("a node test"))?;
        let bad_prefix = |p: &str| CompileError::Static(XdmError::new("XPST0081", format!("the prefix {p} is not bound")));
        Ok(match t.name() {
            "kind-test" => NodeTest::Kind(types::kind_test_node(t, self.sc)?),
            // `(:root :node)` and `(:descendant-or-self :node)`: the bare keyword
            "node" => NodeTest::Kind(KindT::AnyNode),
            "qname" => {
                let p = t.args.first().and_then(str_atom).ok_or_else(|| missing_head("qname shape"))?;
                let l = t.args.get(1).and_then(str_atom).ok_or_else(|| missing_head("qname shape"))?;
                let uri = match t.resolved() {
                    Some(Ok(u)) => u,
                    Some(Err(p)) => return Err(bad_prefix(p)),
                    None => self.sc.namespace(p).ok_or_else(|| bad_prefix(p))?,
                };
                // a braced URI's white space collapsed (XPath 3.1 §3.1.2);
                // the xmlns namespace names nothing (XQST0070, eqname-910)
                let uri = uri.split_whitespace().collect::<Vec<_>>().join(" ");
                if uri == "http://www.w3.org/2000/xmlns/" {
                    return Err(static_error("XQST0070", "a name test in the xmlns namespace"));
                }
                NodeTest::Name(NameT::Q(uri, l.to_string()))
            }
            // version 2: an unprefixed name, its namespace resolved (the
            // default element namespace on an element axis)
            "name" => {
                let l = t.args.first().and_then(str_atom).ok_or_else(|| missing_head("name shape"))?;
                NodeTest::Name(NameT::Q(t.field_str("uri").unwrap_or("").to_string(), l.to_string()))
            }
            "ns-wildcard" => match t.resolved() {
                Some(Ok(u)) => NodeTest::Name(NameT::Ns(u.to_string())),
                Some(Err(p)) => return Err(bad_prefix(p)),
                None => return Err(missing_head("ns-wildcard shape")),
            },
            "wildcard-local" => NodeTest::Name(NameT::LocalAny(
                t.args.first().and_then(|a| str_atom(a).or_else(|| a.node().and_then(|n| n.args.first()).and_then(str_atom))).ok_or_else(|| missing_head("wildcard-local shape"))?.to_string(),
            )),
            "namespace" => {
                let p = t.args.first().and_then(str_atom).ok_or_else(|| missing_head("namespace test shape"))?;
                NodeTest::Name(NameT::Ns(self.sc.namespace(p).ok_or_else(|| bad_prefix(p))?.to_string()))
            }
            "wildcard" => NodeTest::Name(NameT::Any),
            other => return Err(missing_head(&format!("node test {other}"))),
        })
    }

    fn step(&self, n: &IrNode) -> Result<Expr, CompileError> {
        let axis = match n.name() {
            "child" => Axis::Child,
            "descendant" => Axis::Descendant,
            "descendant-or-self" => Axis::DescendantOrSelf,
            "parent" => Axis::Parent,
            "ancestor" => Axis::Ancestor,
            "ancestor-or-self" => Axis::AncestorOrSelf,
            "following-sibling" => Axis::FollowingSibling,
            "preceding-sibling" => Axis::PrecedingSibling,
            "following" => Axis::Following,
            "preceding" => Axis::Preceding,
            "self" => Axis::SelfAxis,
            "namespace" => Axis::Namespace,
            _ => Axis::Attribute,
        };
        // XPath 4.0's dynamic node test {E} (PARSER:DYNAMIC-NODE-TEST; cl
        // plan-0360): E kept to be evaluated once per step
        if let Some(d) = n.args.first().and_then(Ir::node).filter(|t| t.name() == "dynamic-node-test") {
            let keys = Box::new(self.with_dot(None, || self.expr(d.args.first().ok_or_else(|| missing_head("dynamic-node-test shape"))?))?);
            let step = Expr::DynStep { axis, keys, preds: self.with_dot(None, || self.all(&n.args[1..]))? };
            return Ok(match self.context_value() {
                Some(value) => Expr::Path(vec![self.variable(value)?, step]),
                None => step,
            });
        }
        let mut test = self.name_test(n.args.first().ok_or_else(|| missing_head("a step without a test"))?)?;
        // an XQuery prolog's default element namespace (plan-0032): the
        // wire resolved an unprefixed element name test in the
        // environment's alone
        if let NodeTest::Name(NameT::Q(uri, local)) = &test {
            let unprefixed = n.args.first().and_then(Ir::node).is_some_and(|t| t.name() == "name");
            if unprefixed && uri.is_empty() && !self.sc.default_element.is_empty() && !matches!(axis, Axis::Attribute | Axis::Namespace) {
                test = NodeTest::Name(NameT::Q(self.sc.default_element.clone(), local.clone()));
            }
        }
        let step = Expr::Step { axis, test, preds: self.with_dot(None, || self.all(&n.args[1..]))? };
        Ok(match self.context_value() {
            // an axis step from each node of a pipeline's context value
            Some(value) => Expr::Path(vec![self.variable(value)?, step]),
            None => step,
        })
    }

    /// The item axis (spec:xpath-40#axes “Axes”): from a JNode G, `If G is a
    /// Sequence JNode … the same JNodes as the child axis … In all other
    /// cases … a JNode J' whose jparent is G; from an XNode, `a type error
    /// [err:XPTY0004]' (the CL's TRAVERSE-AXIS :item). This port has no
    /// JNode (cl plan-0234, David's decision 351), so no origin it holds
    /// selects: an XNode refuses, a map or an array is the JNode not-yet,
    /// anything else a non-node's refusal. The node test and predicates are
    /// compiled for their static errors alone (cl plan-0356 group I).
    fn item_step(&self, n: &IrNode) -> Result<Expr, CompileError> {
        let test = n.args.first().ok_or_else(|| missing_head("a step without a test"))?;
        match test.node().filter(|t| t.name() == "dynamic-node-test") {
            // {E}'s expression, for its static errors (cl plan-0360)
            Some(d) => {
                self.with_dot(None, || self.all(&d.args))?;
            }
            None => {
                self.name_test(test)?;
            }
        }
        self.with_dot(None, || self.all(&n.args[1..]))?;
        Ok(match self.context_value() {
            Some(value) => Expr::Path(vec![self.variable(value)?, Expr::ItemStep]),
            None => Expr::ItemStep,
        })
    }
}

/// XPath 1.0 compatibility mode's conversion of one argument (XPath 3.1
/// §3.1.5.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Compat {
    /// V[1].
    First,
    /// fn:string(V[1]), for xs:string and xs:string?.
    Str,
    /// fn:number(V[1]), for xs:double, xs:numeric and their `?`.
    Num,
    /// An arithmetic operand (XPath 3.1 §3.5): atomized, NaN when empty,
    /// its first item, fn:number of it when a boolean, string, decimal,
    /// float or untypedAtomic, else the item (cl plan-0729).
    Arith,
}

/// The arguments of builtin ID wrapped by compatibility mode's rules: a
/// parameter that takes one item or none takes the argument's first;
/// a string parameter its string, a numeric one its number.
/// The parameter types are the generated signature's, else the engine's
/// argument conventions (which name only single-item parameters but for
/// the `*` ones).
fn compat10_args(id: usize, args: Vec<Expr>, xp40: bool) -> Vec<Expr> {
    use xdm_generated::arg_conventions::ArgConvention as C;
    use xdm_generated::function_table::{ItemType, Occurrence, CONVENTIONS_BY_ID};
    let kind = |i: usize| -> Option<Compat> {
        if let Some(sig) = funcs::declared_signature(id, xp40) {
            let p = sig.params.get(i)?;
            if !matches!(p.occurrence, Occurrence::One | Occurrence::Optional) {
                return None;
            }
            return Some(match p.item {
                ItemType::Atomic("string") => Compat::Str,
                ItemType::Atomic("double" | "numeric") => Compat::Num,
                _ => Compat::First,
            });
        }
        match CONVENTIONS_BY_ID.get(id).copied().flatten()?.get(i)? {
            C::AtomicOf("xs-string") => Some(Compat::Str),
            C::Numeric | C::AtomicOf("xs-double") => Some(Compat::Num),
            C::Atomic | C::Node | C::Integer | C::AtomicOf(_) => Some(Compat::First),
            _ => None,
        }
    };
    args.into_iter()
        .enumerate()
        .map(|(i, a)| match kind(i) {
            Some(k) => Expr::Compat10(Box::new(a), k),
            None => a,
        })
        .collect()
}

pub(crate) fn axis_of(h: &str) -> Option<Axis> {
    Some(match h {
        "child" => Axis::Child,
        "descendant" => Axis::Descendant,
        "descendant-or-self" => Axis::DescendantOrSelf,
        "parent" => Axis::Parent,
        "ancestor" => Axis::Ancestor,
        "ancestor-or-self" => Axis::AncestorOrSelf,
        "following-sibling" => Axis::FollowingSibling,
        "preceding-sibling" => Axis::PrecedingSibling,
        "following" => Axis::Following,
        "preceding" => Axis::Preceding,
        "self" => Axis::SelfAxis,
        "attribute" => Axis::Attribute,
        "namespace" => Axis::Namespace,
        _ => return None,
    })
}

pub(crate) fn cmp_of(h: &str) -> Cmp {
    match h {
        "=" | "eq" => Cmp::Eq,
        "/=" | "ne" => Cmp::Ne,
        "<" | "lt" => Cmp::Lt,
        "<=" | "le" => Cmp::Le,
        ">" | "gt" => Cmp::Gt,
        _ => Cmp::Ge,
    }
}

impl Expr {
    /// The atomic constant, thawed.
    pub fn konst<'d>(values: &[Frozen]) -> Vec<Item<'d>> {
        values.iter().map(|f| Item::Atomic(f.thaw())).collect()
    }

    pub fn is_const(&self) -> bool {
        matches!(self, Expr::Const(_) | Expr::Empty)
    }
}

impl ItemT {
    pub fn is_atomic(&self) -> bool {
        matches!(self, ItemT::Atomic(_))
    }
}

/// A call, under XSLT 1.0 behavior, on an extension function no
/// implementation of which is available (its expanded name and arity): it
/// raises XTDE1425 when evaluated (XSLT 3.0 §24.1.2; cl plan-0729).
#[derive(Debug)]
struct Unavailable(String);

impl Ext for Unavailable {
    fn eval<'a, 'd>(&self, _cx: &crate::ctx::Cx<'a, 'd>) -> xdm::XdmResult<xdm::rt::Seq<'d>> {
        Err(XdmError::new("XTDE1425", format!("no implementation of the extension function {} is available (XSLT 1.0 behavior)", self.0)))
    }
    fn uses_focus(&self) -> bool {
        false
    }
    fn uses_position(&self) -> bool {
        false
    }
}

/// E as an arithmetic operand in XPath 1.0 compatibility mode
/// ([`Compat::Arith`]), converted when it is evaluated — except where its
/// conversion is known now: an arithmetic or unary expression over converted
/// operands is one item already converted (a double, or a value no
/// conversion touches), and a numeric or boolean literal is folded to its
/// double here (cl plan-0729; the allocation ratchet comparisons_0645's H).
fn compat_arith(e: Box<Expr>) -> Box<Expr> {
    match *e {
        Expr::Arith(..) | Expr::Unary { .. } => e,
        Expr::Const(ref c) if c.len() == 1 => match &c[0] {
            Frozen::Integer(i) => Box::new(Expr::Const(vec![Frozen::Double(*i as f64)])),
            Frozen::Double(_) => e,
            Frozen::Boolean(b) => Box::new(Expr::Const(vec![Frozen::Double(if *b { 1.0 } else { 0.0 })])),
            _ => Box::new(Expr::Compat10(e, Compat::Arith)),
        },
        _ => Box::new(Expr::Compat10(e, Compat::Arith)),
    }
}
