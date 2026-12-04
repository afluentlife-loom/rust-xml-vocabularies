//! XQuery 3.1's expression forms in the plan (plan-0032): the FLWOR
//! expression with all its clauses, the direct and computed constructors,
//! typeswitch, switch, try/catch, the extension expression, and calls and
//! references to the module's declared functions. Compiled from the
//! reader's IR (plan-0030 F1: a form's keyword plist decoded by position)
//! into [`Xq`], one variant of [`Expr`], and evaluated here.
//!
//! VARIABLES are the plan's: a FLWOR clause's binding, a typeswitch case's,
//! a catch clause's `$err:*` are slots of the current body's frame, pushed
//! in the order they were compiled. A clause that needs the whole tuple
//! stream (order by, group by) is a BARRIER: the clauses before it run to
//! completion, each tuple's slots kept, and the ones after it run once per
//! tuple of its result, the slots restored.
//!
//! CONSTRUCTED NODES are built by the kernel's sequence-mode Builder into
//! a tree of the evaluation's arena: a constructed element, text, comment
//! or processing instruction is PARENTLESS (XQuery 3.1 §3.9), a node in
//! its content a copy. The construction helpers (a lexical name resolved,
//! a node copied into content with copy-namespaces, content added, the
//! reserved-name checks) are public since plan-0039 S2: XSLT's literal
//! result elements, xsl:element and xsl:copy follow the same rules.

use crate::ctx::{coerce, Closure, Cx, Frame};
use crate::funcs;
use crate::ir::{Atom, Ir, IrNode};
use crate::plan::{CompileError, Compiler, Expr, InlineFn, Over};
use crate::types::{self, SeqType};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use xdm::builder::Builder;
use xdm::rt::{self, Cmp, Focus, Item, Seq};
use xdm::tree::QName;
use xdm::{AtomicValue, NodeKind, NodeRef, XdmError, XdmResult};

pub const ERR_NS: &str = "http://www.w3.org/2005/xqt-errors";
pub const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";

/// A declared function of the module: its name and its compiled body (an
/// inline function with nothing captured, so its items are the plan's
/// closures).
#[derive(Debug)]
pub struct UserFn {
    pub uri: String,
    pub prefix: Option<String>,
    pub local: String,
    pub f: Arc<InlineFn>,
}

/// A constructor's name: known when compiled, or computed.
#[derive(Debug)]
pub enum CName {
    Static { uri: String, prefix: String, local: String },
    Dynamic(Expr),
}

#[derive(Debug)]
pub struct ElemC {
    pub name: CName,
    /// The direct constructor's namespace declarations.
    pub decls: Vec<(String, String)>,
    pub attrs: Vec<Expr>,
    pub content: Vec<Expr>,
    /// cl plan-0649: per content item, whether it is an element
    /// constructor that is the whole of an enclosed expression (or of a
    /// computed constructor's content) — the reader's mark, the engine's
    /// ENCLOSED-ELEMENT-FORM — whose element is COPIED under the
    /// copy-namespaces mode (XQuery 3.1 §3.9.1.3 Content, Step 1e), where an
    /// unmarked one, a nested direct constructor, is placed (Step 1d).
    pub copied: Vec<bool>,
    /// The in-scope namespaces a computed name is resolved in.
    pub scope: Arc<Vec<(String, String)>>,
    pub default_ns: String,
    pub copy_ns: (bool, bool),
    /// The enclosing direct constructors' namespace declarations it is
    /// given (XQuery 3.1 §3.9.4's third rule; the engine's
    /// CONSTRUCTOR-INHERITED-NAMESPACES): one per prefix, the innermost
    /// winning, an undeclaration removing the prefix, xml left out.
    pub inherited: Vec<(String, String)>,
    /// cl plan-0573: constructed under `construction preserve' (XQuery 3.1
    /// §3.9.1.1): the element annotated xs:anyType, a copy in its content
    /// keeping its annotation; under strip both xs:untyped.
    pub typed: bool,
}

#[derive(Debug)]
pub struct WCond {
    pub item: bool,
    pub at: bool,
    pub prev: bool,
    pub next: bool,
    pub when: Expr,
    pub only: bool,
}


#[derive(Debug)]
pub struct OrderSpec {
    pub key: Expr,
    pub desc: bool,
    pub empty_greatest: bool,
    pub collation: Option<String>,
}

#[derive(Debug)]
pub enum Clause {
    /// OVER: a for member / key / value clause (cl plan-0366) — what it is
    /// over, and its value variable's declared type when it has one.
    For { input: Expr, at: bool, ty: Option<SeqType>, allowing_empty: bool, over: Option<(Over, Option<Option<SeqType>>)> },
    Let { value: Expr, ty: Option<SeqType> },
    Where(Expr),
    Count,
    Window { sliding: bool, input: Expr, ty: Option<SeqType>, start: Option<WCond>, end: Option<WCond> },
    OrderBy(Vec<OrderSpec>),
    /// The grouping variables' slots (absolute), with their collations
    /// and declared types.
    GroupBy(Vec<(usize, Option<String>, Option<SeqType>)>),
}

impl Clause {
    fn barrier(&self) -> bool {
        matches!(self, Clause::OrderBy(_) | Clause::GroupBy(_))
    }
}

/// A catch clause's name test: (namespace URI or any, local or any).
#[derive(Debug)]
pub struct NamePat {
    pub uri: Option<String>,
    pub local: Option<String>,
}

#[derive(Debug)]
pub enum Xq {
    Flwor { clauses: Vec<Clause>, ret: Box<Expr> },
    Elem(Box<ElemC>),
    /// name, value, the in-scope namespaces a computed name is read in
    Attr(CName, Box<Expr>, Arc<Vec<(String, String)>>),
    Text(Box<Expr>),
    Comment(Box<Expr>),
    Pi(CName, Box<Expr>),
    /// the content; constructed under `construction preserve' (cl plan-0573)
    Doc(Vec<Expr>, bool),
    /// prefix, URI
    NsNode(Box<Expr>, Box<Expr>),
    /// operand; cases (types, binds a variable, body); default (binds, body)
    Typeswitch { operand: Box<Expr>, cases: Vec<(Vec<SeqType>, bool, Expr)>, default: (bool, Box<Expr>) },
    Switch { operand: Box<Expr>, cases: Vec<(Vec<Expr>, Expr)>, default: Box<Expr> },
    Try { body: Box<Expr>, catches: Vec<(Vec<NamePat>, Expr)> },
    UserCall(usize, Vec<Expr>),
    UserRef(usize, usize),
    /// cl plan-0517: replace value of node (XQUF 3.0 §5.3.2) — the target,
    /// and the new value as a text constructor over WITH ([`crate::update`]).
    ReplaceValue { target: Box<Expr>, text: Box<Expr> },
    /// cl plan-0534: a copy clause's source (XQUF 3.0 §5.6 Step 1) — a
    /// fresh parentless copy, its namespaces as copy-namespaces PRESERVE
    /// says ([`crate::update::copy`]).
    Copy { source: Box<Expr>, preserve: bool },
    /// cl plan-0534: a copy modify's modify and return clauses (XQUF 3.0 §5.6
    /// Steps 2 and 3) over the copy clause's variables, the frame's SLOTS;
    /// INHERIT the copy-namespaces mode's ([`crate::update::copy_modify`]).
    Modify { slots: Vec<usize>, modify: Box<Expr>, ret: Box<Expr>, inherit: bool },
    /// cl plan-0534: transform with's `$v!(U)' (XQUF 3.0 §5.7): U with the
    /// copy as its focus.
    Focus { copy: Box<Expr>, modify: Box<Expr> },
    /// cl plan-0573 (decision 959): insert (XQUF 3.0 §5.1) — the primitive
    /// its position adds, the source, the target, the copy-namespaces mode
    /// and the construction mode (typed: preserve) its content is built in
    /// ([`crate::update::insert`]).
    Insert { kind: crate::update::Kind, source: Box<Expr>, target: Box<Expr>, copy_ns: (bool, bool), typed: bool },
    /// cl plan-0573: delete (XQUF 3.0 §5.2).
    Delete(Box<Expr>),
    /// cl plan-0573: replace node (XQUF 3.0 §5.3.1).
    ReplaceNode { target: Box<Expr>, with: Box<Expr>, copy_ns: (bool, bool), typed: bool },
    /// cl plan-0573: rename (XQUF 3.0 §5.4) — the new name read in SCOPE,
    /// DEFAULT_NS an element's default namespace.
    Rename { target: Box<Expr>, name: Box<Expr>, scope: Arc<Vec<(String, String)>>, default_ns: String },
    /// cl plan-0573: invoke updating (XQUF 3.0 §5.5).
    Invoke { function: Box<Expr>, arguments: Vec<Expr> },
    /// cl plan-0573: fn:put#2 and #3 (XQUF 3.0 §6.1), a static call.
    Put { node: Box<Expr>, uri: Box<Expr>, params: Option<Box<Expr>> },
}

// ---------------------------------------------------------------------
// reading the plists

/// A bare keyword node `{"h":K,"a":[]}` (plan-0030 F1).
fn kw(ir: &Ir) -> Option<&'static str> {
    match ir {
        Ir::Node(n) if n.args.is_empty() && n.fields.is_empty() && n.call.is_none() => Some(n.name()),
        _ => None,
    }
}

fn missing(what: &str) -> CompileError {
    CompileError::not_yet("missing head", what.to_string())
}

fn static_error(code: &str, msg: impl Into<String>) -> CompileError {
    CompileError::Static(XdmError::new(code, msg))
}

/// A string written as itself or as `(:literal S)`.
fn text_of(ir: &Ir) -> Option<&str> {
    match ir {
        Ir::Atom(Atom::Str(s)) => Some(s),
        Ir::Node(n) if n.name() == "literal" => match n.args.first() {
            Some(Ir::Atom(Atom::Str(s))) => Some(s),
            _ => None,
        },
        _ => None,
    }
}

/// A plist from ARGS[at..]: (key, value) pairs.
fn plist(args: &[Ir]) -> Option<Vec<(&'static str, &Ir)>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let k = kw(&args[i])?;
        let v = args.get(i + 1)?;
        out.push((k, v));
        i += 2;
    }
    Some(out)
}

