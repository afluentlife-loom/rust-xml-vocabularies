//! XSLT 3.0 §19 Streamability for expressions (cl plan-0699): the posture
//! (XSLT 3.0 §19.4) and sweep (XSLT 3.0 §19.6) of an XPath expression in a
//! streamed context, ported rule for rule from the CL engine's
//! src/eval/stream-type.lisp, which the suite's 66,643 posture-and-sweep rows
//! hold exact. It reads the expression as the generated parser writes it
//! ([`Sx`], the CL engine's IR), before the plan's compiler rewrites it. The
//! instructions' rules, the declarations' guarantees and XTSE3430 are
//! super::compile's `streamable' module.
//!
//! A construct the specification gives no rule answers roaming and
//! free-ranging, the answer that claims nothing.

use super::stream_usages::{Row, STREAM_USAGES};
use std::cell::Cell;
use std::rc::Rc;
use xdm_generated::function_table as ft;
use xdm_generated::ir_vocabulary::{IrHead, XPATH_IR_HEADS};
use xquery_parser::sx::Sx;

/// Where the streamed nodes a construct returns sit relative to the input's
/// position (XSLT 3.0 §19.4), in the order its choice groups join in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Posture {
    Grounded,
    Striding,
    Crawling,
    Climbing,
    Roaming,
}

/// How far evaluation moves the input (XSLT 3.0 §19.6), narrowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sweep {
    Motionless,
    Consuming,
    FreeRanging,
}

/// What a construct does with an operand (XSLT 3.0 §19.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Absorption,
    Inspection,
    Transmission,
    Navigation,
}

use Posture::*;
use Sweep::*;
use Usage::*;

impl Posture {
    pub fn name(self) -> &'static str {
        match self {
            Grounded => "grounded",
            Striding => "striding",
            Crawling => "crawling",
            Climbing => "climbing",
            Roaming => "roaming",
        }
    }
}

impl Sweep {
    pub fn name(self) -> &'static str {
        match self {
            Motionless => "motionless",
            Consuming => "consuming",
            FreeRanging => "free-ranging",
        }
    }
}

/// A set of node kinds (the U-types of XSLT 3.0 §19.1, of which only the
/// node kinds have a posture).
pub type Kinds = u8;
pub const DOCUMENT: Kinds = 1;
pub const ELEMENT: Kinds = 2;
pub const ATTRIBUTE: Kinds = 4;
pub const TEXT: Kinds = 8;
pub const COMMENT: Kinds = 16;
pub const PI: Kinds = 32;
pub const NAMESPACE: Kinds = 64;
pub const NODES: Kinds = 127;
const CHILDREN: Kinds = ELEMENT | TEXT | COMMENT | PI;

/// A posture, a sweep, and the kinds of node the construct can return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub posture: Posture,
    pub sweep: Sweep,
    pub kinds: Kinds,
}

pub fn verdict(posture: Posture, sweep: Sweep, kinds: Kinds) -> Verdict {
    Verdict { posture, sweep, kinds }
}

pub const STILL: Verdict = Verdict { posture: Grounded, sweep: Motionless, kinds: 0 };
pub const ROAMING: Verdict = Verdict { posture: Roaming, sweep: FreeRanging, kinds: 0 };

/// A declared sequence type, as the analysis asks of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Ty {
    pub class: Class,
    /// It permits more than one item.
    pub plural: bool,
    /// The parameter types of a function type, a map's key, an array's
    /// position; None where the type does not say.
    pub params: Option<Vec<Option<Ty>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Nodes of these kinds.
    Nodes(Kinds),
    /// item().
    Item,
    Atomic(Family),
    /// A function, a map or an array.
    Function,
    /// empty-sequence(), and what the analysis has no word for.
    Other,
}

/// An atomic type by what XSLT 3.0 §19.8.10 asks: can a value be numeric?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Numeric,
    NotNumeric,
    /// xs:anyAtomicType, and a name the kernel does not know.
    Either,
}

fn family(local: &str) -> Family {
    match local {
        "integer" | "long" | "int" | "short" | "byte" | "unsignedLong" | "unsignedInt" | "unsignedShort" | "unsignedByte" | "nonNegativeInteger" | "nonPositiveInteger" | "positiveInteger" | "negativeInteger" | "decimal" | "float" | "double" => Family::Numeric,
        "string" | "untypedAtomic" | "normalizedString" | "token" | "language" | "NMTOKEN" | "Name" | "NCName" | "ID" | "IDREF" | "ENTITY" | "anyURI" | "boolean" | "dateTime" | "date" | "time" | "dateTimeStamp" | "gYear" | "gYearMonth" | "gMonth" | "gMonthDay" | "gDay" | "duration" | "yearMonthDuration" | "dayTimeDuration" | "QName" | "hexBinary" | "base64Binary" | "error" => Family::NotNumeric,
        _ => Family::Either,
    }
}

impl Ty {
    fn one(class: Class) -> Ty {
        Ty { class, plural: false, params: None }
    }

    /// A SequenceType as the parser writes it: (:seq-type ITEM OCC).
    pub fn of(sx: &Sx) -> Option<Ty> {
        if !sx.is_form("seq-type") {
            return None;
        }
        let v = sx.items();
        let mut t = Ty::of_item(v.get(1)?)?;
        t.plural = matches!(v.get(2), Some(Sx::Kw("*" | "+")));
        Some(t)
    }

    fn of_item(item: &Sx) -> Option<Ty> {
        let v = item.items();
        Some(match item.head()? {
            "atomic-type" => Ty::one(Class::Atomic(match v.last() {
                Some(Sx::Str(l)) => family(l),
                _ => Family::Either,
            })),
            "kind-test" => Ty::one(match v.get(1) {
                Some(Sx::Kw(k)) => match *k {
                    "item" => Class::Item,
                    "node" => Class::Nodes(NODES),
                    k => match kind_of(k) {
                        0 => Class::Other,
                        u => Class::Nodes(u),
                    },
                },
                _ => Class::Other,
            }),
            "function-test" => {
                let params = match v.get(1) {
                    Some(Sx::List(ps)) => Some(ps.iter().map(Ty::of).collect()),
                    Some(Sx::Nil) if v.len() > 2 => Some(Vec::new()),
                    _ => None,
                };
                Ty { class: Class::Function, plural: false, params }
            }
            "map-test" => Ty { class: Class::Function, plural: false, params: Some(vec![Some(v.get(1).and_then(Ty::of_item).unwrap_or(Ty::one(Class::Atomic(Family::Either))))]) },
            "array-test" => Ty { class: Class::Function, plural: false, params: Some(vec![Some(Ty::one(Class::Atomic(Family::Numeric)))]) },
            _ => return None,
        })
    }

    /// A type of the generated function table.
    fn of_declared(t: &ft::SequenceType) -> Ty {
        let node = |k: &ft::NodeKindTest| match k {
            ft::NodeKindTest::Document => DOCUMENT,
            ft::NodeKindTest::Element => ELEMENT,
            ft::NodeKindTest::Attribute => ATTRIBUTE,
            ft::NodeKindTest::Text => TEXT,
            ft::NodeKindTest::Comment => COMMENT,
            ft::NodeKindTest::ProcessingInstruction => PI,
        };
        let class = match &t.item {
            ft::ItemType::AnyItem => Class::Item,
            ft::ItemType::Node(None) => Class::Nodes(NODES),
            ft::ItemType::Node(Some(k)) => Class::Nodes(node(k)),
            ft::ItemType::NamedNode { kind, .. } => Class::Nodes(node(kind)),
            ft::ItemType::Atomic(l) => Class::Atomic(family(l)),
            ft::ItemType::FunctionWildcard | ft::ItemType::FunctionTyped { .. } | ft::ItemType::MapWildcard | ft::ItemType::MapTyped { .. } | ft::ItemType::MapKeyed { .. } | ft::ItemType::ArrayWildcard | ft::ItemType::ArrayTyped { .. } | ft::ItemType::NamedRecord { .. } => Class::Function,
            _ => Class::Other,
        };
        Ty { class, plural: matches!(t.occurrence, ft::Occurrence::ZeroOrMore | ft::Occurrence::OneOrMore), params: None }
    }