fn get<'a>(pl: &[(&'static str, &'a Ir)], key: &str) -> Option<&'a Ir> {
    pl.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// The element constructor a content item encloses when the reader marked
/// it as an enclosed expression's — the one-member `(:sequence (:element
/// …))' (cl plan-0649; the engine's ENCLOSED-ELEMENT-FORM, cl plan-0631) —
/// or None.
fn enclosed_element(ir: &Ir) -> Option<&Ir> {
    match ir {
        Ir::Node(n) if n.name() == "sequence" && n.args.len() == 1 && n.call.is_none() => match &n.args[0] {
            e @ Ir::Node(m) if m.name() == "element" && m.args.first().and_then(kw) == Some("name") => Some(e),
            _ => None,
        },
        _ => None,
    }
}

/// A list argument: an array, or `empty-sequence` for none.
fn items(ir: &Ir) -> &[Ir] {
    match ir {
        Ir::List(l) => l,
        _ => &[],
    }
}

fn is_true(ir: &Ir) -> bool {
    matches!(ir, Ir::Node(n) if n.name() == "literal" && matches!(n.args.first(), Some(Ir::Atom(Atom::Bool(true)))))
}

/// The XQuery predeclared prefixes beyond XPath's (XQuery 3.1 §2.1.1).
pub const XQUERY_PREDECLARED: &[(&str, &str)] = &[("local", "http://www.w3.org/2005/xquery-local-functions"), ("xsi", "http://www.w3.org/2001/XMLSchema-instance")];

impl Compiler<'_> {
    /// The namespace PREFIX is bound to where a constructor is compiled.
    fn ns_lookup(&self, prefix: &str) -> Option<String> {
        if prefix == "xml" {
            return Some(crate::plan::XML_NS.to_string());
        }
        if let Some((_, u)) = self.ns.borrow().iter().rev().find(|(p, _)| p == prefix) {
            // an undeclared prefix (xmlns:p="", XML 1.1) binds nothing
            return (prefix.is_empty() || !u.is_empty()).then(|| u.clone());
        }
        if prefix.is_empty() {
            return Some(self.sc.default_element.clone());
        }
        // a prefix the prolog bound to "" is undeclared (XQuery 3.1 §4.12)
        match self.sc.namespace(prefix) {
            Some("") => None,
            Some(u) => Some(u.to_string()),
            None => XQUERY_PREDECLARED.iter().find(|(p, _)| *p == prefix).map(|(_, u)| u.to_string()),
        }
    }

    /// The namespaces in scope here, innermost first, for a name computed
    /// at run time.
    fn scope_snapshot(&self) -> Arc<Vec<(String, String)>> {
        let mut v: Vec<(String, String)> = self.ns.borrow().iter().rev().cloned().collect();
        v.extend(self.sc.namespaces.iter().rev().cloned());
        v.extend(XQUERY_PREDECLARED.iter().map(|(p, u)| (p.to_string(), u.to_string())));
        Arc::new(v)
    }

    /// A constructor's name: a literal lexical QName resolved now (an
    /// unbound prefix is XPST0081), anything else computed.
    fn cname(&self, name: &Ir, ns: Option<&Ir>, element: bool, written: bool) -> Result<CName, CompileError> {
        // a literal that is no lexical QName (white space, `Q{…}`) was a
        // string a name expression computed: read at run time
        let lexical = |s: &str| match s.split_once(':') {
            Some((p, l)) => rt::is_ncname(p) && rt::is_ncname(l),
            None => rt::is_ncname(s),
        };
        // a name with its namespace beside it was an EQName (`Q{uri}x`),
        // written in the query whatever kind of constructor holds it
        if let Some(lex) = text_of(name).filter(|l| (written && lexical(l)) || ns.is_some()) {
            if let Some(uri) = ns.and_then(text_of) {
                let (prefix, local) = lex.split_once(':').unwrap_or(("", lex));
                return Ok(CName::Static { uri: uri.to_string(), prefix: prefix.to_string(), local: local.to_string() });
            }
            let (prefix, local) = match lex.split_once(':') {
                Some((p, l)) => (p, l),
                None => ("", lex),
            };
            let uri = if prefix.is_empty() && !element {
                String::new()
            } else {
                self.ns_lookup(prefix).ok_or_else(|| static_error("XPST0081", format!("the prefix {prefix} of {lex} is not bound")))?
            };
            return Ok(CName::Static { uri, prefix: prefix.to_string(), local: local.to_string() });
        }
        Ok(CName::Dynamic(self.expr(name)?))
    }

    /// N as an XQuery form, or None when it is an XPath one.
    pub(crate) fn xquery(&self, n: &IrNode) -> Result<Option<Expr>, CompileError> {
        let a = n.args.as_slice();
        let form = |x: Xq| Ok(Some(Expr::Xq(Arc::new(x))));
        match n.name() {
            "flwor" => self.flwor(a).map(Some),
            "element" if a.first().and_then(kw) == Some("name") => {
                let pl = plist(a).ok_or_else(|| missing("element plist"))?;
                let decls: Vec<(String, String)> = get(&pl, "namespaces")
                    .map(items)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|p| match p.node() {
                        Some(pn) if pn.name() == "pair" && pn.args.len() == 2 => Some((text_of(&pn.args[0])?.to_string(), text_of(&pn.args[1])?.to_string())),
                        _ => None,
                    })
                    .collect();
                for (i, (p, u)) in decls.iter().enumerate() {
                    if decls[..i].iter().any(|(q, _)| q == p) {
                        return Err(static_error("XQST0071", format!("the namespace declaration of {p:?} twice")));
                    }
                    let xml_ns = u == crate::plan::XML_NS;
                    if p == "xmlns" || u == XMLNS_NS || (p == "xml") != xml_ns {
                        return Err(static_error("XQST0070", format!("the namespace declaration {p:?} = {u:?} is reserved")));
                    }
                    // XQuery 3.1 §3.9.1.2: an undeclaration is XQST0085
                    // unless the processor supports XML Names 1.1 (the
                    // case's xml-version 1.1)
                    if !p.is_empty() && u.is_empty() && !self.sc.xml11 {
                        return Err(static_error("XQST0085", format!("the namespace declaration xmlns:{p}=\"\" undeclares a prefix")));
                    }
                }
                let depth = self.ns.borrow().len();
                // cl plan-0536 (decision 898): what the enclosing direct
                // constructors declared, before this one's own
                let mut inherited: Vec<(String, String)> = Vec::new();
                let mut seen: Vec<&str> = Vec::new();
                let enclosing = self.ns.borrow().clone();
                for (p, u) in enclosing.iter().rev() {
                    if seen.contains(&p.as_str()) {
                        continue;
                    }
                    seen.push(p);
                    if !u.is_empty() && p != "xml" {
                        inherited.push((p.clone(), u.clone()));
                    }
                }
                self.ns.borrow_mut().extend(decls.iter().cloned());
                let r = (|| {
                    let name = self.cname(get(&pl, "name").ok_or_else(|| missing("element name"))?, get(&pl, "namespace"), true, true)?;
                    let attrs = get(&pl, "attrs").map(items).unwrap_or(&[]).iter().map(|x| self.attribute(x, true)).collect::<Result<Vec<_>, _>>()?;
                    // cl plan-0649: an item the reader marked as an
                    // enclosed expression's element constructor (the
                    // one-member sequence) is compiled as the constructor,
                    // and COPIED (ElemC::copied)
                    let content_ir = get(&pl, "content").map(items).unwrap_or(&[]);
                    let copied: Vec<bool> = content_ir.iter().map(|x| enclosed_element(x).is_some()).collect();
                    let content = content_ir.iter().map(|x| self.expr(enclosed_element(x).unwrap_or(x))).collect::<Result<Vec<_>, _>>()?;
                    let default_ns = self.ns_lookup("").unwrap_or_default();
                    Ok(ElemC { name, decls: decls.clone(), attrs, content, copied, scope: self.scope_snapshot(), default_ns, copy_ns: self.sc.copy_namespaces, inherited: inherited.clone(), typed: !self.sc.construction_strip })
                })();
                self.ns.borrow_mut().truncate(depth);
                form(Xq::Elem(Box::new(r?)))
            }
            "attribute" if a.first().and_then(kw) == Some("name") => self.attribute_ctor(a, false).map(Some),
            "text" if a.len() == 1 => form(Xq::Text(self.bx(&a[0])?)),
            "comment" if a.len() == 1 => form(Xq::Comment(self.bx(&a[0])?)),
            "pi" => {
                let pl = plist(a).ok_or_else(|| missing("pi plist"))?;
                let target = match get(&pl, "target") {
                    Some(t) => match text_of(t) {
                        Some(s) => CName::Static { uri: String::new(), prefix: String::new(), local: s.to_string() },
                        None => CName::Dynamic(self.expr(t)?),
                    },
                    None => return Err(missing("pi target")),
                };
                let data = match get(&pl, "data") {
                    Some(d) => self.bx(d)?,
                    None => Box::new(Expr::Empty),
                };
                form(Xq::Pi(target, data))
            }
            "document" if a.first().and_then(kw) == Some("content") => {
                let content = a.get(1).map(items).unwrap_or(&[]).iter().map(|x| self.expr(x)).collect::<Result<Vec<_>, _>>()?;
                form(Xq::Doc(content, !self.sc.construction_strip))
            }
            "namespace" if matches!(a.first().and_then(kw), Some("prefix" | "prefix-expr")) => {
                let pl = plist(a).ok_or_else(|| missing("namespace plist"))?;
                let prefix = match (get(&pl, "prefix"), get(&pl, "prefix-expr")) {
                    (Some(p), _) => self.bx(p)?,
                    (None, Some(e)) => self.bx(e)?,
                    _ => Box::new(Expr::Empty),
                };
                let uri = match get(&pl, "uri") {
                    Some(u) => self.bx(u)?,
                    None => Box::new(Expr::Empty),
                };
                form(Xq::NsNode(prefix, uri))
            }
            "typeswitch" => self.typeswitch(a).map(Some),
            "switch" => {
                let (operand, rest) = a.split_first().ok_or_else(|| missing("switch shape"))?;
                let operand = self.bx(operand)?;
                let mut cases = Vec::new();
                let mut default = None;
                for c in rest {
                    let c = c.node().ok_or_else(|| missing("switch case"))?;
                    match (c.name(), c.args.as_slice()) {
                        ("case", [Ir::List(ops), body]) => cases.push((ops.iter().map(|o| self.expr(o)).collect::<Result<Vec<_>, _>>()?, self.expr(body)?)),
                        ("default", [body]) => default = Some(self.bx(body)?),
                        _ => return Err(missing("switch case shape")),
                    }
                }
                form(Xq::Switch { operand, cases, default: default.ok_or_else(|| missing("switch default"))? })
            }
            "try" => {
                let (body, rest) = a.split_first().ok_or_else(|| missing("try shape"))?;
                let body = self.bx(body)?;
                let mut catches = Vec::new();
                for c in rest {
                    let c = c.node().filter(|c| c.name() == "catch").ok_or_else(|| missing("catch shape"))?;
                    let [tests, handler] = c.args.as_slice() else { return Err(missing("catch shape")) };
                    let pats = match tests {
                        Ir::List(ts) => ts.iter().map(|t| self.name_pattern(t)).collect::<Result<Vec<_>, _>>()?,
                        _ => vec![NamePat { uri: None, local: None }],
                    };
                    let names = ["code", "description", "value", "module", "line-number", "column-number", "additional"];
                    let depth = self.scopes.borrow().last().expect("a scope").locals.len();
                    {
                        let mut s = self.scopes.borrow_mut();
                        let l = &mut s.last_mut().expect("a scope").locals;
                        l.extend(names.iter().map(|v| format!("Q{{{ERR_NS}}}{v}")));
                    }
                    let h = self.expr(handler);
                    self.scopes.borrow_mut().last_mut().expect("a scope").locals.truncate(depth);
                    catches.push((pats, h?));
                }
                form(Xq::Try { body, catches })
            }
            // a pragma this processor does not know: its expression
            // (XQuery 3.1 §3.20); none is XQST0079
            "extension" => match a.last() {
                Some(e) if a.len() >= 2 => {
                    for p in &a[..a.len() - 1] {
                        let name = p.node().and_then(|c| c.call.as_ref()).map(|c| c.local.clone()).or_else(|| text_of(p).map(str::to_string)).unwrap_or_default();
                        if let Some((prefix, _)) = name.split_once(':').filter(|_| !name.starts_with("Q{")) {
                            if self.ns_lookup(prefix).is_none_or(|u| u.is_empty()) {
                                return Err(static_error("XPST0081", format!("the prefix {prefix} of the pragma {name} is not bound")));
                            }
                        }
                    }
                    Ok(Some(self.expr(e)?))
                }
                _ => Err(static_error("XQST0079", "an extension expression without an expression")),
            },
            "ordered" | "unordered" => match a.first() {
                Some(e) => Ok(Some(self.expr(e)?)),
                None => Ok(Some(Expr::Empty)),
            },
            "validate" => Err(CompileError::not_yet("schema", "validate")),
            // cl plan-0517 (decision 849): `The expression following the
            // keyword with is evaluated as though it were the content
            // expression of a text node constructor' (XQUF 3.0 §5.3.2)
            "xquf-replace-value" if a.len() == 2 => form(Xq::ReplaceValue { target: self.bx(&a[0])?, text: Box::new(Expr::Xq(Arc::new(Xq::Text(self.bx(&a[1])?)))) }),
            // cl plan-0534 (decision 877): copy modify and transform with
            // (XQUF 3.0 §5.6, XQUF 3.0 §5.7) as the CL reader writes them —
            // (:flwor (:let V := (:xquf-copy S)) … (:return (:xquf-modify
            // ((:variable V) …) M R))), the copy clause's variables let slots
            "xquf-copy" if a.len() == 1 => form(Xq::Copy { source: self.bx(&a[0])?, preserve: self.sc.copy_namespaces.0 }),
            "xquf-modify" if a.len() == 3 => {
                let mut slots = Vec::new();
                for v in items(&a[0]) {
                    match self.expr(v)? {
                        Expr::Local(i) => slots.push(i),
                        _ => return Err(missing("a copy clause's variable that is no let slot")),
                    }
                }
                form(Xq::Modify { slots, modify: self.bx(&a[1])?, ret: self.bx(&a[2])?, inherit: self.sc.copy_namespaces.1 })
            }
            "xquf-focus" if a.len() == 2 => form(Xq::Focus { copy: self.bx(&a[0])?, modify: self.bx(&a[1])? }),
            // cl plan-0573 (decision 959): the remaining forms as the CL
            // reader writes them (src/xquery-update actions.lisp)
            "xquf-insert" if a.len() == 3 => {
                let kind = kw(&a[0]).and_then(crate::update::Kind::of_position).ok_or_else(|| missing("an insert's position"))?;
                form(Xq::Insert { kind, source: self.bx(&a[1])?, target: self.bx(&a[2])?, copy_ns: self.sc.copy_namespaces, typed: !self.sc.construction_strip })
            }
            "xquf-delete" if a.len() == 1 => form(Xq::Delete(self.bx(&a[0])?)),
            "xquf-replace-node" if a.len() == 2 => form(Xq::ReplaceNode { target: self.bx(&a[0])?, with: self.bx(&a[1])?, copy_ns: self.sc.copy_namespaces, typed: !self.sc.construction_strip }),
            "xquf-rename" if a.len() == 2 => form(Xq::Rename { target: self.bx(&a[0])?, name: self.bx(&a[1])?, scope: self.scope_snapshot(), default_ns: self.ns_lookup("").unwrap_or_default() }),
            "xquf-invoke-updating" if a.len() == 2 => {
                let arguments = items(&a[1]).iter().map(|x| self.expr(x)).collect::<Result<Vec<_>, _>>()?;
                form(Xq::Invoke { function: self.bx(&a[0])?, arguments })
            }
            _ => Ok(None),
        }
    }

    /// An element's attribute list member: a direct attribute's name is
    /// one the query wrote (XPST0081 when its prefix is unbound).
    fn attribute(&self, x: &Ir, written: bool) -> Result<Expr, CompileError> {
        match x.node() {
            Some(n) if n.name() == "attribute" && n.args.first().and_then(kw) == Some("name") => self.attribute_ctor(&n.args, written),
            _ => self.expr(x),
        }
    }

    /// A standalone attribute constructor is a computed one: a literal
    /// name in it is read at run time (XQDY0074 for an unbound prefix,
    /// §3.9.3.2) — the wire writes a written name and a computed string
    /// alike (plan-0032's question for the exporter).
    fn attribute_ctor(&self, a: &[Ir], written: bool) -> Result<Expr, CompileError> {
        let pl = plist(a).ok_or_else(|| missing("attribute plist"))?;
        let name = self.cname(get(&pl, "name").ok_or_else(|| missing("attribute name"))?, get(&pl, "namespace"), false, written)?;
        let value = match get(&pl, "value") {
            Some(v) => self.bx(v)?,
            None => Box::new(Expr::Empty),
        };
        Ok(Expr::Xq(Arc::new(Xq::Attr(name, value, self.scope_snapshot()))))
    }

    fn name_pattern(&self, t: &Ir) -> Result<NamePat, CompileError> {
        let q = t.node().filter(|q| q.name() == "qname-pattern" && q.args.len() == 2).ok_or_else(|| missing("qname-pattern shape"))?;
        let uri = match &q.args[0] {
            x if kw(x) == Some("any") => None,
            x if kw(x) == Some("empty-sequence") => Some(String::new()),
            Ir::Node(u) if u.name() == "uri" => Some(u.args.first().and_then(text_of).unwrap_or("").to_string()),
            x => {
                let p = text_of(x).ok_or_else(|| missing("qname-pattern prefix"))?;
                Some(self.ns_lookup(p).filter(|_| !p.is_empty()).ok_or_else(|| static_error("XPST0081", format!("the prefix {p} is not bound")))?)
            }
        };
        let local = match &q.args[1] {
            x if kw(x) == Some("any") => None,
            x => Some(text_of(x).ok_or_else(|| missing("qname-pattern local"))?.to_string()),
        };
        Ok(NamePat { uri, local })
    }

    fn push_local(&self, name: &str) {
        self.scopes.borrow_mut().last_mut().expect("a scope").locals.push(name.to_string());
    }

    fn locals_len(&self) -> usize {
        self.scopes.borrow().last().expect("a scope").locals.len()
    }

    fn truncate_locals(&self, n: usize) {
        self.scopes.borrow_mut().last_mut().expect("a scope").locals.truncate(n);
    }

    fn opt_type(&self, pl: &[(&'static str, &Ir)]) -> Result<Option<SeqType>, CompileError> {
        match get(pl, "type") {
            Some(t) => Ok(Some(types::seq_type(t, self.sc)?)),
            None => Ok(None),
        }
    }

    fn flwor(&self, clauses: &[Ir]) -> Result<Expr, CompileError> {
        let depth = self.locals_len();
        let r = self.flwor_in(clauses, depth);
        self.truncate_locals(depth);
        r
    }

    fn bind_name(&self, v: &Ir) -> Result<String, CompileError> {
        let name = text_of(v).ok_or_else(|| missing("a binding's name"))?;
        if !name.starts_with("Q{") {
            if let Some((p, _)) = name.split_once(':') {
                return Err(static_error("XPST0081", format!("the prefix {p} of ${name} is not bound")));
            }
        }
        Ok(name.to_string())
    }

    fn flwor_in(&self, clauses: &[Ir], base: usize) -> Result<Expr, CompileError> {
        let mut out = Vec::new();
        let mut ret = None;
        for c in clauses {
            let c = c.node().ok_or_else(|| missing("a FLWOR clause"))?;
            let a = c.args.as_slice();
            match c.name() {
                "for" => {
                    let name = self.bind_name(a.first().ok_or_else(|| missing("for shape"))?)?;
                    let pl = plist(&a[1..]).ok_or_else(|| missing("for plist"))?;
                    let input = self.expr(get(&pl, "in").ok_or_else(|| missing("for in"))?)?;
                    let ty = self.opt_type(&pl)?;
                    let at = match get(&pl, "at") {
                        Some(v) => Some(self.bind_name(v)?),
                        None => None,
                    };
                    let allowing_empty = get(&pl, "allowing-empty").is_some_and(is_true);
                    // (:for V :in E :over O [:value V2] [:value-type T2]):
                    // the variables bound in the order V, the positional
                    // variable, V2
                    let over = match get(&pl, "over") {
                        Some(o) => Some(kw(o).and_then(Over::of).ok_or_else(|| missing("for over"))?),
                        None => None,
                    };
                    let value = match get(&pl, "value").filter(|_| over.is_some()) {
                        Some(v) => Some(self.bind_name(v)?),
                        None => None,
                    };
                    let value_ty = match get(&pl, "value-type") {
                        Some(t) => Some(types::seq_type(t, self.sc)?),
                        None => None,
                    };
                    self.push_local(&name);
                    if let Some(p) = &at {
                        self.push_local(p);
                    }
                    if let Some(v) = &value {
                        self.push_local(v);
                    }
                    let over = over.map(|o| (o, value.map(|_| value_ty)));
                    out.push(Clause::For { input, at: at.is_some(), ty, allowing_empty, over });
                }
                "let" => {
                    let name = self.bind_name(a.first().ok_or_else(|| missing("let shape"))?)?;
                    let pl = plist(&a[1..]).ok_or_else(|| missing("let plist"))?;
                    let value = self.expr(get(&pl, "=").ok_or_else(|| missing("let value"))?)?;
                    let ty = self.opt_type(&pl)?;
                    self.push_local(&name);
                    out.push(Clause::Let { value, ty });
                }
                "where" => out.push(Clause::Where(self.expr(a.first().ok_or_else(|| missing("where shape"))?)?)),
                "count" => {
                    let name = self.bind_name(a.first().ok_or_else(|| missing("count shape"))?)?;
                    self.push_local(&name);
                    out.push(Clause::Count);
                }
                "order-by" => {
                    let mut specs = Vec::new();
                    for s in a {
                        let l = items(s);
                        let (e, rest) = l.split_first().ok_or_else(|| missing("order spec"))?;
                        let key = self.expr(e)?;
                        let desc = rest.first().and_then(kw) == Some("desc");
                        let pl = plist(rest.get(1..).unwrap_or(&[])).ok_or_else(|| missing("order spec plist"))?;
                        let empty_greatest = match get(&pl, "empty").and_then(kw) {
                            Some("greatest") => true,
                            Some("least") => false,
                            _ => self.sc.order_empty_greatest,
                        };
                        let collation = get(&pl, "collation").and_then(text_of).map(str::to_string);
                        if let Some(u) = &collation {
                            if !known_collation(u) {
                                return Err(static_error("XQST0076", format!("the collation {u} is not supported")));
                            }
                        }
                        specs.push(OrderSpec { key, desc, empty_greatest, collation });
                    }
                    out.push(Clause::OrderBy(specs));
                }
                "group-by" => {
                    let mut keys = Vec::new();
                    for k in a {
                        let (name, coll, ty) = match k {
                            Ir::List(l) => {
                                let name = self.bind_name(l.first().ok_or_else(|| missing("group key"))?)?;
                                let pl = plist(&l[1..]).ok_or_else(|| missing("group key plist"))?;
                                (name, get(&pl, "collation").and_then(text_of).map(str::to_string), self.opt_type(&pl)?)
                            }
                            other => (self.bind_name(other)?, None, None),
                        };
                        if let Some(u) = &coll {
                            if !known_collation(u) {
                                return Err(static_error("XQST0076", format!("the collation {u} is not supported")));
                            }
                        }
                        let slot = {
                            let s = self.scopes.borrow();
                            s.last().expect("a scope").locals.iter().rposition(|n| *n == name)
                        };
                        match slot {
                            Some(i) if i >= base => keys.push((i, coll, ty)),
                            _ => return Err(static_error("XQST0094", format!("the grouping variable ${name} is not bound by the FLWOR expression"))),
                        }
                    }
                    out.push(Clause::GroupBy(keys));
                }
                "tumbling-window" | "sliding-window" => {
                    let pl = plist(a).ok_or_else(|| missing("window plist"))?;
                    let var = self.bind_name(get(&pl, "var").ok_or_else(|| missing("window var"))?)?;
                    let input = self.expr(get(&pl, "in").ok_or_else(|| missing("window in"))?)?;
                    let ty = self.opt_type(&pl)?;
                    let start = match get(&pl, "start") {
                        Some(c) => Some(self.window_cond(c)?),
                        None => None,
                    };
                    let end = match get(&pl, "end") {
                        Some(c) => Some(self.window_cond(c)?),
                        None => None,
                    };
                    self.push_local(&var);
                    out.push(Clause::Window { sliding: c.name() == "sliding-window", input, ty, start, end });
                }
                "return" => {
                    ret = Some(Box::new(self.expr(a.first().ok_or_else(|| missing("return shape"))?)?));
                }
                other => return Err(missing(&format!("FLWOR clause {other}"))),
            }
        }
        let ret = ret.ok_or_else(|| missing("a FLWOR without return"))?;
        Ok(Expr::Xq(Arc::new(Xq::Flwor { clauses: out, ret })))
    }

    /// A window condition: a node headed by its first key, its "a" the
    /// rest of the plist. Its variables are pushed (and stay pushed: the
    /// window's slots are the start's, the end's, then the window's).
    fn window_cond(&self, c: &Ir) -> Result<WCond, CompileError> {
        let n = c.node().ok_or_else(|| missing("window condition"))?;
        let mut flat: Vec<Ir> = vec![Ir::Node(Box::new(IrNode { head: n.head, call: None, args: Vec::new(), fields: Vec::new(), layout: vec![crate::ir::Key::H, crate::ir::Key::A] }))];
        flat.extend(n.args.iter().cloned());
        let pl = plist(&flat).ok_or_else(|| missing("window condition plist"))?;
        let mut w = WCond { item: false, at: false, prev: false, next: false, when: Expr::Empty, only: false };
        for key in ["item", "at", "previous", "next"] {
            if let Some(v) = get(&pl, key) {
                let name = self.bind_name(v)?;
                self.push_local(&name);
                match key {
                    "item" => w.item = true,
                    "at" => w.at = true,
                    "previous" => w.prev = true,
                    _ => w.next = true,
                }
            }
        }
        w.when = self.expr(get(&pl, "when").ok_or_else(|| missing("window when"))?)?;
        w.only = get(&pl, "only").is_some_and(is_true);
        Ok(w)
    }

    fn typeswitch(&self, a: &[Ir]) -> Result<Expr, CompileError> {
        let (operand, rest) = a.split_first().ok_or_else(|| missing("typeswitch shape"))?;
        let operand = self.bx(operand)?;
        let mut cases = Vec::new();
        let mut default = None;
        for c in rest {
            let c = c.node().ok_or_else(|| missing("typeswitch case"))?;
            let (var, rest) = match c.args.as_slice() {
                [k, v, rest @ ..] if kw(k) == Some("as") => (Some(self.bind_name(v)?), rest),
                rest => (None, rest),
            };
            let depth = self.locals_len();
            if let Some(v) = &var {
                self.push_local(v);
            }
            let r = (|| match (c.name(), rest) {
                ("case", [t, body]) => {
                    let ts = match t.node() {
                        Some(u) if u.name() == "type-union" => u.args.iter().map(|x| types::seq_type(x, self.sc)).collect::<Result<Vec<_>, _>>()?,
                        _ => vec![types::seq_type(t, self.sc)?],
                    };
                    cases.push((ts, var.is_some(), self.expr(body)?));
                    Ok(())
                }
                ("default", [body]) => {
                    default = Some((var.is_some(), self.bx(body)?));
                    Ok(())
                }
                _ => Err(missing("typeswitch case shape")),
            })();
            self.truncate_locals(depth);
            r?;
        }
        Ok(Expr::Xq(Arc::new(Xq::Typeswitch { operand, cases, default: default.ok_or_else(|| missing("typeswitch default"))? })))
    }

    /// A call of a declared function, by its resolved namespace.
    pub(crate) fn user_call(&self, n: &IrNode, local: &str) -> Result<Option<Expr>, CompileError> {
        let Some(Ok(uri)) = n.resolved() else { return Ok(None) };
        let arity = n.args.len();
        let Some(i) = self.sc.functions.iter().position(|(u, l, k)| u == uri && l == local && *k == arity) else { return Ok(None) };
        if n.args.iter().any(|a| a.node().is_some_and(|x| x.name() == "placeholder")) {
            return Ok(Some(Expr::DynCall(Box::new(Expr::Xq(Arc::new(Xq::UserRef(i, arity)))), self.call_args(&n.args)?)));
        }
        let args = n.args.iter().map(|a| self.expr(a)).collect::<Result<Vec<_>, _>>()?;
        Ok(Some(Expr::Xq(Arc::new(Xq::UserCall(i, args)))))
    }

    pub(crate) fn user_ref(&self, n: &IrNode, local: &str, arity: usize) -> Option<Expr> {
        let Some(Ok(uri)) = n.resolved() else { return None };
        let i = self.sc.functions.iter().position(|(u, l, k)| u == uri && l == local && *k == arity)?;
        Some(Expr::Xq(Arc::new(Xq::UserRef(i, arity))))
    }
}

/// A declared function's body compiled: its parameters the first slots.
pub fn compile_function(sc: &crate::plan::StaticContext, params: &[(String, Option<SeqType>)], result: Option<SeqType>, body: &Ir) -> Result<InlineFn, CompileError> {
    let c = Compiler::new(sc);
    c.scopes.borrow_mut()[0].locals = params.iter().map(|(n, _)| n.clone()).collect();
    let body = crate::eval::fold_under(c.expr(body)?, sc.xp40, sc.default_collation.as_deref());
    Ok(InlineFn { params: params.to_vec(), result, body, captures: Vec::new(), updating: false })
}

/// An expression compiled at the top of a module (a variable's value, the
/// body).
pub fn compile_expr(sc: &crate::plan::StaticContext, ir: &Ir) -> Result<Expr, CompileError> {
    Ok(crate::eval::fold_under(Compiler::new(sc).expr(ir)?, sc.xp40, sc.default_collation.as_deref()))
}

/// A collation URI this kernel knows (an order by's or a group by's,
/// XQST0076 otherwise).
fn known_collation(u: &str) -> bool {
    u == crate::funcs::CODEPOINT || xdm::collation::parse_uri(u).is_ok()
}

// ---------------------------------------------------------------------
// evaluation

fn push<'d>(cx: &Cx<'_, 'd>, v: Seq<'d>) {
    cx.frame.locals.borrow_mut().push(v);
}

fn depth(cx: &Cx<'_, '_>) -> usize {
    cx.frame.locals.borrow().len()
}

fn truncate(cx: &Cx<'_, '_>, n: usize) {
    cx.frame.locals.borrow_mut().truncate(n);
}

fn integer<'d>(n: usize) -> Seq<'d> {
    rt::integer(n as i64)
}

fn type_check<'d>(v: Seq<'d>, t: &Option<SeqType>, cx: &Cx<'_, 'd>, what: &str) -> XdmResult<Seq<'d>> {
    match t {
        Some(t) if !t.matches_in(&v, Some(cx.dynx())) => Err(XdmError::new("XPTY0004", format!("{what} does not match its declared type"))),
        _ => Ok(v),
    }
}

/// An atomized value's single item as a key: (), one atomic (untypedAtomic
/// as a string), or XPTY0004.
fn single_atom<'d>(v: Seq<'d>, what: &str) -> XdmResult<Option<AtomicValue>> {
    let a = funcs::atomize(v)?;
    match a.as_slice() {
        [] => Ok(None),
        [Item::Atomic(AtomicValue::UntypedAtomic(s))] => Ok(Some(AtomicValue::string(s))),
        [Item::Atomic(x)] => Ok(Some(x.clone())),
        _ => Err(XdmError::new("XPTY0004", format!("{what} is more than one item"))),
    }
}