    /// The kinds of node a value of it can hold; every kind for item().
    pub fn kinds(&self) -> Kinds {
        match self.class {
            Class::Nodes(k) => k,
            Class::Item => NODES,
            _ => 0,
        }
    }
}

/// The usage an operand gets from its required type, whatever its
/// occurrence (XSLT 3.0 §19.8.4's type-determined usage); no type, item()*.
pub fn type_usage(t: Option<&Ty>) -> Usage {
    match t.map(|t| t.class) {
        Some(Class::Function) => Inspection,
        Some(Class::Atomic(_)) => Absorption,
        _ => Navigation,
    }
}

/// An operand of XSLT 3.0 §19.8.1's general streamability rules.
#[derive(Clone, Copy, Debug)]
pub struct Operand {
    pub v: Verdict,
    pub usage: Usage,
    pub higher_order: bool,
    pub choice: bool,
}

pub fn operand(v: Verdict, usage: Usage) -> Operand {
    Operand { v, usage, higher_order: false, choice: false }
}

impl Operand {
    pub fn higher_order(mut self, on: bool) -> Operand {
        self.higher_order = on;
        self
    }

    pub fn choice(mut self) -> Operand {
        self.choice = true;
        self
    }

    /// The adjusted sweep (XSLT 3.0 §19.8.1's table).
    fn adjusted(&self) -> Sweep {
        let Verdict { posture, sweep, kinds } = self.v;
        if sweep == FreeRanging || posture == Roaming {
            return FreeRanging;
        }
        if posture == Grounded {
            return sweep;
        }
        match self.usage {
            Absorption if has_children(kinds) => {
                if posture == Climbing {
                    FreeRanging
                } else {
                    Consuming
                }
            }
            Absorption | Inspection | Transmission => sweep,
            Navigation => FreeRanging,
        }
    }
}

pub fn has_children(k: Kinds) -> bool {
    k & (ELEMENT | DOCUMENT) != 0
}

/// XSLT 3.0 §19.8.1, its rules in order. SINGLE: the construct returns at
/// most one item, so a crawling operand it transmits is striding.
pub fn general_rules(ops: &[Operand], single: bool) -> Verdict {
    let kinds = ops.iter().filter(|o| o.usage == Transmission).fold(0, |k, o| k | o.v.kinds);
    if ops.iter().any(|o| o.adjusted() == FreeRanging) {
        return verdict(Roaming, FreeRanging, kinds);
    }
    let consuming: Vec<&Operand> = ops.iter().filter(|o| o.adjusted() == Consuming || o.usage == Transmission && o.v.posture != Grounded).collect();
    match consuming.as_slice() {
        [] => verdict(Grounded, Motionless, kinds),
        [o] => {
            if o.higher_order {
                verdict(Roaming, FreeRanging, kinds)
            } else if matches!(o.usage, Absorption | Inspection) {
                verdict(Grounded, Consuming, 0)
            } else if o.v.posture == Crawling && single {
                verdict(Striding, o.adjusted(), kinds)
            } else {
                verdict(o.v.posture, o.adjusted(), kinds)
            }
        }
        many => {
            let first = many[0].v.posture;
            if many.iter().all(|o| o.choice) {
                let p = many.iter().map(|o| o.v.posture).max().unwrap_or(Grounded);
                let s = many.iter().map(|o| o.adjusted()).max().unwrap_or(Motionless);
                verdict(p, s, kinds)
            } else if many.iter().all(|o| o.adjusted() == Motionless && o.v.posture == first) {
                verdict(first, Motionless, kinds)
            } else {
                verdict(Roaming, FreeRanging, kinds)
            }
        }
    }
}

/// XSLT 3.0 §19.8.5's streamability categories of a stylesheet function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Unclassified,
    Absorbing,
    Inspection,
    Filter,
    ShallowDescent,
    DeepDescent,
    Ascent,
}

impl Category {
    pub fn named(s: &str) -> Option<Category> {
        Some(match s {
            "unclassified" => Category::Unclassified,
            "absorbing" => Category::Absorbing,
            "inspection" => Category::Inspection,
            "filter" => Category::Filter,
            "shallow-descent" => Category::ShallowDescent,
            "deep-descent" => Category::DeepDescent,
            "ascent" => Category::Ascent,
            _ => return None,
        })
    }
}

/// A stylesheet function as a call on it is judged.
pub struct FnInfo {
    pub uri: String,
    pub local: String,
    pub category: Category,
    pub params: Vec<Option<Ty>>,
}

/// What the analysis of one stylesheet (or one expression) knows throughout.
#[derive(Default)]
pub struct Env {
    pub functions: Vec<FnInfo>,
    tokens: Cell<u32>,
}

impl Env {
    /// A number no other higher-order operand has (0 is none).
    fn token(&self) -> u32 {
        self.tokens.set(self.tokens.get() + 1);
        self.tokens.get()
    }
}

/// Where a call on fn:accumulator-after stands (XSLT 3.0 §19.8.9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// Inside a sequence constructor, in its instruction's focus.
    Body,
    /// In an xsl:accumulator-rule of that phase.
    Start,
    End,
}

/// A variable bound to a streamed value: a stylesheet function's streaming
/// parameter (XSLT 3.0 §19.8.5), or a quantified expression's variable.
#[derive(Clone, Debug)]
pub struct Bound {
    pub name: String,
    pub v: Verdict,
    /// Bound for each item, so a reference under a higher-order operand is
    /// still singular.
    pub each: bool,
}

/// The context an expression is assessed in (XSLT 3.0 §19.2 and §19.5), and
/// what encloses it.
#[derive(Clone)]
pub struct Ctx<'e> {
    pub env: &'e Env,
    pub posture: Posture,
    pub kinds: Kinds,
    /// The innermost higher-order operand around it, 0 for none, and the one
    /// around the outermost containing expression (fn:current's, XSLT 3.0
    /// §19.8.9.3).
    pub under: u32,
    pub root: u32,
    /// A pattern's predicate.
    pub in_pattern: bool,
    /// XSLT 3.0 §19.10's `processor extensions to the streamability rules',
    /// the CL engine's four: on for a stylesheet, off for the suite's
    /// posture-and-sweep rows.
    pub extensions: bool,
    /// The right operand of `!'.
    pub repeated: bool,
    pub after: Option<After>,
    /// A preceding sibling in the sequence constructor consumes.
    pub preceded: bool,
    /// The enclosing xsl:for-each-group's select, and the higher-order
    /// operand its body is.
    pub group: Option<(Verdict, u32)>,
    pub bound: Rc<Vec<Bound>>,
    /// The declared types of variables in scope, the last one first.
    pub types: Rc<Vec<(String, Ty)>>,
    pub namespaces: Rc<Vec<(String, String)>>,
}

pub const AXES: &[&str] = &["child", "descendant", "descendant-or-self", "parent", "ancestor", "ancestor-or-self", "following-sibling", "preceding-sibling", "following", "preceding", "self", "attribute", "namespace"];