impl Xq {
    pub fn eval<'d>(&self, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
        // a constructor's build is asked for, and reads the deadline, in
        // its own name while a limit is held, not in the name of a builtin
        // whose callback it runs in; its refusal remembered, as a builtin's
        // is (cl plan-0469)
        if matches!(self, Xq::Elem(_) | Xq::Attr(..) | Xq::Text(_) | Xq::Comment(_) | Xq::Pi(..) | Xq::Doc(..)) && xdm::metered::limited() {
            let _constructing = xdm::metered::Running::enter("", xdm::builder::CONSTRUCT);
            return cx.dynx().meter.noted(self.eval_unnamed(cx));
        }
        self.eval_unnamed(cx)
    }

    fn eval_unnamed<'d>(&self, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
        match self {
            Xq::Flwor { clauses, ret } => flwor(clauses, ret, cx),
            Xq::Elem(e) => element(e, cx),
            Xq::Attr(name, value, scope) => {
                let q = attr_name(name, scope, cx)?;
                let v = attr_value(&q, joined_atoms(value.eval(cx)?)?);
                let mut b = Builder::new();
                b.set_sequence_mode(true);
                b.attribute(q, &v);
                finish(b, cx)
            }
            Xq::Text(e) => {
                let atoms = funcs::atomize(e.eval(cx)?)?;
                if atoms.is_empty() {
                    return Ok(Vec::new());
                }
                let s = join(&atoms);
                let mut b = Builder::new();
                b.set_sequence_mode(true);
                b.text(&s);
                finish(b, cx)
            }
            Xq::Comment(e) => {
                let s = join(&funcs::atomize(e.eval(cx)?)?);
                if s.contains("--") || s.ends_with('-') {
                    return Err(XdmError::new("XQDY0072", "a comment's content contains -- or ends with -"));
                }
                let mut b = Builder::new();
                b.set_sequence_mode(true);
                b.comment(&s);
                finish(b, cx)
            }
            Xq::Pi(target, data) => {
                let t = pi_target(target, cx)?;
                let mut s = join(&funcs::atomize(data.eval(cx)?)?);
                if s.contains("?>") {
                    return Err(XdmError::new("XQDY0026", "a processing instruction's content contains ?>"));
                }
                s = s.trim_start_matches([' ', '\t', '\n', '\r']).to_string();
                let mut b = Builder::new();
                b.set_sequence_mode(true);
                b.processing_instruction(&t, &s);
                finish(b, cx)
            }
            Xq::Doc(content, typed) => document(content, *typed, cx),
            Xq::ReplaceValue { target, text } => crate::update::replace_value(target, text, cx),
            Xq::Copy { source, preserve } => crate::update::copy(source, *preserve, cx),
            Xq::Modify { slots, modify, ret, inherit } => crate::update::copy_modify(slots, modify, ret, *inherit, cx),
            Xq::Focus { copy, modify } => {
                let item = copy.eval(cx)?.into_iter().next();
                modify.eval(&cx.with_focus(Focus { item, position: 1, size: 1 }))
            }
            Xq::Insert { kind, source, target, copy_ns, typed } => crate::update::insert(*kind, source, target, *copy_ns, *typed, cx),
            Xq::Delete(target) => crate::update::delete(target, cx),
            Xq::ReplaceNode { target, with, copy_ns, typed } => crate::update::replace_node(target, with, *copy_ns, *typed, cx),
            Xq::Rename { target, name, scope, default_ns } => crate::update::rename(target, name, scope, default_ns, cx),
            Xq::Invoke { function, arguments } => crate::update::invoke_updating(function, arguments, cx),
            Xq::Put { node, uri, params } => crate::update::put(node, uri, params.as_deref(), cx),
            Xq::NsNode(p, u) => {
                let prefix = joined_atoms(p.eval(cx)?)?;
                let uri = joined_atoms(u.eval(cx)?)?;
                ns_node_check(&prefix, &uri)?;
                namespace_node(&prefix, &uri, cx)
            }
            Xq::Typeswitch { operand, cases, default } => {
                let v = operand.eval(cx)?;
                for (ts, binds, body) in cases {
                    if ts.iter().any(|t| t.matches_in(&v, Some(cx.dynx()))) {
                        return if *binds { cx.bind(v, || body.eval(cx)) } else { body.eval(cx) };
                    }
                }
                if default.0 {
                    cx.bind(v, || default.1.eval(cx))
                } else {
                    default.1.eval(cx)
                }
            }
            Xq::Switch { operand, cases, default } => {
                let v = single_atom(operand.eval(cx)?, "a switch operand")?;
                let coll = funcs::resolve_collation(None, false, cx)?;
                for (ops, body) in cases {
                    for o in ops {
                        let w = single_atom(o.eval(cx)?, "a switch case operand")?;
                        let same = match (&v, &w) {
                            (None, None) => true,
                            (Some(x), Some(y)) => funcs::deep_equal_in(&[Item::Atomic(x.clone())], &[Item::Atomic(y.clone())], coll.as_ref())?,
                            _ => false,
                        };
                        if same {
                            return body.eval(cx);
                        }
                    }
                }
                default.eval(cx)
            }
            Xq::Try { body, catches } => {
                let d0 = depth(cx);
                // cl plan-0517: the try clause's pending updates are dropped
                // when a catch clause is taken (XQUF 3.0 §7.5)
                let built = cx.dynx().updates.borrow().as_ref().map(Vec::len);
                // cl plan-0534: `If a pending update list is returned, it is
                // checked for compatibility using upd:compatibilityCheck,
                // which may also raise an error' (XQUF 3.0 §7.5) — inside the
                // try, so a catch clause can take its XUDY0017
                let outcome = body.eval(cx).and_then(|v| match (built, cx.dynx().updates.borrow().as_ref()) {
                    (Some(n), Some(list)) => crate::update::compatibility_check(&list[n..]).map(|()| v),
                    _ => Ok(v),
                });
                match outcome {
                    Ok(v) => Ok(v),
                    Err(e) if e.code == crate::plan::NOT_YET => Err(e),
                    Err(e) => {
                        truncate(cx, d0);
                        let uri = e.namespace().to_string();
                        for (pats, handler) in catches {
                            let hit = pats.iter().any(|p| p.uri.as_ref().is_none_or(|u| *u == uri) && p.local.as_ref().is_none_or(|l| *l == e.code));
                            if hit {
                                if let (Some(n), Some(list)) = (built, cx.dynx().updates.borrow_mut().as_mut()) {
                                    list.truncate(n);
                                }
                                let code = match &e.name {
                                    Some(q) => (**q).clone(),
                                    None => QName::new(Some(ERR_NS), Some("err"), &e.code),
                                };
                                // the value fn:error raised this error with
                                let value = match cx.dynx().error_value.borrow_mut().take() {
                                    Some((c, m, v)) if c == e.code && m == e.message => v,
                                    _ => Vec::new(),
                                };
                                let vals: Vec<Seq<'d>> = vec![
                                    vec![Item::Atomic(AtomicValue::QName(code))],
                                    rt::string(&e.message),
                                    value,
                                    Vec::new(),
                                    Vec::new(),
                                    Vec::new(),
                                    Vec::new(),
                                ];
                                for v in vals {
                                    push(cx, v);
                                }
                                let r = handler.eval(cx);
                                truncate(cx, d0);
                                return r;
                            }
                        }
                        Err(e)
                    }
                }
            }
            Xq::UserCall(i, args) => {
                let f = {
                    let user = cx.dynx().user.borrow();
                    Arc::clone(&user.get(*i).ok_or_else(|| XdmError::new("XPST0017", "a declared function of another module"))?.f)
                };
                let mut vals = Vec::with_capacity(args.len());
                for (a, (_, t)) in args.iter().zip(&f.params) {
                    let v = a.eval(cx)?;
                    vals.push(match t {
                        Some(t) => coerce(v, t, "a declared function's argument", cx.dynx())?,
                        None => v,
                    });
                }
                call_body(&f, vals, cx)
            }
            Xq::UserRef(i, arity) => {
                let (f, name) = {
                    let user = cx.dynx().user.borrow();
                    let u = user.get(*i).ok_or_else(|| XdmError::new("XPST0017", "a declared function of another module"))?;
                    (Arc::clone(&u.f), QName::new(Some(&u.uri), u.prefix.as_deref(), &u.local))
                };
                let id = cx.dynx().register(Closure::Inline(f));
                Ok(rt::function_item(id, *arity, Some(name), Vec::new()))
            }
        }
    }
}

/// A declared function's body over VALS, in a frame of its own: an XQuery
/// declared function or an xsl:function, one level of the evaluation's
/// recursion (crate::ctx::Recursion; cl plan-0627). When the body ended in a
/// stylesheet function's call in tail position ([`TailCall`]), that call is
/// run in this one's place ([`tail_calls`]; cl plan-0729 H1).
pub fn call_body<'d>(f: &InlineFn, vals: Vec<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let out = body_once(f, vals, cx)?;
    let tail = cx.dynx().tail.borrow_mut().take();
    let out = match tail {
        Some((g, vals)) => tail_calls(g, vals, cx)?,
        None => out,
    };
    result(f, out, cx)
}

/// F's body over VALS, one level of the recursion, its result not yet
/// converted.
fn body_once<'d>(f: &InlineFn, vals: Vec<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let _level = cx.dynx().descend(|| format!("a declared function of arity {}", f.params.len()))?;
    let frame = Frame { locals: RefCell::new(vals), captured: &[], dynx: cx.dynx() };
    let inner = Cx::new(Focus::absent(), &frame);
    f.body.eval(&inner)
}

/// OUT converted to F's declared result type.
fn result<'d>(f: &InlineFn, out: Seq<'d>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    match &f.result {
        Some(t) => coerce(out, t, "a declared function's result", cx.dynx()).map_err(|e| xslt_result_code(e, cx)),
        None => Ok(out),
    }
}

/// The value of a chain of calls in tail position, the first G over VALS:
/// each callee run in its caller's place, one level of the recursion at a
/// time, until one gives a value; then each callee's declared result type
/// applied to it, the innermost first, as each would have applied it to its
/// own callee's value. A run of callees of one result type converts once (a
/// value converted to a type converts to it unchanged), so a million calls
/// between two functions of one type keep one. The caller that began the
/// chain applies its own type after (cl plan-0729 H1).
pub(crate) fn tail_calls<'d>(mut g: Arc<InlineFn>, mut vals: Vec<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let mut callers: Vec<Arc<InlineFn>> = Vec::new();
    loop {
        let out = body_once(&g, vals, cx)?;
        let next = cx.dynx().tail.borrow_mut().take();
        match next {
            Some((h, v)) => {
                if g.result.is_some() && callers.last().is_none_or(|c| c.result != g.result) {
                    callers.push(g);
                }
                g = h;
                vals = v;
            }
            None => {
                let mut out = result(&g, out, cx)?;
                let mut done = g.result.clone();
                for c in callers.iter().rev() {
                    if c.result != done {
                        out = result(c, out, cx)?;
                        done = c.result.clone();
                    }
                }
                return Ok(out);
            }
        }
    }
}

/// A stylesheet function's call in tail position of its caller's body — the
/// body's last instruction, through nothing but xsl:choose branches, xsl:if
/// bodies and local variables (cl plan-0729 H1; the compiler's
/// `tail_body'): its arguments evaluated and converted as [`Xq::UserCall`]'s,
/// then left in the evaluation's tail slot for the loop that ran the body
/// ([`call_body`]), the body's value empty meanwhile. XSLT 3.0 §4.7 leaves
/// the depth a recursion may reach to the implementation; a function that
/// recurses once an item, run so, takes one level of it.
#[derive(Debug)]
pub struct TailCall {
    pub i: usize,
    pub args: Vec<Expr>,
}

impl crate::plan::Ext for TailCall {
    fn eval<'a, 'd>(&self, cx: &Cx<'a, 'd>) -> XdmResult<Seq<'d>> {
        let f = {
            let user = cx.dynx().user.borrow();
            Arc::clone(&user.get(self.i).ok_or_else(|| XdmError::new("XPST0017", "a declared function of another module"))?.f)
        };
        let mut vals = Vec::with_capacity(self.args.len());
        for (a, (_, t)) in self.args.iter().zip(&f.params) {
            let v = a.eval(cx)?;
            vals.push(match t {
                Some(t) => coerce(v, t, "a declared function's argument", cx.dynx())?,
                None => v,
            });
        }
        *cx.dynx().tail.borrow_mut() = Some((f, vals));
        Ok(Vec::new())
    }
    fn kind(&self) -> &'static str {
        "tail-call"
    }
}

/// A declared function's result refused while a stylesheet runs: an
/// xsl:function's, whose conversion failing is XSLT 3.0's XTTE0780, not
/// XQuery's XPTY0004 (cl plan-0666).
#[cold]
#[inline(never)]
fn xslt_result_code(e: XdmError, cx: &Cx<'_, '_>) -> XdmError {
    #[cfg(feature = "xslt")]
    if cx.dynx().xsl.sheet.borrow().is_some() {
        return crate::xslt::exec::as_xslt::<()>(Err(e), "XTTE0780").expect_err("an error");
    }
    let _ = cx;
    e
}

// ---------------------------------------------------------------------
// FLWOR

type Tuple<'d> = Vec<Seq<'d>>;

fn restore<'d>(cx: &Cx<'_, 'd>, base: usize, t: &Tuple<'d>) {
    let mut l = cx.frame.locals.borrow_mut();
    l.truncate(base);
    l.extend(t.iter().cloned());
}

fn snapshot<'d>(cx: &Cx<'_, 'd>, base: usize) -> Tuple<'d> {
    cx.frame.locals.borrow()[base..].to_vec()
}

fn flwor<'d>(clauses: &[Clause], ret: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let base = depth(cx);
    let counters: Vec<Cell<usize>> = clauses.iter().map(|_| Cell::new(0)).collect();
    let r = (|| {
        let mut tuples: Vec<Tuple<'d>> = vec![Vec::new()];
        let mut start = 0;
        for (b, c) in clauses.iter().enumerate().filter(|(_, c)| c.barrier()) {
            let mut next = Vec::new();
            for t in &tuples {
                restore(cx, base, t);
                run(clauses, start, b, cx, &counters, &mut |cx| {
                    next.push(snapshot(cx, base));
                    Ok(())
                })?;
            }
            tuples = barrier(c, next, cx, base)?;
            start = b + 1;
        }
        let mut out = Vec::new();
        for t in &tuples {
            restore(cx, base, t);
            run(clauses, start, clauses.len(), cx, &counters, &mut |cx| {
                out.extend(ret.eval(cx)?);
                Ok(())
            })?;
        }
        Ok(out)
    })();
    truncate(cx, base);
    r
}

type Sink<'s, 'a, 'd> = &'s mut dyn FnMut(&Cx<'a, 'd>) -> XdmResult<()>;

fn run<'a, 'd>(clauses: &[Clause], i: usize, end: usize, cx: &Cx<'a, 'd>, counters: &[Cell<usize>], sink: Sink<'_, 'a, 'd>) -> XdmResult<()> {
    if i == end {
        return sink(cx);
    }
    let d0 = depth(cx);
    let r = match &clauses[i] {
        Clause::For { input, at, ty, over: Some((over, value)), .. } => {
            let mut r = Ok(());
            for (k, (first, second)) in crate::eval::for_components(*over, input.eval(cx)?)?.into_iter().enumerate() {
                truncate(cx, d0);
                push(cx, crate::eval::for_type(first, ty, cx)?);
                if *at {
                    push(cx, integer(k + 1));
                }
                if let Some(vt) = value {
                    push(cx, crate::eval::for_type(second, vt, cx)?);
                }
                r = run(clauses, i + 1, end, cx, counters, sink);
                if r.is_err() {
                    break;
                }
            }
            r
        }
        Clause::For { input, at, ty, allowing_empty, over: None } => {
            let v = input.eval(cx)?;
            if v.is_empty() && *allowing_empty {
                push(cx, type_check(Vec::new(), ty, cx, "a for variable")?);
                if *at {
                    push(cx, integer(0));
                }
                run(clauses, i + 1, end, cx, counters, sink)
            } else {
                let mut r = Ok(());
                for (k, item) in v.into_iter().enumerate() {
                    truncate(cx, d0);
                    push(cx, type_check(vec![item], ty, cx, "a for variable")?);
                    if *at {
                        push(cx, integer(k + 1));
                    }
                    r = run(clauses, i + 1, end, cx, counters, sink);
                    if r.is_err() {
                        break;
                    }
                }
                r
            }
        }
        Clause::Let { value, ty } => {
            let v = type_check(value.eval(cx)?, ty, cx, "a let variable")?;
            push(cx, v);
            run(clauses, i + 1, end, cx, counters, sink)
        }
        Clause::Where(e) => {
            if funcs::ebv(&e.eval(cx)?)? {
                run(clauses, i + 1, end, cx, counters, sink)
            } else {
                Ok(())
            }
        }
        Clause::Count => {
            let n = counters[i].get() + 1;
            counters[i].set(n);
            push(cx, integer(n));
            run(clauses, i + 1, end, cx, counters, sink)
        }
        Clause::Window { sliding, input, ty, start, end: wend } => {
            let items = input.eval(cx)?;
            window(*sliding, &items, ty, start.as_ref(), wend.as_ref(), cx, &mut |cx| run(clauses, i + 1, end, cx, counters, sink))
        }
        Clause::OrderBy(_) | Clause::GroupBy(_) => unreachable!("a barrier ends a segment"),
    };
    truncate(cx, d0);
    r
}

fn cond_values<'d>(c: &WCond, items: &[Item<'d>], at: usize) -> Vec<Seq<'d>> {
    let mut v = Vec::new();
    let one = |k: Option<usize>| -> Seq<'d> { k.and_then(|k| items.get(k)).cloned().into_iter().collect() };
    if c.item {
        v.push(one(Some(at)));
    }
    if c.at {
        v.push(integer(at + 1));
    }
    if c.prev {
        v.push(one(at.checked_sub(1)));
    }
    if c.next {
        v.push(one(Some(at + 1)));
    }
    v
}

fn holds<'d>(c: &WCond, pushed: Vec<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<bool> {
    let d0 = depth(cx);
    for v in pushed {
        push(cx, v);
    }
    let r = c.when.eval(cx).and_then(|v| funcs::ebv(&v));
    truncate(cx, d0);
    r
}