pub fn is_step(sx: &Sx) -> bool {
    sx.head().is_some_and(|h| AXES.contains(&h))
}

fn is_root(sx: &Sx) -> bool {
    matches!(sx, Sx::List(v) if matches!(v.as_slice(), [Sx::Kw("root"), Sx::Kw("node")]))
}

fn kind_of(kind: &str) -> Kinds {
    match kind {
        "document-node" => DOCUMENT,
        "element" | "schema-element" => ELEMENT,
        "attribute" | "schema-attribute" => ATTRIBUTE,
        "text" => TEXT,
        "comment" => COMMENT,
        "processing-instruction" | "pi" => PI,
        "namespace-node" | "namespace" => NAMESPACE,
        _ => 0,
    }
}

/// What an axis reaches from nodes of these kinds (XSLT 3.0 §19.1.1's first
/// table).
fn reachable(axis: &str, from: Kinds) -> Kinds {
    let document_only = from & !DOCUMENT == 0 && from != 0;
    match axis {
        "self" => from,
        "attribute" if from & ELEMENT != 0 => ATTRIBUTE,
        "namespace" if from & ELEMENT != 0 => NAMESPACE,
        "child" | "descendant" if has_children(from) => CHILDREN,
        "following-sibling" | "preceding-sibling" | "following" | "preceding" if !document_only => CHILDREN,
        "parent" | "ancestor" if !document_only => ELEMENT | DOCUMENT,
        "ancestor-or-self" => reachable("ancestor", from) | from,
        "descendant-or-self" => reachable("descendant", from) | from,
        _ => 0,
    }
}

/// What a node test admits on an axis (its second table).
pub fn test_kinds(axis: &str, test: Option<&Sx>) -> Kinds {
    match test {
        Some(Sx::Kw("node")) => NODES,
        Some(Sx::List(v)) if v.first() == Some(&Sx::Kw("kind-test")) => match v.get(1) {
            Some(Sx::Kw(k)) => match kind_of(k) {
                0 => NODES,
                u => u,
            },
            _ => NODES,
        },
        // a namespace node's name is in no namespace, so a test that names
        // one selects nothing on that axis (XDM 3.1 §6.4)
        Some(Sx::List(v)) if axis == "namespace" && (matches!(v.first(), Some(Sx::Kw("qname" | "namespace"))) || matches!(v.as_slice(), [Sx::Kw("qname-uri" | "namespace-uri"), Sx::Str(u), ..] if !u.is_empty())) => 0,
        _ => match axis {
            "attribute" => ATTRIBUTE,
            "namespace" => NAMESPACE,
            _ => ELEMENT,
        },
    }
}

/// XSLT 3.0 §19.8.8.9's table.
fn axis_table(context: Posture, axis: &str, elements: bool) -> (Posture, Sweep) {
    let up = matches!(axis, "parent" | "ancestor" | "ancestor-or-self");
    let owned = matches!(axis, "attribute" | "namespace");
    match context {
        Climbing if up || axis == "self" => (Climbing, Motionless),
        Striding | Crawling if up => (Climbing, Motionless),
        Striding | Crawling | Climbing if owned => (Striding, Motionless),
        Striding if axis == "self" => (Striding, Motionless),
        Striding if axis == "child" => (Striding, Consuming),
        Striding if matches!(axis, "descendant" | "descendant-or-self") => (if elements { Crawling } else { Striding }, Consuming),
        Crawling if axis == "self" => (if elements { Crawling } else { Striding }, Motionless),
        _ => (Roaming, FreeRanging),
    }
}

/// A function name of a call or a reference: its prefix part and local name.
fn name_parts(name: &Sx) -> (Option<&Sx>, &str) {
    match name {
        Sx::Str(s) => (None, s),
        Sx::List(v) if v.first() == Some(&Sx::Kw("qfunc")) => match (v.get(1), v.get(2)) {
            (p, Some(Sx::Str(l))) => (p, l),
            _ => (None, ""),
        },
        _ => (None, ""),
    }
}

/// The functions that read the context item, the position or the size when
/// called with no argument — and those a focus-free predicate may not hold.
const FOCUS: &[&str] = &["position", "last", "name", "local-name", "string", "number", "root", "has-children", "path", "generate-id", "base-uri", "document-uri", "namespace-uri", "node-name", "nilled", "data", "normalize-space", "string-length"];

fn children(sx: &Sx) -> Vec<&Sx> {
    match sx {
        Sx::List(v) => v.iter().collect(),
        Sx::Pair(a, b) => vec![a, b],
        _ => Vec::new(),
    }
}

/// A call's name when it is unprefixed (the function namespace).
fn plain_call(sx: &Sx) -> Option<&str> {
    match sx {
        Sx::List(v) if v.first() == Some(&Sx::Kw("call")) => match v.get(1) {
            Some(Sx::Str(n)) => Some(n),
            _ => None,
        },
        _ => None,
    }
}

fn is_call_of(sx: &Sx, name: &str) -> bool {
    matches!(sx, Sx::List(v) if v.len() == 2 && v[0] == Sx::Kw("call") && name_parts(&v[1]).1 == name)
}

fn positive_integer(sx: &Sx) -> bool {
    matches!(sx, Sx::List(v) if v.len() == 2 && v[0] == Sx::Kw("number") && matches!(&v[1], Sx::Int(i) if !i.starts_with('-') && i != "0"))
}

/// A predicate a reader decides by counting the siblings a step selects: an
/// integer, position() compared with one or with a range of two, and those
/// joined by `and' and `or'. XSLT 3.0 §19.8.10 lists them as not
/// motionless; admitting them is one of the extensions XSLT 3.0 §19.10
/// allows, the CL engine's.
fn counted(sx: &Sx) -> bool {
    if positive_integer(sx) {
        return true;
    }
    let v = sx.items();
    match sx.head() {
        Some("and" | "or") if v.len() == 3 => counted(&v[1]) && counted(&v[2]),
        Some(h @ ("=" | "eq" | "ne" | "<" | "lt" | "<=" | "le" | ">" | "gt" | ">=" | "ge")) if v.len() == 3 => {
            let range = |r: &Sx| r.is_form("to") && r.items().len() == 3 && positive_integer(&r.items()[1]) && positive_integer(&r.items()[2]);
            is_call_of(&v[1], "position") && (positive_integer(&v[2]) || matches!(h, "=" | "eq") && range(&v[2])) || positive_integer(&v[1]) && is_call_of(&v[2], "position")
        }
        _ => false,
    }
}

/// Does it call or reference position, last or function-lookup outside a
/// nested predicate (XSLT 3.0 §19.8.10)?
fn positional_call(sx: &Sx) -> bool {
    let named = |n: &Sx| matches!(name_parts(n).1, "position" | "last" | "function-lookup");
    match sx {
        Sx::List(v) => match sx.head() {
            Some("call") => v.get(1).is_some_and(named) || v[1..].iter().any(positional_call),
            Some("named-fn-ref") => matches!(v.get(1), Some(n @ Sx::Str(_)) if named(n)),
            Some("filter") => v.get(1).is_some_and(positional_call),
            Some(h) if AXES.contains(&h) => false,
            _ => v.iter().any(positional_call),
        },
        Sx::Pair(a, b) => positional_call(a) || positional_call(b),
        _ => false,
    }
}