fn window<'a, 'd>(sliding: bool, items: &[Item<'d>], ty: &Option<SeqType>, start: Option<&WCond>, end: Option<&WCond>, cx: &Cx<'a, 'd>, body: Sink<'_, 'a, 'd>) -> XdmResult<()> {
    let n = items.len();
    let start = start.ok_or_else(|| crate::plan::not_yet_error("missing head", "a window without a start condition"))?;
    let starts = |s: usize, cx: &Cx<'a, 'd>| holds(start, cond_values(start, items, s), cx);
    let ends = |s: usize, e: usize, cx: &Cx<'a, 'd>| -> XdmResult<bool> {
        let c = end.expect("an end condition");
        let mut v = cond_values(start, items, s);
        v.extend(cond_values(c, items, e));
        holds(c, v, cx)
    };
    let emit = |s: usize, e: usize, cx: &Cx<'a, 'd>, body: Sink<'_, 'a, 'd>| -> XdmResult<()> {
        let d0 = depth(cx);
        for v in cond_values(start, items, s) {
            push(cx, v);
        }
        if let Some(c) = end {
            for v in cond_values(c, items, e) {
                push(cx, v);
            }
        }
        let w = type_check(items[s..=e].to_vec(), ty, cx, "a window variable")?;
        push(cx, w);
        let r = body(cx);
        truncate(cx, d0);
        r
    };
    // the end of a window that starts at S: Some(e), or None when the end
    // condition never holds and `only` asks for it
    let find_end = |s: usize, cx: &Cx<'a, 'd>| -> XdmResult<Option<usize>> {
        match end {
            Some(c) => {
                for e in s..n {
                    if ends(s, e, cx)? {
                        return Ok(Some(e));
                    }
                }
                Ok(if c.only { None } else { Some(n - 1) })
            }
            None => {
                // a tumbling window without an end: until the next start
                for e in s + 1..n {
                    if starts(e, cx)? {
                        return Ok(Some(e - 1));
                    }
                }
                Ok(Some(n - 1))
            }
        }
    };
    if sliding {
        for s in 0..n {
            if starts(s, cx)? {
                if let Some(e) = find_end(s, cx)? {
                    emit(s, e, cx, body)?;
                }
            }
        }
    } else {
        let mut s = 0;
        while s < n {
            if !starts(s, cx)? {
                s += 1;
                continue;
            }
            match find_end(s, cx)? {
                Some(e) => {
                    emit(s, e, cx, body)?;
                    s = e + 1;
                }
                None => break,
            }
        }
    }
    Ok(())
}

fn barrier<'d>(c: &Clause, tuples: Vec<Tuple<'d>>, cx: &Cx<'_, 'd>, base: usize) -> XdmResult<Vec<Tuple<'d>>> {
    match c {
        Clause::OrderBy(specs) => {
            let mut colls = Vec::new();
            for s in specs {
                colls.push(match &s.collation {
                    Some(u) => funcs::resolve_collation(Some(&rt::string(u)), false, cx)?,
                    None => funcs::resolve_collation(None, false, cx)?,
                });
            }
            let mut keyed = Vec::with_capacity(tuples.len());
            for t in tuples {
                restore(cx, base, &t);
                let mut ks = Vec::with_capacity(specs.len());
                for s in specs {
                    ks.push(single_atom(s.key.eval(cx)?, "an order by key")?);
                }
                keyed.push((ks, t));
            }
            let err: RefCell<Option<XdmError>> = RefCell::new(None);
            keyed.sort_by(|(a, _), (b, _)| {
                for (i, s) in specs.iter().enumerate() {
                    let o = match order_keys(&a[i], &b[i], s.empty_greatest, colls[i].as_ref()) {
                        Ok(o) => o,
                        Err(e) => {
                            err.borrow_mut().get_or_insert(e);
                            std::cmp::Ordering::Equal
                        }
                    };
                    let o = if s.desc { o.reverse() } else { o };
                    if o != std::cmp::Ordering::Equal {
                        return o;
                    }
                }
                std::cmp::Ordering::Equal
            });
            if let Some(e) = err.into_inner() {
                return Err(e);
            }
            Ok(keyed.into_iter().map(|(_, t)| t).collect())
        }
        Clause::GroupBy(keys) => {
            let mut colls = Vec::new();
            for (_, c, _) in keys {
                colls.push(match c {
                    Some(u) => funcs::resolve_collation(Some(&rt::string(u)), false, cx)?,
                    None => funcs::resolve_collation(None, false, cx)?,
                });
            }
            let mut groups: Vec<(Vec<Option<AtomicValue>>, Vec<Tuple<'d>>)> = Vec::new();
            for t in tuples {
                let mut ks = Vec::with_capacity(keys.len());
                for (slot, _, ty) in keys {
                    // the declared type is the atomized key's (XQuery 3.1
                    // §3.12.7: atomized, then matched)
                    let v = type_check(funcs::atomize(t[slot - base].clone())?, ty, cx, "a grouping key")?;
                    ks.push(single_atom(v, "a grouping key")?);
                }
                let mut found = None;
                for (gi, (gk, _)) in groups.iter().enumerate() {
                    let mut same = true;
                    for (i, (x, y)) in gk.iter().zip(&ks).enumerate() {
                        let eq = match (x, y) {
                            (None, None) => true,
                            (Some(x), Some(y)) => funcs::deep_equal_in(&[Item::Atomic(x.clone())], &[Item::Atomic(y.clone())], colls[i].as_ref())?,
                            _ => false,
                        };
                        if !eq {
                            same = false;
                            break;
                        }
                    }
                    if same {
                        found = Some(gi);
                        break;
                    }
                }
                match found {
                    Some(gi) => groups[gi].1.push(t),
                    None => groups.push((ks, vec![t])),
                }
            }
            let mut out = Vec::with_capacity(groups.len());
            for (gk, members) in groups {
                let width = members[0].len();
                let mut t: Tuple<'d> = vec![Vec::new(); width];
                for m in &members {
                    for (i, v) in m.iter().enumerate() {
                        t[i].extend(v.iter().cloned());
                    }
                }
                for ((slot, _, _), k) in keys.iter().zip(gk) {
                    t[slot - base] = k.map(|k| vec![Item::Atomic(k)]).unwrap_or_default();
                }
                out.push(t);
            }
            Ok(out)
        }
        _ => unreachable!("only order by and group by are barriers"),
    }
}

fn is_nan(a: &AtomicValue) -> bool {
    matches!(a, AtomicValue::Double(d) if d.is_nan()) || matches!(a, AtomicValue::Float(f) if f.is_nan())
}

/// Two order-by keys (XQuery 3.1 §3.12.8): the empty sequence least or
/// greatest, NaN beside it, strings by the collation, the rest by `lt`.
fn order_keys(a: &Option<AtomicValue>, b: &Option<AtomicValue>, empty_greatest: bool, c: Option<&xdm::collation::Collation>) -> XdmResult<std::cmp::Ordering> {
    use std::cmp::Ordering::*;
    // rank: empty and NaN placed by the empty order
    // empty least: () < NaN < the rest; empty greatest: the rest < NaN < ()
    let rank = |v: &Option<AtomicValue>| match v {
        None => {
            if empty_greatest {
                2
            } else {
                0
            }
        }
        Some(x) if is_nan(x) => 1,
        Some(_) => {
            if empty_greatest {
                0
            } else {
                2
            }
        }
    };
    let (ra, rb) = (rank(a), rank(b));
    if ra != rb || ra == 1 {
        return Ok(ra.cmp(&rb));
    }
    let (Some(x), Some(y)) = (a, b) else { return Ok(Equal) };
    let text = |v: &AtomicValue| matches!(v, AtomicValue::String(..) | AtomicValue::AnyUri(_) | AtomicValue::UntypedAtomic(_));
    if text(x) && text(y) {
        return Ok(funcs::collate(&x.string_value(), &y.string_value(), c));
    }
    let (p, q) = (vec![Item::Atomic(x.clone())], vec![Item::Atomic(y.clone())]);
    let lt = funcs::value_compare(&p, &q, Cmp::Lt)?;
    if matches!(lt.as_slice(), [Item::Atomic(AtomicValue::Boolean(true))]) {
        return Ok(Less);
    }
    let gt = funcs::value_compare(&p, &q, Cmp::Gt)?;
    Ok(if matches!(gt.as_slice(), [Item::Atomic(AtomicValue::Boolean(true))]) { Greater } else { Equal })
}

// ---------------------------------------------------------------------
// constructors

fn join(atoms: &[Item<'_>]) -> String {
    atoms
        .iter()
        .map(|a| match a {
            Item::Atomic(a) => a.string_value(),
            _ => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn joined_atoms(v: Seq<'_>) -> XdmResult<String> {
    Ok(join(&funcs::atomize(v)?))
}

/// An attribute's value as constructed: an xml:id's is whitespace-
/// normalized (xml:id 1.0 §4, XQuery 3.1 §3.9.1.3 / §3.9.3.2).
pub fn attr_value(q: &QName, v: String) -> String {
    if &*q.local == "id" && q.namespace.as_deref() == Some(crate::plan::XML_NS) {
        v.split([' ', '\t', '\n', '\r']).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
    } else {
        v
    }
}

/// The builder's items, in the arena. A parentless text, comment,
/// processing instruction or attribute has no base URI (XQuery 3.1
/// §3.9.3: only an element and a document node take the static base URI).
pub fn finish<'d>(b: Builder, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let arena = cx.dynx().arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena to construct a node in"))?;
    b.finish_items(arena, None)
}

pub(crate) fn finish_element<'d>(mut b: Builder, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    if let Some(base) = cx.dynx().base.borrow().as_deref() {
        b.set_base_uri(base);
    }
    finish(b, cx)
}

/// A lexical QName read in SCOPE (innermost first): XQDY0074 when it is
/// not one or its prefix is unbound.
pub fn resolve_lexical(lex: &str, scope: &[(String, String)], default_ns: &str) -> XdmResult<QName> {
    let lex = lex.trim();
    if let Some(rest) = lex.strip_prefix("Q{") {
        if let Some((uri, local)) = rest.split_once('}') {
            // XQuery 3.1 §A.2.1 BracedURILiteral: no `{' in the URI; its
            // whitespace normalized as xs:anyURI's (§3.1.1, `the
            // whitespace normalization rules for xs:anyURI')
            if rt::is_ncname(local) && !uri.contains('{') {
                let uri = uri.split_whitespace().collect::<Vec<_>>().join(" ");
                return Ok(QName::new(Some(uri.as_str()).filter(|u| !u.is_empty()), None, local));
            }
        }
        return Err(XdmError::new("XQDY0074", format!("{lex} is not a QName")));
    }
    let (prefix, local) = match lex.split_once(':') {
        Some((p, l)) => (p, l),
        None => ("", lex),
    };
    if !rt::is_ncname(local) || (!prefix.is_empty() && !rt::is_ncname(prefix)) {
        return Err(XdmError::new("XQDY0074", format!("{lex} is not a lexical QName")));
    }
    if prefix.is_empty() {
        return Ok(QName::new(Some(default_ns).filter(|u| !u.is_empty()), None, local));
    }
    if prefix == "xml" {
        return Ok(QName::new(Some(crate::plan::XML_NS), Some("xml"), local));
    }
    match scope.iter().find(|(p, _)| p == prefix) {
        Some((_, u)) if !u.is_empty() => Ok(QName::new(Some(u), Some(prefix), local)),
        _ => Err(XdmError::new("XQDY0074", format!("the prefix {prefix} of {lex} is not bound"))),
    }
}

fn computed_name<'d>(e: &Expr, scope: &[(String, String)], default_ns: &str, cx: &Cx<'_, 'd>) -> XdmResult<QName> {
    computed_name_of(e.eval(cx)?, scope, default_ns)
}

/// A computed name's VALUE as its QName (XQuery 3.1 §3.9.3.1, §3.9.3.2).
fn computed_name_of(v: Seq<'_>, scope: &[(String, String)], default_ns: &str) -> XdmResult<QName> {
    let v = funcs::atomize(v)?;
    match v.as_slice() {
        [Item::Atomic(AtomicValue::QName(q))] => Ok(q.clone()),
        [Item::Atomic(a @ (AtomicValue::String(..) | AtomicValue::UntypedAtomic(_)))] => resolve_lexical(&a.string_value(), scope, default_ns),
        [Item::Atomic(_)] => Err(XdmError::new("XPTY0004", "a computed name is not a QName, a string or untypedAtomic")),
        _ => Err(XdmError::new("XPTY0004", format!("a computed name of {} items", v.len()))),
    }
}

pub fn static_qname(uri: &str, prefix: &str, local: &str) -> QName {
    QName::new(Some(uri).filter(|u| !u.is_empty()), Some(prefix).filter(|p| !p.is_empty()), local)
}

fn elem_name<'d>(e: &ElemC, cx: &Cx<'_, 'd>) -> XdmResult<QName> {
    let q = match &e.name {
        CName::Static { uri, prefix, local } => static_qname(uri, prefix, local),
        CName::Dynamic(x) => computed_name(x, &e.scope, &e.default_ns, cx)?,
    };
    reserved_element_name(q)
}

/// cl plan-0573: a rename's new element name (XQUF 3.0 §5.4: `as though it
/// were the name expression of a computed element constructor'), its VALUE
/// read in SCOPE with DEFAULT_NS.
pub fn element_name_of(v: Seq<'_>, scope: &[(String, String)], default_ns: &str) -> XdmResult<QName> {
    reserved_element_name(computed_name_of(v, scope, default_ns)?)
}

/// cl plan-0573: a rename's new attribute name, as a computed attribute
/// constructor's.
pub fn attribute_name_of(v: Seq<'_>, scope: &[(String, String)]) -> XdmResult<QName> {
    reserved_attribute_name(computed_name_of(v, scope, "")?)
}

/// cl plan-0573: a rename's new processing instruction target, as a
/// computed processing instruction constructor's.
pub fn pi_target_of(v: Seq<'_>) -> XdmResult<String> {
    checked_pi_target(dynamic_pi_target(v)?)
}

/// XQDY0096 for an element name in a reserved namespace.
fn reserved_element_name(q: QName) -> XdmResult<QName> {
    let uri = q.namespace.as_deref().unwrap_or("");
    let prefix = q.prefix.as_deref().unwrap_or("");
    if uri == XMLNS_NS || prefix == "xmlns" || (prefix == "xml") != (uri == crate::plan::XML_NS) && (prefix == "xml" || !prefix.is_empty() && uri == crate::plan::XML_NS) {
        return Err(XdmError::new("XQDY0096", format!("the element name {} is in a reserved namespace", q.lexical())));
    }
    Ok(q)
}

pub fn attr_name<'d>(name: &CName, scope: &[(String, String)], cx: &Cx<'_, 'd>) -> XdmResult<QName> {
    let q = match name {
        CName::Static { uri, prefix, local } => static_qname(uri, prefix, local),
        CName::Dynamic(x) => computed_name(x, scope, "", cx)?,
    };
    reserved_attribute_name(q)
}

/// XQDY0044 for a reserved attribute name, and a prefix made for a
/// namespaced one that has none.
fn reserved_attribute_name(q: QName) -> XdmResult<QName> {
    // a name in the xml namespace with no prefix takes `xml' (XQuery 3.1
    // §3.9.3.2: the XML namespace is bound to xml, and only to it)
    let q = if q.prefix.is_none() && q.namespace.as_deref() == Some(crate::plan::XML_NS) { QName::new(Some(crate::plan::XML_NS), Some("xml"), &q.local) } else { q };
    let uri = q.namespace.as_deref().unwrap_or("");
    let prefix = q.prefix.as_deref().unwrap_or("");
    if uri == XMLNS_NS || prefix == "xmlns" || (prefix.is_empty() && uri.is_empty() && &*q.local == "xmlns") {
        return Err(XdmError::new("XQDY0044", format!("the attribute name {} is reserved", q.lexical())));
    }
    if (prefix == "xml") != (uri == crate::plan::XML_NS) && !(prefix.is_empty() && uri.is_empty()) {
        return Err(XdmError::new("XQDY0044", format!("the attribute name {} misuses the xml namespace", q.lexical())));
    }
    // a namespaced attribute needs a prefix
    if !uri.is_empty() && prefix.is_empty() {
        return Ok(QName::new(Some(uri), Some("ns0"), &q.local));
    }
    Ok(q)
}

pub fn pi_target<'d>(t: &CName, cx: &Cx<'_, 'd>) -> XdmResult<String> {
    let s = match t {
        CName::Static { local, .. } => {
            let s = local.trim().to_string();
            if !rt::is_ncname(&s) {
                return Err(XdmError::new("XQDY0041", format!("{s} is not an NCName")));
            }
            s
        }
        CName::Dynamic(e) => dynamic_pi_target(e.eval(cx)?)?,
    };
    checked_pi_target(s)
}

/// A computed processing instruction's target VALUE as an NCName
/// (XQDY0041, XPTY0004).
fn dynamic_pi_target(v: Seq<'_>) -> XdmResult<String> {
    let v = funcs::atomize(v)?;
    Ok(match v.as_slice() {
        [Item::Atomic(a @ (AtomicValue::String(..) | AtomicValue::UntypedAtomic(_)))] => {
            let s = a.string_value().trim().to_string();
            if !rt::is_ncname(&s) {
                return Err(XdmError::new("XQDY0041", format!("{s} is not an NCName")));
            }
            s
        }
        [Item::Atomic(a)] if matches!(a, AtomicValue::String(..)) => a.string_value(),
        [Item::Atomic(_)] => return Err(XdmError::new("XPTY0004", "a processing instruction's target is not a string")),
        _ => return Err(XdmError::new("XPTY0004", "a processing instruction's target is not one item")),
    })
}

/// XQDY0064 for a target `xml'.
fn checked_pi_target(s: String) -> XdmResult<String> {
    if s.eq_ignore_ascii_case("xml") {
        return Err(XdmError::new("XQDY0064", "a processing instruction's target is xml"));
    }
    Ok(s)
}

/// An element copied into content: its in-scope namespaces kept when
/// copy-namespaces preserves them. PARENT_DEFAULT is the default namespace
/// in scope where it lands: an element in no namespace undeclares it
/// (namespace fixup, XQuery 3.1 §3.9.3.1).
pub fn copy_into(b: &mut Builder, n: NodeRef<'_>, preserve: bool, parent_default: &str, block: &[String]) {
    copy_into_typed(b, n, preserve, parent_default, block, false)
}

/// [`copy_into`], TYPED the construction mode preserve (cl plan-0573):
/// each copied element keeps its xs:anyType annotation (XQuery 3.1
/// §3.9.1.3: under construction preserve `the type annotation of the copied
/// element … is retained'), under strip none does.
pub fn copy_into_typed(b: &mut Builder, n: NodeRef<'_>, preserve: bool, parent_default: &str, block: &[String], typed: bool) {
    match n.kind() {
        NodeKind::Element => {
            let name = n.name().expect("named").clone();
            let unprefixed = name.prefix.as_deref().unwrap_or("").is_empty();
            let uri = name.namespace.as_deref().unwrap_or("").to_string();
            let own_default = if unprefixed { uri.clone() } else { parent_default.to_string() };
            let name_prefix = name.prefix.as_ref().map(|p| p.to_string());
            b.start_element(name);
            if typed && n.is_any_type() {
                b.mark_any_type();
            }
            if unprefixed && uri.is_empty() && !parent_default.is_empty() {
                b.namespace("", "");
            }
            let own: Vec<(std::rc::Rc<str>, std::rc::Rc<str>)> = if preserve { n.in_scope_namespaces() } else { Vec::new() };
            for p in block {
                let named = name_prefix.as_deref() == Some(p.as_str());
                if !named && !own.iter().any(|(q, u)| **q == **p && !u.is_empty()) {
                    b.namespace(p, "");
                }
            }
            if preserve {
                for (p, u) in own {
                    if !u.is_empty() && &*p != "xml" && !(p.is_empty() && unprefixed) {
                        b.namespace(&p, &u);
                    }
                }
            } else if !uri.is_empty() && !unprefixed {
                // no-preserve: only the bindings its names use (fixup)
                b.namespace(name_prefix.as_deref().unwrap_or(""), &uri);
            }
            for a in n.attributes() {
                b.attribute(a.name().expect("named").clone(), a.value().unwrap_or(""));
            }
            for c in n.children() {
                copy_into_typed(b, c, preserve, &own_default, &[], typed);
            }
            b.end_element();
        }
        NodeKind::Document => {
            for c in n.children() {
                copy_into_typed(b, c, preserve, parent_default, block, typed);
            }
        }
        _ => rt::copy_node(b, n),
    }
}

/// An element copied under copy-namespaces no-preserve into the element a
/// constructor is building, its descendants with it (cl plan-0667): each
/// copied element's in-scope namespaces are BASE — the constructed node's
/// under inherit, none under no-inherit — overridden by the bindings its
/// own names use (XQuery 3.1 §3.9.1.3 Content: `For each node returned by
/// an enclosed expression, a new copy is made of the given node and all
/// nodes that have the given node as an ancestor, collectively referred to
/// as copied nodes' … `the new copy retains only those in-scope namespaces
/// of the original element that are used in the names of the element and
/// its attributes' … `the copied node inherits all the in-scope namespaces
/// of the constructed node, augmented and overridden by the in-scope
/// namespaces of the original element that were preserved'). The
/// constructed node is the same for a copied descendant as for the copied
/// node, so a descendant does not take its new parent's bindings: WALK
/// (what the kernel's in-scope walk gives it from its new parent) is
/// overridden by a declaration, or an undeclaration, wherever it differs.
fn copy_inheriting(b: &mut Builder, n: NodeRef<'_>, walk: &[(String, String)], base: &[(String, String)], typed: bool) {
    let bound = |scope: &[(String, String)], p: &str| scope.iter().find(|(q, _)| q == p).map(|(_, u)| u.clone()).filter(|u| !u.is_empty());
    let name = n.name().expect("named").clone();
    let mut used: Vec<(String, String)> = vec![(name.prefix.as_deref().unwrap_or("").to_string(), name.namespace.as_deref().unwrap_or("").to_string())];
    for a in n.attributes() {
        let q = a.name().expect("named");
        let p = q.prefix.as_deref().unwrap_or("");
        if !p.is_empty() && !used.iter().any(|(u, _)| u == p) {
            used.push((p.to_string(), q.namespace.as_deref().unwrap_or("").to_string()));
        }
    }
    let mut target: Vec<(String, String)> = base.iter().filter(|(p, u)| !u.is_empty() && !used.iter().any(|(q, _)| q == p)).cloned().collect();
    target.extend(used.into_iter().filter(|(_, u)| !u.is_empty()));
    b.start_element(name);
    if typed && n.is_any_type() {
        b.mark_any_type();
    }
    for (p, u) in &target {
        if p != "xml" && bound(walk, p).as_deref() != Some(u.as_str()) {
            b.namespace(p, u);
        }
    }
    for (p, _) in walk.iter().filter(|(p, u)| !u.is_empty() && p != "xml") {
        if bound(&target, p).is_none() {
            b.namespace(p, "");
        }
    }
    for a in n.attributes() {
        b.attribute(a.name().expect("named").clone(), a.value().unwrap_or(""));
    }
    for c in n.children() {
        if c.kind() == NodeKind::Element {
            copy_inheriting(b, c, &target, base, typed);
        } else {
            rt::copy_node(b, c);
        }
    }
    b.end_element();
}

/// Content items into the open element (or document): atomics joined by
/// spaces per enclosed expression, nodes copied. ELEMENT is false for a
/// document's content.
pub fn add_content<'d>(b: &mut Builder, items: Seq<'d>, element: bool, started: &mut bool, attrs: &mut Vec<(String, String)>, copy_ns: (bool, bool), default: &str) -> XdmResult<()> {
    add_content_typed(b, items, element, started, attrs, copy_ns, default, false)
}

/// [`add_content`], TYPED the construction mode preserve (cl plan-0573):
/// a copied element keeps its annotation ([`copy_into_typed`]).
#[allow(clippy::too_many_arguments)]
pub fn add_content_typed<'d>(b: &mut Builder, items: Seq<'d>, element: bool, started: &mut bool, attrs: &mut Vec<(String, String)>, copy_ns: (bool, bool), default: &str, typed: bool) -> XdmResult<()> {
    add_content_in(b, items, element, started, attrs, copy_ns, default, typed, false)
}