/// `document-node(element(X))', the one item type that cannot be matched
/// without reading the document (XSLT 3.0 §19.8.8.5).
fn document_with_element(t: &Sx) -> bool {
    match t.items().get(1) {
        Some(Sx::List(v)) => matches!(v.as_slice(), [Sx::Kw("kind-test"), Sx::Kw("document-node"), Sx::List(i), ..] if matches!(i.get(1), Some(Sx::Kw("element" | "schema-element")))),
        _ => false,
    }
}

const SCHEMA_NS: &str = "http://www.w3.org/2001/XMLSchema";

impl<'e> Ctx<'e> {
    pub fn new(env: &'e Env) -> Ctx<'e> {
        Ctx { env, posture: Striding, kinds: NODES, under: 0, root: 0, in_pattern: false, extensions: false, repeated: false, after: None, preceded: false, group: None, bound: Default::default(), types: Default::default(), namespaces: Default::default() }
    }

    /// This context with another context posture and item type, nothing else
    /// changed.
    pub fn at(&self, posture: Posture, kinds: Kinds) -> Ctx<'e> {
        Ctx { posture, kinds, ..self.clone() }
    }

    pub fn under_higher_order(&self) -> Ctx<'e> {
        Ctx { under: self.env.token(), ..self.clone() }
    }

    /// What of the enclosing group survives a new focus: a grounded
    /// population's alone (XSLT 3.0 §19.8.9.4's third condition).
    pub fn carried_group(&self) -> Option<(Verdict, u32)> {
        self.group.filter(|(v, _)| v.posture == Grounded)
    }

    /// The context an expression evaluated in a focus of its own stands in.
    fn refocused(&self, posture: Posture, kinds: Kinds) -> Ctx<'e> {
        Ctx { posture, kinds, group: self.carried_group(), after: None, ..self.clone() }
    }

    fn uri(&self, prefix: &Sx) -> Option<String> {
        match prefix {
            Sx::Str(p) => self.namespaces.iter().find(|(q, _)| q == p).map(|(_, u)| u.clone()).or_else(|| xquery_parser::write::IMPLICIT_NAMESPACES.iter().find(|(q, _)| q == p).map(|(_, u)| u.to_string())),
            Sx::List(v) if v.first() == Some(&Sx::Kw("uri")) => match v.get(1) {
                Some(Sx::Str(u)) => Some(u.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    fn variable(&self, name: &Sx) -> String {
        match name {
            Sx::Var(uri, local) => super::compile::wire(uri, local),
            Sx::Str(s) => match s.split_once(':') {
                Some((p, l)) => super::compile::wire(&self.uri(&Sx::str(p)).unwrap_or_default(), l),
                None => s.clone(),
            },
            _ => String::new(),
        }
    }

    fn declared(&self, name: &Sx) -> Option<&Ty> {
        let name = self.variable(name);
        self.types.iter().rev().find(|(n, _)| *n == name).map(|(_, t)| t)
    }

    /// EXPR as an operand with USAGE, a higher-order one when asked.
    pub fn op(&self, sx: &Sx, usage: Usage) -> Operand {
        operand(self.of(sx), usage)
    }

    fn op_higher(&self, sx: &Sx, usage: Usage) -> Operand {
        operand(self.under_higher_order().of(sx), usage).higher_order(true)
    }

    /// Every expression an operand; the last usage repeats.
    fn rules(&self, args: &[Sx], usages: &[Usage], single: bool) -> Verdict {
        let ops: Vec<Operand> = args.iter().enumerate().map(|(i, a)| self.op(a, *usages.get(i).or(usages.last()).unwrap_or(&Navigation))).collect();
        general_rules(&ops, single)
    }

    /// The posture, sweep and node kinds of an expression.
    pub fn of(&self, sx: &Sx) -> Verdict {
        let Some(h) = sx.head() else { return STILL };
        let v = sx.items();
        let a = &v[1..];
        match h {
            "literal" | "number" | "qname-literal" | "placeholder" | "inline-fn" => STILL,
            "variable" => self.of_variable(&a[0]),
            "context-item" => verdict(self.posture, Motionless, self.kinds),
            "sequence" => self.rules(a, &[Transmission], false),
            "if" => general_rules(&[self.op(&a[0], Inspection), self.op(&a[1], Transmission).choice(), self.op(&a[2], Transmission).choice()], false),
            "for" | "let" => self.of_binding(h, a),
            "some" | "every" => self.of_quantified(a),
            "instance-of" => self.rules(&a[..1], &[if document_with_element(&a[1]) { Absorption } else { Inspection }], false),
            "cast" | "castable" => self.rules(&a[..1], &[Absorption], false),
            "treat" if document_with_element(&a[1]) => ROAMING,
            "treat" => self.rules(&a[..1], &[Transmission], false),
            "union" | "intersect" | "except" => self.of_set(h, &a[0], &a[1]),
            "call" => self.of_call(a),
            "keyword-argument" => self.of(&a[1]),
            "simple-map" => {
                let l = self.of(&a[0]);
                let r = Ctx { repeated: true, ..self.refocused(l.posture, l.kinds) }.of(&a[1]);
                verdict(r.posture, l.sweep.max(r.sweep), r.kinds)
            }
            "pipeline" | "but-with" | "coerce" => ROAMING,
            "path" => self.of_path(a),
            "filter" => self.of_filter(&a[0], &a[1..]),
            // a focus-dependent function referenced from a streamed context
            // would hold the node (XSLT 3.0 §19.8.8.15)
            "named-fn-ref" => match (&a[0], &a[1]) {
                (Sx::Str(l), Sx::Int(n)) if self.posture != Grounded && focus_dependent("fn", l, n.parse().unwrap_or(0)) => ROAMING,
                _ => STILL,
            },
            "map-ctor" => self.of_map(a),
            _ if AXES.contains(&h) => self.of_step(h, a.first(), a.get(1..).unwrap_or(&[])),
            _ => match IrHead::find(XPATH_IR_HEADS, h).map(|i| i.kind) {
                Some("arithmetic" | "general-comparison" | "value-comparison" | "sequence-op" | "type" | "operator") => self.rules(a, &[Absorption], false),
                Some("node-comparison" | "logical") => self.rules(a, &[Inspection], false),
                Some("constructor") => self.rules(a, &[Navigation], false),
                Some("stamp") => a.last().map_or(STILL, |e| self.of(e)),
                _ => ROAMING,
            },
        }
    }

    /// XSLT 3.0 §19.8.8.12.
    fn of_variable(&self, name: &Sx) -> Verdict {
        let wire = self.variable(name);
        match self.bound.iter().rev().find(|b| b.name == wire) {
            None => verdict(Grounded, Motionless, self.declared(name).map_or(NODES, Ty::kinds)),
            // not a singular reference to a streaming parameter
            Some(b) if !b.each && (self.under != 0 || self.repeated) => verdict(Roaming, FreeRanging, b.v.kinds),
            Some(b) => b.v,
        }
    }

    /// XSLT 3.0 §19.8.8.1 (for) and the let expression: let $v := N return T.
    fn of_binding(&self, h: &str, a: &[Sx]) -> Verdict {
        let mut ops: Vec<Operand> = a[0].items().iter().map(|b| self.op(b.items().get(2).unwrap_or(&Sx::Nil), Navigation)).collect();
        if h == "for" {
            if ops.iter().any(|o| o.v.posture != Grounded) {
                return ROAMING;
            }
            ops.push(self.op_higher(&a[1], Transmission));
        } else {
            ops.push(self.op(&a[1], Transmission));
        }
        general_rules(&ops, false)
    }

    /// XSLT 3.0 §19.8.8.2; its note lets a processor bind the variable to a
    /// streamed node, an extension here.
    fn of_quantified(&self, a: &[Sx]) -> Verdict {
        let ins: Vec<Operand> = a[0].items().iter().map(|b| self.op(b.items().get(2).unwrap_or(&Sx::Nil), Navigation)).collect();
        if !self.extensions || ins.iter().all(|o| o.v.posture == Grounded) {
            let mut ops = ins;
            ops.push(self.op_higher(&a[1], Inspection));
            return general_rules(&ops, false);
        }
        let mut bound = (*self.bound).clone();
        for (b, o) in a[0].items().iter().zip(&ins) {
            bound.push(Bound { name: self.variable(b.items().get(1).unwrap_or(&Sx::Nil)), v: verdict(o.v.posture, Motionless, o.v.kinds), each: true });
        }
        let inner = Ctx { bound: Rc::new(bound), ..self.clone() };
        let mut ops: Vec<Operand> = ins.into_iter().map(|o| operand(o.v, Absorption)).collect();
        ops.push(inner.op_higher(&a[1], Inspection));
        general_rules(&ops, false)
    }

    /// XSLT 3.0 §19.8.8.17: an xsl:map of xsl:map-entry instructions.
    fn of_map(&self, entries: &[Sx]) -> Verdict {
        let mut sweep = Motionless;
        for e in entries {
            let Sx::Pair(k, x) = e else { return ROAMING };
            if matches!(**k, Sx::Kw("entries")) {
                return ROAMING;
            }
            let r = general_rules(&[self.op(k, Absorption), self.op(x, Navigation)], false);
            if r.posture == Roaming || r.sweep == FreeRanging {
                return ROAMING;
            }
            sweep = sweep.max(r.sweep);
        }
        verdict(Grounded, sweep, 0)
    }

    /// XSLT 3.0 §19.8.8.9, its rules in order.
    pub fn of_step(&self, axis: &str, test: Option<&Sx>, preds: &[Sx]) -> Verdict {
        let kinds = reachable(axis, self.kinds) & test_kinds(axis, test);
        match self.posture {
            Grounded => return verdict(Grounded, Motionless, kinds),
            Roaming => return verdict(Roaming, FreeRanging, kinds),
            _ if kinds == 0 => return STILL,
            Striding if matches!(axis, "descendant" | "descendant-or-self") && preds.iter().any(|p| self.fixed_number(p)) => return verdict(Striding, Consuming, kinds),
            _ => {}
        }
        let (p, s) = axis_table(self.posture, axis, kinds & ELEMENT != 0);
        if preds.iter().any(|x| !self.motionless_predicate(x, p, kinds)) {
            return verdict(Roaming, FreeRanging, kinds);
        }
        verdict(p, s, kinds)
    }

    /// Is the predicate motionless in the focus it has?
    pub fn motionless_predicate(&self, p: &Sx, posture: Posture, kinds: Kinds) -> bool {
        Ctx { under: self.env.token(), ..self.refocused(posture, kinds) }.of(p).sweep == Motionless
    }

    /// A predicate statically numeric and independent of the focus, which
    /// selects at most one node (XSLT 3.0 §19.8.8.9 and §19.8.8.10).
    fn fixed_number(&self, p: &Sx) -> bool {
        fn free(x: &Sx) -> bool {
            match x {
                Sx::List(v) => match x.head() {
                    Some("context-item" | "path" | "filter") => false,
                    Some(h) if AXES.contains(&h) => false,
                    Some("call") if plain_call(x).is_some_and(|n| FOCUS.contains(&n)) => false,
                    _ => v.iter().all(free),
                },
                Sx::Pair(a, b) => free(a) && free(b),
                _ => true,
            }
        }
        free(p) && self.static_class(p, false) == Some(Class::Atomic(Family::Numeric))
    }

    /// The class of an expression's static type, None unknown: the CL
    /// engine's STATIC-TYPE-OF as far as a predicate asks it. SIGNATURE: and,
    /// where that does not know, a built-in's declared result and the shape
    /// of a step, a path or a filter.
    fn static_class(&self, sx: &Sx, signature: bool) -> Option<Class> {
        const YES: Class = Class::Atomic(Family::NotNumeric);
        let h = sx.head()?;
        let a = &sx.items()[1..];
        let known = match h {
            "literal" => Some(YES),
            "number" => Some(Class::Atomic(Family::Numeric)),
            "qname-literal" => Some(YES),
            "context-item" => Some(Class::Item),
            "sequence" => {
                let mut all = a.iter().map(|x| self.static_class(x, false));
                match all.next() {
                    None => Some(Class::Other),
                    Some(first) => all.fold(first, join),
                }
            }
            "if" => join(self.static_class(&a[1], false), self.static_class(&a[2], false)),
            "to" => Some(Class::Atomic(Family::Numeric)),
            "union" | "intersect" | "except" => Some(Class::Nodes(NODES)),
            "some" | "every" | "castable" | "instance-of" | "string-concat" => Some(YES),
            "named-fn-ref" | "inline-fn" => Some(Class::Function),
            "keyword-argument" => self.static_class(&a[1], false),
            "call" if name_parts(&a[0]).0.is_some() => self.result_class(&a[0], &a[1..]),
            _ if AXES.contains(&h) => Some(Class::Nodes(NODES)),
            _ => match IrHead::find(XPATH_IR_HEADS, h).map(|i| i.kind) {
                Some("value-comparison" | "general-comparison" | "node-comparison" | "logical") => Some(YES),
                Some("stamp") => a.last().and_then(|e| self.static_class(e, false)),
                _ => None,
            },
        };
        if known.is_some() || !signature {
            return known;
        }
        match h {
            "path" => a.last().and_then(|e| self.static_class(e, true)),
            "filter" => self.static_class(&a[0], true),
            "call" => match name_parts(&a[0]).1 {
                "key" | "document" => Some(Class::Nodes(NODES)),
                _ => self.result_class(&a[0], &a[1..]),
            },
            _ => None,
        }
    }

    /// The class of a built-in function's declared result.
    fn result_class(&self, name: &Sx, args: &[Sx]) -> Option<Class> {
        let prefix = self.builtin_prefix(name)?;
        if args.iter().any(|x| x.is_form("placeholder")) {
            return Some(Class::Function);
        }
        let local = name_parts(name).1;
        let id = ft::function_id(namespace_of(prefix), local, args.len())?;
        ft::signature_of(id).map(|s| Ty::of_declared(&s.result).class)
    }

    /// Can the predicate depend on the position (XSLT 3.0 §19.8.10's
    /// non-positional predicate, negated)?
    pub fn positional(&self, p: &Sx) -> bool {
        positional_call(p) || !matches!(self.static_class(p, true), Some(Class::Atomic(Family::NotNumeric) | Class::Nodes(_) | Class::Function | Class::Other))
    }

    /// A predicate a motionless pattern admits on a step that matches KINDS.
    fn pattern_predicate(&self, p: &Sx, kinds: Kinds) -> bool {
        self.extensions && counted(p) || self.motionless_predicate(p, Striding, kinds) && !self.positional(p)
    }

    /// A RelativePathExpr that is also a motionless pattern (XSLT 3.0
    /// §19.8.8.8's scanning expression).
    fn scanning(&self, steps: &[Sx]) -> bool {
        // a streaming parameter at its head stands where the pattern's
        // context would (XSLT 3.0 §19.8.5.6's example, $input//comment())
        let steps = match steps {
            [first, rest @ ..] if !rest.is_empty() && first.is_form("variable") && {
                let n = self.variable(&first.items()[1]);
                self.bound.iter().rev().find(|b| b.name == n).is_some_and(|b| b.v.posture == Striding)
            } => rest,
            s => s,
        };
        steps.iter().any(is_step)
            && steps.iter().all(|s| {
                is_root(s)
                    || s.is_form("context-item")
                    || matches!(s.head(), Some(h @ ("child" | "descendant" | "descendant-or-self" | "self" | "attribute" | "namespace")) if {
                        let v = s.items();
                        let kinds = test_kinds(h, v.get(1));
                        v.iter().skip(2).all(|p| self.pattern_predicate(p, kinds))
                    })
            })
    }

    /// The `/' at a path's head: XSLT 3.0 §19.8.8.8 writes it as a call on
    /// fn:root, which XSLT 3.0 §19.8.9.18 rewrites.
    fn of_root(&self) -> Verdict {
        match self.posture {
            Grounded => verdict(Grounded, Motionless, DOCUMENT),
            Roaming => verdict(Roaming, FreeRanging, DOCUMENT),
            Striding if self.kinds == DOCUMENT => verdict(Striding, Motionless, DOCUMENT),
            _ => verdict(Climbing, Motionless, DOCUMENT),
        }
    }

    /// XSLT 3.0 §19.8.8.8: each operand in the context everything to its
    /// left sets; a roaming prefix that is a scanning expression is judged
    /// again.
    fn of_path(&self, steps: &[Sx]) -> Verdict {
        let mut v = verdict(self.posture, Motionless, self.kinds);
        for (i, s) in steps.iter().enumerate() {
            let mut cx = if i == 0 { self.at(v.posture, v.kinds) } else { self.refocused(v.posture, v.kinds) };
            // a set operator that is not the path's last operand gets the
            // specification's rules alone, as the suite's sx-union-202 asks
            if matches!(s.head(), Some("union" | "intersect" | "except")) && i + 1 < steps.len() {
                cx.extensions = false;
            }
            let r = if is_root(s) { cx.of_root() } else { cx.of(s) };
            v = verdict(r.posture, v.sweep.max(r.sweep), r.kinds);
            if v.posture == Roaming && self.scanning(&steps[..=i]) {
                v = verdict(if v.kinds & ELEMENT != 0 { Crawling } else { Striding }, Consuming, v.kinds);
            }
        }
        v
    }

    /// XSLT 3.0 §19.8.8.10; a dynamic call and a lookup are written as a
    /// filter too (XSLT 3.0 §19.8.8.11 and §19.8.8.18).
    fn of_filter(&self, base: &Sx, preds: &[Sx]) -> Verdict {
        let b = match preds.first().and_then(Sx::head) {
            Some(h @ ("dynamic-call" | "lookup-op")) => {
                let v = if h == "dynamic-call" { self.of_dynamic_call(base, &preds[0]) } else { self.of_lookup(base, &preds[0]) };
                let rest = &preds[1..];
                return match rest.first().and_then(Sx::head) {
                    None if rest.is_empty() => v,
                    Some("dynamic-call" | "lookup-op") => self.of_filter(&Sx::form("filter", vec![base.clone(), preds[0].clone()]), rest),
                    _ => self.filter_over(v, rest),
                };
            }
            _ => self.of(base),
        };
        self.filter_over(b, preds)
    }

    fn filter_over(&self, b: Verdict, preds: &[Sx]) -> Verdict {
        if b.posture == Crawling && preds.iter().any(|p| self.fixed_number(p)) {
            verdict(Striding, b.sweep, b.kinds)
        } else if preds.iter().all(|p| self.motionless_predicate(p, b.posture, b.kinds)) {
            b
        } else {
            verdict(Roaming, FreeRanging, b.kinds)
        }
    }

    fn of_dynamic_call(&self, base: &Sx, call: &Sx) -> Verdict {
        let params = self.function_params(base);
        let mut ops = vec![self.op(base, Inspection)];
        for (i, x) in call.items()[1..].iter().filter(|x| !x.is_form("placeholder")).enumerate() {
            ops.push(self.op(x, params.as_ref().map_or(Navigation, |p| type_usage(p.get(i).and_then(Option::as_ref)))));
        }
        general_rules(&ops, false)
    }

    fn of_lookup(&self, base: &Sx, lookup: &Sx) -> Verdict {
        let mut ops = vec![self.op(base, Inspection)];
        if let Some(k @ Sx::List(_)) = lookup.items().get(1) {
            ops.push(self.op(k, Absorption));
        }
        general_rules(&ops, false)
    }

    /// The parameter types of the function item an expression is, where the
    /// expression says; None where it does not.
    fn function_params(&self, sx: &Sx) -> Option<Vec<Option<Ty>>> {
        let a = sx.items();
        match sx.head()? {
            "inline-fn" => Some(a[1].items().iter().map(|p| p.items().get(2).and_then(Ty::of)).collect()),
            "named-fn-ref" => {
                let Some(Sx::Int(n)) = a.get(2) else { return None };
                let n: usize = n.parse().ok()?;
                match &a[1] {
                    Sx::Str(l) => Some(self.builtin_params("fn", l, n)),
                    name => {
                        let (p, l) = name_parts(name);
                        let uri = self.uri(p?)?;
                        self.env.functions.iter().find(|f| f.uri == uri && f.local == l && f.params.len() == n).map(|f| f.params.clone())
                    }
                }
            }
            "variable" => self.declared(&a[1])?.params.clone(),
            _ => None,
        }
    }

    /// A built-in's parameter types at an arity, None where none is declared.
    fn builtin_params(&self, prefix: &str, local: &str, arity: usize) -> Vec<Option<Ty>> {
        let s = ft::function_id(namespace_of(prefix), local, arity).and_then(ft::signature_of);
        let family = format!("{prefix}:{local}");
        let any = ft::VARIADIC_SIGNATURES.iter().find(|(n, _)| *n == family).map(|(_, v)| &v.param);
        (0..arity).map(|i| s.and_then(|s| s.params.get(i)).or(any).map(Ty::of_declared)).collect()
    }

    /// XSLT 3.0 §19.8.8.4, its rules in order, with the CL engine's four
    /// extensions (XSLT 3.0 §19.10) before the fourth.
    fn of_set(&self, h: &str, lhs: &Sx, rhs: &Sx) -> Verdict {
        let (l, r) = (self.of(lhs), self.of(rhs));
        let kinds = l.kinds | r.kinds;
        let sweep = l.sweep.max(r.sweep);
        let still = |v: Verdict| v.posture == Grounded && v.sweep == Motionless;
        if sweep == FreeRanging {
            return verdict(Roaming, FreeRanging, kinds);
        }
        if still(l) {
            return verdict(r.posture, r.sweep, kinds);
        }
        if still(r) {
            return verdict(l.posture, l.sweep, kinds);
        }
        if l.posture == Climbing && r.posture == Climbing {
            return verdict(Climbing, sweep, kinds);
        }
        let down = |p: Posture| matches!(p, Striding | Crawling);
        if self.extensions {
            let owned = |v: Verdict| v.kinds != 0 && v.kinds & !(ATTRIBUTE | NAMESPACE) == 0;
            // a subset keeps its base's posture
            if h != "union" && down(l.posture) && matches!(r.posture, Striding | Crawling | Climbing) {
                return verdict(l.posture, sweep, l.kinds);
            }
            // nodes of one depth, or none of them an element, cannot nest
            if l.posture == Striding && r.posture == Striding && (same_depth(lhs, rhs) || kinds & ELEMENT == 0) {
                return verdict(Striding, sweep, kinds);
            }
            // an ancestor's attributes are there wherever the ancestor is
            if l.posture == Climbing && r.posture == Striding && owned(r) || r.posture == Climbing && l.posture == Striding && owned(l) {
                return verdict(Climbing, sweep, kinds);
            }
        }
        if down(l.posture) && down(r.posture) {
            return verdict(Crawling, sweep, kinds);
        }
        verdict(Roaming, FreeRanging, kinds)
    }

    /// The prefix XSLT 3.0 §19.8.9 lists a name's namespace under.
    fn builtin_prefix(&self, name: &Sx) -> Option<&'static str> {
        match name_parts(name) {
            (None, _) => Some("fn"),
            (Some(p), _) => {
                let uri = self.uri(p)?;
                ["fn", "math", "map", "array"].into_iter().find(|p| namespace_of(p) == uri)
            }
        }
    }

    /// XSLT 3.0 §19.8.8.14: a constructor function is a cast, a stylesheet
    /// function's call goes by its category, a built-in's by XSLT 3.0
    /// §19.8.9.
    fn of_call(&self, a: &[Sx]) -> Verdict {
        let (name, args) = (&a[0], &a[1..]);
        if name_parts(name).0.and_then(|p| self.uri(p)).as_deref() == Some(SCHEMA_NS) {
            return self.rules(args, &[Absorption], false);
        }
        match self.builtin_prefix(name) {
            Some(p) => self.of_builtin(p, name_parts(name).1, args, 0),
            None => self.of_stylesheet_call(name, args).unwrap_or(ROAMING),
        }
    }

    fn of_builtin(&self, prefix: &str, local: &str, args: &[Sx], depth: usize) -> Verdict {
        let rows: Vec<&Row> = STREAM_USAGES.iter().filter(|(p, l, _)| *p == prefix && *l == local).map(|(_, _, r)| r).collect();
        let n = args.len();
        if depth > 2 {
            return ROAMING;
        }
        if args.iter().any(|x| x.is_form("placeholder")) {
            return self.of_partial(prefix, local, args);
        }
        let single = matches!(local, "head" | "exactly-one" | "zero-or-one");
        let mut special = None;
        // the longest shorter proforma, and the shortest longer one: XSLT 3.0
        // §19.8.9 writes fn:concat's at four arguments for every arity
        let (mut shorter, mut longer): (Option<(usize, &[Usage])>, Option<(usize, &[Usage])>) = (None, None);
        for r in &rows {
            match r {
                Row::Proforma(k, us) if *k == n => return self.rules(args, &self.refined(local, args, us), single),
                Row::Proforma(k, us) if *k < n && shorter.is_none_or(|(b, _)| *k > b) => shorter = Some((*k, us)),
                Row::Proforma(k, us) if *k > n && longer.is_none_or(|(b, _)| *k < b) => longer = Some((*k, us)),
                Row::Special(id) => special = special.or(Some(*id)),
                _ => {}
            }
        }
        if let Some(ts) = rows.iter().find_map(|r| if let Row::Equivalent(k, ts) = r { (*k == n).then_some(*ts) } else { None }) {
            let mut given = args.iter();
            let full: Vec<Sx> = ts.iter().map(|t| match *t {
                "." => Sx::form("context-item", vec![]),
                "/" => Sx::form("path", vec![Sx::form("root", vec![Sx::Kw("node")])]),
                _ => given.next().cloned().unwrap_or_else(|| Sx::form("literal", vec![Sx::Nil])),
            }).collect();
            return self.of_builtin(prefix, local, &full, depth + 1);
        }
        if let Some(id) = special {
            return self.of_special(id, args);
        }
        if let Some((_, us)) = shorter.or(longer) {
            return self.rules(args, us, false);
        }
        if rows.is_empty() {
            return self.rules(args, &[Navigation], false);
        }
        ROAMING
    }

    /// fn:fold-left, fn:for-each and fn:for-each-pair use a sequence by the
    /// type of the parameter it is passed to, where the function says (XSLT
    /// 3.0 §19.8.9.8, §19.8.9.10 and §19.8.9.11).
    fn refined(&self, local: &str, args: &[Sx], usages: &[Usage]) -> Vec<Usage> {
        let mut us = usages.to_vec();
        let by: &[(usize, usize)] = match local {
            "fold-left" => &[(0, 1)],
            "for-each" => &[(0, 0)],
            "for-each-pair" => &[(0, 0), (1, 1)],
            _ => return us,
        };
        if let Some(params) = args.last().and_then(|f| self.function_params(f)) {
            for (i, j) in by {
                if let Some(u) = us.get_mut(*i) {
                    *u = type_usage(params.get(*j).and_then(Option::as_ref));
                }
            }
        }
        us
    }

    /// XSLT 3.0 §19.8.8.14 with `?' arguments.
    fn of_partial(&self, prefix: &str, local: &str, args: &[Sx]) -> Verdict {
        if self.posture != Grounded && focus_dependent(prefix, local, args.len()) {
            return ROAMING;
        }
        let params = self.builtin_params(prefix, local, args.len());
        let ops: Vec<Operand> = args.iter().zip(&params).filter(|(x, _)| !x.is_form("placeholder")).map(|(x, t)| self.op(x, type_usage(t.as_ref()))).collect();
        general_rules(&ops, false)
    }

    /// The functions with a section of their own.
    fn of_special(&self, id: &str, args: &[Sx]) -> Verdict {
        match id {
            "streamability-fn-last" => {
                if matches!(self.posture, Striding | Crawling | Roaming) {
                    ROAMING
                } else {
                    STILL
                }
            }
            "streamability-fn-root" => {
                let x = args.first().map_or(verdict(self.posture, Motionless, self.kinds), |a| self.of(a));
                if x.posture == Striding && x.kinds == DOCUMENT {
                    return x;
                }
                let r = self.at(x.posture, x.kinds).of_step("ancestor-or-self", Some(&Sx::Kw("node")), &[]);
                verdict(if r.posture == Crawling { Striding } else { r.posture }, x.sweep.max(r.sweep), r.kinds)
            }
            "streamability-fn-position" | "streamability-fn-current-grouping-key" | "streamability-fn-current-merge-group" | "streamability-fn-current-merge-key" => STILL,
            "streamability-fn-accumulator-before" => {
                if args.first().is_none_or(|a| self.of(a).sweep == Motionless) {
                    STILL
                } else {
                    ROAMING
                }
            }
            // XSLT 3.0 §19.8.9.1's nine rules, in order
            "streamability-fn-accumulator-after" => {
                let sweep = if args.first().is_some_and(|a| self.of(a).sweep != Motionless) {
                    FreeRanging
                } else if self.posture == Grounded || !has_children(self.kinds) {
                    Motionless
                } else {
                    match self.after {
                        Some(After::End) => Motionless,
                        Some(After::Body) if self.preceded => Motionless,
                        Some(After::Body) => Consuming,
                        Some(After::Start) | None => FreeRanging,
                    }
                };
                verdict(Grounded, sweep, 0)
            }
            "streamability-fn-current" => {
                if self.in_pattern {
                    verdict(Climbing, Motionless, self.kinds)
                } else if self.posture == Grounded {
                    STILL
                } else if self.under != self.root {
                    verdict(Climbing, Motionless, self.kinds)
                } else {
                    verdict(self.posture, Motionless, self.kinds)
                }
            }
            // a grounded population's group is read again at no cost
            "streamability-fn-current-group" => match self.group {
                Some((v, _)) if v.posture == Grounded => STILL,
                Some((v, token)) if token == self.under => v,
                _ => ROAMING,
            },
            "streamability-fn-fold-right" => self.rules(args, &[Navigation, Absorption, Inspection], false),
            "streamability-fn-function-lookup" => self.rules(args, &[Absorption, Absorption], false),
            "streamability-fn-innermost" | "streamability-fn-reverse" => self.rules(args, &[Navigation], false),
            "streamability-fn-outermost" => self.rules(args, &[Transmission], true),
            _ => ROAMING,
        }
    }

    /// An instruction's outermost expression: fn:current counts the
    /// higher-order operands inside it alone.
    pub fn outermost(&self) -> Ctx<'e> {
        Ctx { root: self.under, ..self.clone() }
    }

    /// XSLT 3.0 §19.8.5: a call on a stylesheet function by its category;
    /// None where the name is no stylesheet function's.
    fn of_stylesheet_call(&self, name: &Sx, args: &[Sx]) -> Option<Verdict> {
        let (p, local) = name_parts(name);
        let uri = self.uri(p?)?;
        let f = self.env.functions.iter().find(|f| f.uri == uri && f.local == local && f.params.len() == args.len())?;
        let Some(first) = args.first() else { return Some(STILL) };
        let cx = self.outermost();
        let rest: Vec<Operand> = args.iter().zip(&f.params).skip(1).map(|(a, t)| cx.op(a, type_usage(t.as_ref()))).collect();
        let with = |o: Operand| {
            let mut ops = vec![o];
            ops.extend(rest.iter().copied());
            general_rules(&ops, false)
        };
        let declared = f.params[0].as_ref();
        Some(match f.category {
            Category::Unclassified => with(cx.op(first, type_usage(declared))),
            Category::Absorbing => {
                let o = cx.op(first, Absorption);
                if o.v.posture == Crawling {
                    ROAMING
                } else {
                    with(o)
                }
            }
            Category::Inspection => with(cx.op(first, Inspection)),
            Category::Filter => with(cx.op(first, Transmission)),
            Category::ShallowDescent | Category::DeepDescent => {
                let x = self.of(first);
                let v0 = type_adjusted(x, declared);
                let v1 = general_rules(&rest, false);
                if !matches!(v0.posture, Striding | Grounded) || v1.posture != Grounded || v0.sweep == Consuming && v1.sweep == Consuming || v0.sweep == FreeRanging || v1.sweep == FreeRanging {
                    ROAMING
                } else if v0.posture == Grounded {
                    verdict(Grounded, v0.sweep.max(v1.sweep), 0)
                } else {
                    let leaf = !has_children(declared.map_or(NODES, Ty::kinds)) || !has_children(x.kinds);
                    verdict(if f.category == Category::ShallowDescent { v0.posture } else { Crawling }, if leaf { v0.sweep } else { Consuming }, 0)
                }
            }
            // a streamed argument's ancestors are returned, so the call
            // climbs though its argument is only inspected
            Category::Ascent => {
                let o = cx.op(first, Inspection);
                let v = with(o);
                if v.posture == Roaming || v.sweep != Motionless {
                    ROAMING
                } else if v.posture == Grounded && o.v.posture == Grounded {
                    STILL
                } else {
                    verdict(Climbing, Motionless, o.v.kinds)
                }
            }
        })
    }

    /// Is the pattern motionless (XSLT 3.0 §19.8.10): every step on an axis
    /// a pattern admits, every predicate motionless and not positional, and
    /// no variable, key or id at its head?
    pub fn motionless_pattern(&self, sx: &Sx) -> bool {
        let admits = |p: &Sx, kinds: Kinds| Ctx { in_pattern: true, ..self.clone() }.motionless_predicate(p, Striding, kinds) && !self.positional(p);
        if is_root(sx) {
            return true;
        }
        let v = sx.items();
        match sx.head() {
            Some("context-item") => true,
            Some("union" | "intersect" | "except") => self.motionless_pattern(&v[1]) && self.motionless_pattern(&v[2]),
            Some("path") => v[1..].iter().all(|s| self.motionless_pattern(s)),
            Some("filter") => self.motionless_pattern(&v[1]) && v[2..].iter().all(|p| admits(p, pattern_kinds(&v[1]))),
            Some(h @ ("child" | "descendant" | "descendant-or-self" | "self" | "attribute" | "namespace")) => {
                let kinds = test_kinds(h, v.get(1));
                v.iter().skip(2).all(|p| admits(p, kinds))
            }
            _ => false,
        }
    }
}

/// The kinds of node a pattern can match (XSLT 3.0 §19.2: the context item
/// type of a template rule's body).
pub fn pattern_kinds(sx: &Sx) -> Kinds {
    let v = sx.items();
    if is_root(sx) {
        return DOCUMENT;
    }
    match sx.head() {
        Some("union") => pattern_kinds(&v[1]) | pattern_kinds(&v[2]),
        Some("intersect" | "except" | "filter") => pattern_kinds(&v[1]),
        Some("path") => v.last().map_or(NODES, pattern_kinds),
        Some(h) if AXES.contains(&h) => test_kinds(h, v.get(1)),
        _ => NODES,
    }
}

/// XSLT 3.0 §19.8.1's type-adjusted posture and sweep of a result: the
/// general rules over it as one operand, converting a node passing it on.
pub fn type_adjusted(v: Verdict, t: Option<&Ty>) -> Verdict {
    let usage = match type_usage(t) {
        Navigation => Transmission,
        u => u,
    };
    general_rules(&[operand(v, usage)], false)
}

fn join(a: Option<Class>, b: Option<Class>) -> Option<Class> {
    let (a, b) = (a?, b?);
    Some(match (a, b) {
        _ if a == b => a,
        (Class::Other, x) | (x, Class::Other) => x,
        (Class::Nodes(x), Class::Nodes(y)) => Class::Nodes(x | y),
        (Class::Atomic(_), Class::Atomic(_)) => Class::Atomic(Family::Either),
        _ => Class::Item,
    })
}

fn namespace_of(prefix: &str) -> &'static str {
    xquery_parser::write::IMPLICIT_NAMESPACES.iter().find(|(p, _)| *p == prefix).map_or("", |(_, u)| u)
}

/// Does the built-in read the context item when called at this arity?
fn focus_dependent(prefix: &str, local: &str, arity: usize) -> bool {
    arity == 0 && prefix == "fn" && matches!(local, "last" | "position") || STREAM_USAGES.iter().any(|(p, l, r)| *p == prefix && *l == local && matches!(r, Row::Equivalent(n, ts) if *n == arity && ts.iter().any(|t| matches!(*t, "." | "/"))))
}

/// Two paths of as many child steps (the last may be an attribute's), both
/// rooted or both not: the nodes they select are at one depth.
fn same_depth(l: &Sx, r: &Sx) -> bool {
    let steps = |p: &Sx| {
        if !p.is_form("path") || p.items().len() < 2 {
            return None;
        }
        let rooted = is_root(&p.items()[1]);
        let s = &p.items()[if rooted { 2 } else { 1 }..];
        let (last, first) = s.split_last()?;
        (first.iter().all(|x| x.is_form("child")) && matches!(last.head(), Some("child" | "attribute"))).then_some((rooted, s.len()))
    };
    matches!((steps(l), steps(r)), (Some(a), Some(b)) if a == b)
}

/// Does an expression call fn:current-group or fn:current-merge-group?
pub fn reads_group(sx: &Sx) -> bool {
    sx.is_form("call") && matches!(name_parts(&sx.items()[1]).1, "current-group" | "current-merge-group") || children(sx).into_iter().any(reads_group)
}