/// [`add_content_typed`], CONSTRUCTED when the open element is the one an
/// element constructor is building (its in-scope namespaces the bindings
/// declared on it): an element copied under no-preserve then has its
/// copied descendants inherit that constructed node's namespaces, not
/// their new parents' ([`copy_inheriting`], cl plan-0667).
#[allow(clippy::too_many_arguments)]
fn add_content_in<'d>(b: &mut Builder, items: Seq<'d>, element: bool, started: &mut bool, attrs: &mut Vec<(String, String)>, (preserve, inherit): (bool, bool), default: &str, typed: bool, constructed: bool) -> XdmResult<()> {
    let mut atoms: Vec<String> = Vec::new();
    fn flush(b: &mut Builder, atoms: &mut Vec<String>, started: &mut bool) {
        if !atoms.is_empty() {
            let s = atoms.join(" ");
            if !s.is_empty() {
                b.text(&s);
                *started = true;
            }
            atoms.clear();
        }
    }
    let mut flat = Vec::with_capacity(items.len());
    fn flatten<'d>(i: Item<'d>, out: &mut Vec<Item<'d>>) {
        match i {
            Item::Array(a) => {
                for m in a.iter() {
                    for x in m.iter() {
                        flatten(x.clone(), out);
                    }
                }
            }
            other => out.push(other),
        }
    }
    for i in items {
        flatten(i, &mut flat);
    }
    for i in flat {
        match i {
            Item::Atomic(a) => atoms.push(a.string_value()),
            Item::Function(_) | Item::Map(_) => return Err(XdmError::new("XQTY0105", "a function item in a constructor's content")),
            Item::Array(_) => unreachable!("flattened"),
            Item::Node(n) => {
                flush(b, &mut atoms, started);
                match n.kind() {
                    NodeKind::Attribute => {
                        if !element {
                            return Err(XdmError::new("XPTY0004", "an attribute node in a document node's content"));
                        }
                        if *started {
                            return Err(XdmError::new("XQTY0024", "an attribute node after the element's other content"));
                        }
                        let q = n.name().expect("named").clone();
                        let key = (q.namespace.as_deref().unwrap_or("").to_string(), q.local.to_string());
                        if attrs.contains(&key) {
                            return Err(XdmError::new("XQDY0025", format!("the attribute {} twice", q.lexical())));
                        }
                        attrs.push(key);
                        b.attribute(q, n.value().unwrap_or(""));
                    }
                    NodeKind::Namespace => {
                        if !element {
                            return Err(XdmError::new("XPTY0004", "a namespace node in a document node's content"));
                        }
                        if *started {
                            return Err(XdmError::new("XQTY0024", "a namespace node after the element's other content"));
                        }
                        let p = n.name().map(|q| q.local.to_string()).unwrap_or_default();
                        let u = n.value().unwrap_or("");
                        // a binding the element already holds otherwise
                        // (XQuery 3.1 §3.9.3.1, XQDY0102)
                        if let Some((name, decls)) = b.open_element() {
                            let own = name.prefix.as_deref().unwrap_or("") == p && name.namespace.as_deref().is_some_and(|x| !x.is_empty() && x != u);
                            if own || decls.iter().any(|(q, v)| **q == *p && &**v != u) {
                                return Err(XdmError::new("XQDY0102", format!("the namespace binding {p} = {u} conflicts")));
                            }
                        }
                        b.namespace(&p, u);
                    }
                    NodeKind::Text => {
                        if !n.value().unwrap_or("").is_empty() {
                            b.text(n.value().unwrap_or(""));
                            *started = true;
                        }
                    }
                    _ => {
                        let blocked: Vec<String> = if !inherit && n.kind() == NodeKind::Element {
                            b.open_element().map(|(_, d)| d.iter().filter(|(p, u)| !p.is_empty() && !u.is_empty()).map(|(p, _)| p.to_string()).collect()).unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        // copy-namespaces no-inherit (XQuery 3.1 §3.9.1.3):
                        // the copy does not inherit the new parent's bindings
                        // it does not itself hold — an undeclaration blocks
                        // each (the kernel's in-scope walk takes the nearest)
                        if constructed && !preserve && n.kind() == NodeKind::Element {
                            let walk: Vec<(String, String)> = b.open_element().map(|(_, d)| d.iter().map(|(p, u)| (p.to_string(), u.to_string())).collect()).unwrap_or_default();
                            let base = if inherit { walk.clone() } else { Vec::new() };
                            copy_inheriting(b, n, &walk, &base, typed);
                        } else {
                            copy_into_typed(b, n, preserve, default, &blocked, typed);
                        }
                        *started = true;
                    }
                }
            }
        }
    }
    flush(b, &mut atoms, started);
    Ok(())
}

fn element<'d>(e: &ElemC, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    // XQuery 3.1 §3.9.1.2: a direct constructor's namespace declaration
    // attributes are statically known namespaces in its attributes and
    // content, which a lexical QName read at run time sees (xs:QName("p:x"),
    // a decimal format's name); the dynamic context's list stands for them
    // (a default namespace declaration, `xmlns=""' too, is the default
    // element/type namespace there)
    let declared: Vec<(String, String)> = e.decls.iter().filter(|(p, u)| p.is_empty() || !u.is_empty()).cloned().collect();
    if declared.is_empty() {
        return element_in(e, cx);
    }
    let d = cx.dynx();
    d.namespaces.borrow_mut().splice(0..0, declared.iter().cloned());
    let r = element_in(e, cx);
    // the declarations went in front (a lookup takes the first)
    d.namespaces.borrow_mut().drain(0..declared.len());
    r
}

fn element_in<'d>(e: &ElemC, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let name = elem_name(e, cx)?;
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    // namespace fixup (XQuery 3.1 §3.9.3.1): the element's own name's
    // binding is in scope on it
    let own = (name.prefix.as_deref().unwrap_or("").to_string(), name.namespace.as_deref().unwrap_or("").to_string());
    b.start_element(name);
    // cl plan-0573: XQuery 3.1 §3.9.1.1, `If construction mode in the static
    // context is preserve, the type annotation of the newly constructed
    // element node is xs:anyType'
    if e.typed {
        b.mark_any_type();
    }
    for (p, u) in &e.decls {
        b.namespace(p, u);
    }
    if !own.1.is_empty() && own.0 != "xml" && !e.decls.iter().any(|(p, _)| *p == own.0) {
        b.namespace(&own.0, &own.1);
    }
    // XQuery 3.1 §3.9.4: a binding for each namespace an enclosing direct
    // constructor declares that this one does not decide itself — by its
    // name (an unprefixed name decides the default) or its own declarations
    // (cl plan-0536, decision 898; the engine's PE-INHERITED)
    for (p, u) in &e.inherited {
        if *p != own.0 && !e.decls.iter().any(|(q, _)| q == p) {
            b.namespace(p, u);
        }
    }
    let own_default = if own.0.is_empty() { own.1.clone() } else { e.decls.iter().find(|(p, _)| p.is_empty()).map(|(_, u)| u.clone()).unwrap_or_else(|| e.default_ns.clone()) };
    let mut started = false;
    let mut ns_nodes: Vec<(String, String)> = Vec::new();
    let mut attrs: Vec<(String, String)> = Vec::new();
    for a in &e.attrs {
        match a {
            Expr::Xq(x) if matches!(**x, Xq::Attr(..)) => {
                let Xq::Attr(name, value, scope) = &**x else { unreachable!() };
                let q = attr_name(name, scope, cx)?;
                let key = (q.namespace.as_deref().unwrap_or("").to_string(), q.local.to_string());
                if attrs.contains(&key) {
                    return Err(XdmError::new("XQST0040", format!("the attribute {} twice", q.lexical())));
                }
                let v = attr_value(&q, joined_atoms(value.eval(cx)?)?);
                attrs.push(key);
                b.attribute(q, &v);
            }
            other => {
                let v = other.eval(cx)?;
                add_content_in(&mut b, v, true, &mut started, &mut attrs, e.copy_ns, &own_default, e.typed, true)?;
            }
        }
    }
    for (c, copied) in e.content.iter().zip(&e.copied) {
        if let Expr::Xq(x) = c {
            if let Xq::NsNode(p, u) = &**x {
                let prefix = joined_atoms(p.eval(cx)?)?;
                let uri = joined_atoms(u.eval(cx)?)?;
                ns_node_check(&prefix, &uri)?;
                // a binding the element's own name or another namespace
                // node holds otherwise (XQuery 3.1 §3.9.3.7)
                if (prefix == own.0 && own.1 != uri) || ns_nodes.iter().any(|(p, u): &(String, String)| *p == prefix && *u != uri) || e.decls.iter().any(|(p, u)| *p == prefix && *u != uri) {
                    return Err(XdmError::new("XQDY0102", format!("the namespace binding {prefix} = {uri} conflicts")));
                }
                ns_nodes.push((prefix.clone(), uri.clone()));
                if started {
                    return Err(XdmError::new("XQTY0024", "a namespace node after the element's other content"));
                }
                b.namespace(&prefix, &uri);
                continue;
            }
        }
        let v = c.eval(cx)?;
        // a nested DIRECT constructor's element is PLACED, not copied under
        // the mode (XQuery 3.1 §3.9.1.3 Content, Step 1d: `The parent
        // property of the resulting node is then set to the newly
        // constructed element node'): its own in-scope namespaces kept
        // whole, none of this element's beyond them — the engine's scope
        // root (cl plan-0536, decision 898; PLACE-IN-CONSTRUCTOR-SCOPE). An
        // element an enclosed expression's constructor builds (the reader's
        // mark, COPIED) is copied under the mode as any node the enclosed
        // expression returns (Step 1e: `For each node returned by an
        // enclosed expression, a new copy is made'; cl plan-0649). No fast
        // path is needed: the placement is itself a copy of the element
        // built alone, so the copy under preserve, inherit is the same copy
        // with nothing blocked.
        let mode = match c {
            Expr::Xq(x) if !copied && matches!(**x, Xq::Elem(_)) => (true, false),
            _ => e.copy_ns,
        };
        add_content_in(&mut b, v, true, &mut started, &mut attrs, mode, &own_default, e.typed, true)?;
    }
    b.end_element();
    finish_element(b, cx)
}

/// A parentless namespace node binding PREFIX to URI: the kernel's
/// namespace nodes belong to an element, so the node is the one a carrier
/// element holds for the binding — for the default namespace a carrier
/// named in it, since an unprefixed name in no namespace binds no default
/// (cl plan-0603, XDM 3.1 §6.2).
pub fn namespace_node<'d>(prefix: &str, uri: &str, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.start_element(QName::new((prefix.is_empty() && !uri.is_empty()).then_some(uri), None, "namespace-node-carrier"));
    b.namespace(prefix, uri);
    b.end_element();
    let carrier = finish(b, cx)?;
    let Some(Item::Node(e)) = carrier.first() else { return Err(XdmError::new("XDMK0001", "a namespace node's carrier")) };
    let node = e.namespaces().into_iter().find(|n| n.name().map(|q| q.local.to_string()).unwrap_or_default() == prefix);
    match node {
        Some(n) => Ok(vec![Item::Node(n)]),
        None => Err(XdmError::new("XDMK0001", "a namespace node's carrier lost it")),
    }
}

pub fn ns_node_check(prefix: &str, uri: &str) -> XdmResult<()> {
    if !prefix.is_empty() && !rt::is_ncname(prefix) {
        return Err(XdmError::new("XQDY0074", format!("{prefix} is not an NCName")));
    }
    if prefix == "xmlns" || uri == XMLNS_NS || (prefix == "xml") != (uri == crate::plan::XML_NS) || (uri.is_empty()) {
        return Err(XdmError::new("XQDY0101", format!("a namespace node binding {prefix} to {uri}")));
    }
    Ok(())
}

fn document<'d>(content: &[Expr], typed: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let mut b = Builder::new();
    let mut started = false;
    let mut attrs = Vec::new();
    for c in content {
        let v = c.eval(cx)?;
        add_content_typed(&mut b, v, false, &mut started, &mut attrs, (true, true), "", typed)?;
    }
    if let Some(base) = cx.dynx().base.borrow().as_deref() {
        b.set_base_uri(base);
    }
    b.refusal()?;
    let arena = cx.dynx().arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena to construct a node in"))?;
    let doc = arena.alloc(b.finish());
    Ok(vec![Item::Node(doc.root_ref())])
}
