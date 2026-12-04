//! XSLT 3.0's own functions in a stylesheet's XPath (§20-§21): compiled to
//! an [`Expr::Ext`] that reaches the XSLT [`super::State`] in the dynamic
//! context, which an XPath 3.1 static context does not have (the plan's
//! XSLT_ONLY list answers XPST0017 for them outside a stylesheet).

use crate::ctx::Cx;
use crate::ir::{IrNode};
use crate::plan::{CompileError, Compiler, Expr, Ext, FN_NS};
use std::sync::Arc;
use xdm::builder::Builder;
use xdm::rt::{self, Item, Seq};
use xdm::{AtomicValue, XdmError, XdmResult};

/// The XSL namespace's system properties and this processor's answers,
/// the engine's (src/fn/context.lisp +XSL-SYSTEM-PROPERTIES+), so a
/// stylesheet that prints one agrees with it — but for is-schema-aware,
/// which the engine is and this processor is not (cl plan-0715: until then
/// `yes' here too). XSLT 3.0 §20.4.4: `"no" in the case of a basic XSLT
/// processor'; what it refuses for that is compile.rs's XTSE1650 and
/// XTSE1660.
pub const SYSTEM_PROPERTIES: &[(&str, &str)] = &[
    ("version", "3.0"),
    ("vendor", "cl-xml-vocabularies"),
    ("vendor-url", "https://davidhart.id.au/"),
    ("product-name", "cl-xml-vocabularies"),
    ("product-version", "0.1.0"),
    ("is-schema-aware", "no"),
    ("supports-serialization", "yes"),
    ("supports-backwards-compatibility", "yes"),
    ("supports-namespace-axis", "yes"),
    ("supports-streaming", "no"),
    ("supports-dynamic-evaluation", "yes"),
    ("supports-higher-order-functions", "yes"),
    ("xpath-version", "3.1"),
    ("xsd-version", "1.1"),
];

/// The XSLT elements element-available answers true for: every one this
/// processor knows, declarations too — XSLT 3.0's change (J.1: `In XSLT
/// 3.0 the rules have been changed so that it returns true for the names
/// of such elements'), as the engine answers (*XSLT-ELEMENT-NAMES*).
pub const INSTRUCTIONS: &[&str] = &[
    "accept", "accumulator", "accumulator-rule", "attribute-set", "catch", "character-map", "context-item", "decimal-format", "expose", "function", "global-context-item",
    "import", "import-schema", "include", "key", "matching-substring", "merge-action", "merge-key", "merge-source", "mode", "namespace-alias", "non-matching-substring",
    "on-completion", "otherwise", "output", "output-character", "override", "package", "param", "preserve-space", "sort", "strip-space", "stylesheet", "template",
    "transform", "use-package", "when", "with-param",
    "analyze-string", "apply-imports", "apply-templates", "assert", "attribute", "break", "call-template", "choose", "comment", "copy", "copy-of",
    "document", "element", "evaluate", "fallback", "for-each", "for-each-group", "fork", "if", "iterate", "map", "map-entry", "merge", "message",
    "namespace", "next-iteration", "next-match", "number", "on-empty", "on-non-empty", "perform-sort", "processing-instruction", "result-document",
    "sequence", "source-document", "text", "try", "value-of", "variable", "where-populated",
];

/// EXSLT common's namespace: exsl:node-set is the one function of EXSLT
/// route A provides (cl plan-0628, decision 1064 — the one extension
/// Blink's and WebKit's libxslt seat registers; cl plan-0626 F4).
pub const EXSL_COMMON_NS: &str = "http://exslt.org/common";

/// XSLT 1.0's function library: XPath 1.0 §4's 27 core functions and the 9
/// XSLT 1.0 adds — what an XSLT 1.0 processor's function-available()
/// answers true for in the default function namespace (XSLT 1.0 §15: `The
/// function returns true if and only if the expanded-name is the name of a
/// function in the function library'), the engine's +XSLT10-FUNCTIONS+
/// (src/fn/context.lisp; cl plan-0692, decision 1193).
pub const XSLT10_FUNCTIONS: &[&str] = &[
    "last", "position", "count", "id", "local-name", "namespace-uri", "name", "string", "concat", "starts-with", "contains", "substring-before",
    "substring-after", "substring", "string-length", "normalize-space", "translate", "boolean", "not", "true", "false", "lang", "number", "sum",
    "floor", "ceiling", "round",
    "document", "key", "format-number", "current", "unparsed-entity-uri", "generate-id", "system-property", "element-available", "function-available",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum XslFn {
    Current,
    Key,
    Document,
    CurrentGroup,
    CurrentGroupingKey,
    RegexGroup,
    SystemProperty,
    FunctionAvailable,
    ElementAvailable,
    TypeAvailable,
    UnparsedEntityUri,
    UnparsedEntityPublicId,
    CopyOf,
    Snapshot,
    AvailableSystemProperties,
    CurrentOutputUri,
    CurrentMergeGroup,
    CurrentMergeKey,
    AccumulatorBefore,
    AccumulatorAfter,
    ExslNodeSet,
}

#[derive(Debug)]
pub struct XslCall {
    pub f: XslFn,
    pub args: Vec<Expr>,
    /// The expression's in-scope namespaces, for a lexical QName argument.
    pub ns: Vec<(String, String)>,
    /// The stylesheet's functions (function-available).
    pub functions: Vec<(String, String, usize)>,
    /// The call is in XPath 1.0 compatibility mode (its effective version
    /// below 2.0, XSLT 3.0 §3.9): under the browser profile
    /// function-available answers XSLT 1.0's library (cl plan-0692).
    pub xpath10: bool,
}

/// A call of one of XSLT's functions, compiled; None for any other.
pub(crate) fn call(c: &Compiler<'_>, n: &IrNode, prefix: &str, local: &str) -> Result<Option<Expr>, CompileError> {
    let uri = match n.resolved() {
        Some(Ok(u)) => u.to_string(),
        Some(Err(_)) => return Ok(None),
        None => match c.function_namespace(prefix) {
            Ok(u) => u,
            Err(_) => return Ok(None),
        },
    };
    let arity = n.args.len();
    if uri == EXSL_COMMON_NS && local == "node-set" && arity == 1 {
        let args = c.all(&n.args)?;
        return Ok(Some(Expr::Ext(Arc::new(XslCall { f: XslFn::ExslNodeSet, args, ns: Vec::new(), functions: Vec::new(), xpath10: false }))));
    }
    if uri != FN_NS {
        return Ok(None);
    }
    let f = match (local, arity) {
        ("current", 0) => XslFn::Current,
        ("key", 2 | 3) => XslFn::Key,
        ("document", 1 | 2) => XslFn::Document,
        ("current-group", 0) => XslFn::CurrentGroup,
        ("current-grouping-key", 0) => XslFn::CurrentGroupingKey,
        ("regex-group", 1) => XslFn::RegexGroup,
        ("system-property", 1) => XslFn::SystemProperty,
        ("function-available", 1 | 2) => XslFn::FunctionAvailable,
        ("element-available", 1) => XslFn::ElementAvailable,
        ("type-available", 1) => XslFn::TypeAvailable,
        ("unparsed-entity-uri", 1 | 2) => XslFn::UnparsedEntityUri,
        ("unparsed-entity-public-id", 1 | 2) => XslFn::UnparsedEntityPublicId,
        ("copy-of", 0 | 1) => XslFn::CopyOf,
        ("snapshot", 0 | 1) => XslFn::Snapshot,
        ("available-system-properties", 0) => XslFn::AvailableSystemProperties,
        ("current-output-uri", 0) => XslFn::CurrentOutputUri,
        ("current-merge-group", 0 | 1) => XslFn::CurrentMergeGroup,
        ("current-merge-key", 0) => XslFn::CurrentMergeKey,
        ("accumulator-before", 1) => XslFn::AccumulatorBefore,
        ("accumulator-after", 1) => XslFn::AccumulatorAfter,
        (l, _) if crate::plan::XSLT_ONLY.contains(&l) => {
            return Err(CompileError::Static(XdmError::new("XPST0017", format!("no function fn:{l}#{arity}"))));
        }
        _ => return Ok(None),
    };
    let args = c.all(&n.args)?;
    Ok(Some(Expr::Ext(Arc::new(XslCall { f, args, ns: c.sc.namespaces.clone(), functions: c.sc.functions.clone(), xpath10: c.sc.xpath10 }))))
}

fn string_of(v: Seq<'_>, what: &str) -> XdmResult<String> {
    let v = crate::funcs::atomize(v)?;
    match v.as_slice() {
        [Item::Atomic(a)] => Ok(a.string_value()),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: not one string"))),
    }
}

/// A lexical QName (or EQName) read in NS: (namespace URI, local); XTDE1390
/// (system-property), XTDE1400 (function-available) … by CODE.
fn qname(s: &str, ns: &[(String, String)], code: &str, default_ns: Option<&str>) -> XdmResult<(String, String)> {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix("Q{") {
        if let Some((u, l)) = rest.split_once('}') {
            return Ok((u.to_string(), l.to_string()));
        }
    }
    match s.split_once(':') {
        Some((p, l)) => {
            if !rt::is_ncname(p) || !rt::is_ncname(l) {
                return Err(XdmError::new(code, format!("{s} is not a lexical QName")));
            }
            let u = ns.iter().rev().find(|(q, _)| q == p).map(|(_, u)| u.clone()).ok_or_else(|| XdmError::new(code, format!("the prefix {p} is not bound")))?;
            Ok((u, l.to_string()))
        }
        None => {
            if !rt::is_ncname(s) {
                return Err(XdmError::new(code, format!("{s} is not a lexical QName")));
            }
            Ok((default_ns.unwrap_or("").to_string(), s.to_string()))
        }
    }
}

impl Ext for XslCall {
    /// XSLT's functions of the dynamic state (XSLT 3.0 §20.4.1's current(),
    /// the group, merge and regex groups, the output URI) and of the static
    /// context read no focus but their arguments'; key#2, the accumulators,
    /// copy-of#0, snapshot#0 and the unparsed-entity functions' one-argument
    /// forms read the context node, the others are left to read it (cl
    /// plan-0645).
    fn uses_focus(&self) -> bool {
        let own = !matches!(
            self.f,
            XslFn::Current
                | XslFn::CurrentGroup
                | XslFn::CurrentGroupingKey
                | XslFn::CurrentMergeGroup
                | XslFn::CurrentMergeKey
                | XslFn::RegexGroup
                | XslFn::SystemProperty
                | XslFn::AvailableSystemProperties
                | XslFn::FunctionAvailable
                | XslFn::ElementAvailable
                | XslFn::TypeAvailable
                | XslFn::CurrentOutputUri
                | XslFn::Document
                | XslFn::ExslNodeSet
        );
        own || self.args.iter().any(Expr::uses_focus)
    }

    /// None of XSLT's functions reads the context position or size (XSLT
    /// 3.0 §20, §18.2's accumulators the context node alone): only their
    /// arguments may (cl plan-0645).
    fn uses_position(&self) -> bool {
        self.args.iter().any(Expr::uses_position)
    }

    fn eval<'a, 'd>(&self, cx: &Cx<'a, 'd>) -> XdmResult<Seq<'d>> {
        let d = cx.dynx();
        let arg = |i: usize| -> XdmResult<Seq<'d>> { self.args[i].eval(cx) };
        match self.f {
            XslFn::Current => d.xsl.current.borrow().clone().map(|i| vec![i]).ok_or_else(|| XdmError::new("XTDE1360", "fn:current: the context item is absent")),
            XslFn::CurrentGroup => d.xsl.group.borrow().as_ref().map(|g| g.1.clone()).ok_or_else(|| XdmError::new("XTDE1061", "fn:current-group: the current group is absent")),
            XslFn::CurrentGroupingKey => d.xsl.group.borrow().as_ref().map(|g| g.0.clone()).ok_or_else(|| XdmError::new("XTDE1071", "fn:current-grouping-key: the current grouping key is absent")),
            XslFn::RegexGroup => xdm::regex::fn_regex_group(&arg(0)?),
            XslFn::SystemProperty => {
                let (u, l) = qname(&string_of(arg(0)?, "fn:system-property")?, &self.ns, "XTDE1390", None)?;
                let v = if u == super::XSL_NS { SYSTEM_PROPERTIES.iter().find(|(n, _)| *n == l).map(|(_, v)| *v).unwrap_or("") } else { "" };
                Ok(rt::string(v))
            }
            XslFn::AvailableSystemProperties => Ok(SYSTEM_PROPERTIES.iter().map(|(n, _)| Item::Atomic(AtomicValue::QName(xdm::QName::new(Some(super::XSL_NS), Some("xsl"), n)))).collect()),
            XslFn::FunctionAvailable => {
                let (u, l) = qname(&string_of(arg(0)?, "fn:function-available")?, &self.ns, "XTDE1400", Some(FN_NS))?;
                let arity = match self.args.get(1) {
                    Some(a) => Some(string_of(a.eval(cx)?, "fn:function-available")?.parse::<usize>().unwrap_or(usize::MAX)),
                    None => None,
                };
                // a 1.0 host's answer (XSLT 1.0 §15), the browser's: under
                // the profile, at an effective version below 2.0, a
                // default-namespace function outside XSLT 1.0's library is
                // unavailable — the engine's *FUNCTION-AVAILABLE-XSLT10-SET*;
                // elsewhere XSLT 3.0 §24.1.1's static context
                if self.xpath10 && d.xsl.browser_profile.get() && u == FN_NS && !XSLT10_FUNCTIONS.contains(&l.as_str()) {
                    return Ok(rt::boolean(false));
                }
                Ok(rt::boolean(function_available(&u, &l, arity, &self.functions)))
            }
            XslFn::ElementAvailable => {
                let (u, l) = qname(&string_of(arg(0)?, "fn:element-available")?, &self.ns, "XTDE1440", self.ns.iter().rev().find(|(p, _)| p.is_empty()).map(|(_, u)| u.as_str()))?;
                Ok(rt::boolean(u == super::XSL_NS && INSTRUCTIONS.contains(&l.as_str())))
            }
            XslFn::TypeAvailable => {
                let (u, l) = qname(&string_of(arg(0)?, "fn:type-available")?, &self.ns, "XTDE1428", None)?;
                Ok(rt::boolean(u == crate::types::XS_NS && (xdm_generated::atomic_types::atomic_type(&l).is_some() || matches!(l.as_str(), "anyType" | "anySimpleType" | "untyped" | "numeric" | "error"))))
            }
            XslFn::UnparsedEntityUri | XslFn::UnparsedEntityPublicId => {
                let uri = self.f == XslFn::UnparsedEntityUri;
                let (name, code) = if uri { ("fn:unparsed-entity-uri", "XTDE1370") } else { ("fn:unparsed-entity-public-id", "XTDE1380") };
                let entity = string_of(arg(0)?, name)?;
                let mut top = match self.args.get(1) {
                    Some(a) => match a.eval(cx)?.as_slice() {
                        [Item::Node(n)] => *n,
                        _ => return Err(XdmError::new("XPTY0004", format!("{name}: the second argument is not one node"))),
                    },
                    None => match &cx.focus.item {
                        Some(Item::Node(n)) => *n,
                        _ => return Err(XdmError::new(code, format!("{name}: there is no context node"))),
                    },
                };
                while let Some(p) = top.parent() {
                    top = p;
                }
                if top.kind() != xdm::NodeKind::Document {
                    return Err(XdmError::new(code, format!("{name}: the node is in no document")));
                }
                let found = top.document().unparsed.as_ref().and_then(|u| u.iter().find(|e| e.name == entity));
                Ok(match (uri, found) {
                    (true, e) => vec![Item::Atomic(AtomicValue::AnyUri(e.map_or("", |e| &e.uri).into()))],
                    (false, e) => rt::string(e.and_then(|e| e.public.as_deref()).unwrap_or("")),
                })
            }
            XslFn::CurrentOutputUri => Ok(Vec::new()),
            XslFn::AccumulatorBefore | XslFn::AccumulatorAfter => {
                let (u, l) = qname(&string_of(arg(0)?, "fn:accumulator-before")?, &self.ns, "XTDE3340", None)?;
                super::exec::accumulator(&super::compile::wire(&u, &l), self.f == XslFn::AccumulatorAfter, cx)
            }
            XslFn::CurrentMergeKey => d.xsl.merge.borrow().as_ref().map(|m| m.1.clone()).ok_or_else(|| XdmError::new("XTDE3510", "fn:current-merge-key: the current merge key is absent")),
            XslFn::CurrentMergeGroup => {
                let m = d.xsl.merge.borrow().clone().ok_or_else(|| XdmError::new("XTDE3480", "fn:current-merge-group: the current merge group is absent"))?;
                match self.args.first() {
                    None => Ok(m.0.iter().map(|(_, i)| i.clone()).collect()),
                    Some(a) => {
                        let name = string_of(a.eval(cx)?, "fn:current-merge-group")?;
                        if !m.2.iter().any(|n| n.as_deref() == Some(name.as_str())) {
                            return Err(XdmError::new("XTDE3490", format!("fn:current-merge-group: {name:?} is not the name of a merge source")));
                        }
                        Ok(m.0.iter().filter(|(n, _)| n.as_deref() == Some(name.as_str())).map(|(_, i)| i.clone()).collect())
                    }
                }
            }
            XslFn::CopyOf | XslFn::Snapshot => {
                let v = match self.args.first() {
                    Some(a) => a.eval(cx)?,
                    None => cx.focus.context_item().cloned().into_iter().collect(),
                };
                let arena = d.arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena"))?;
                let made = if self.f == XslFn::Snapshot {
                    let mut made = Vec::with_capacity(v.len());
                    for item in &v {
                        match item.as_node() {
                            Some(n) => made.push(Item::Node(super::exec::snapshot(n, arena)?)),
                            None => made.push(item.clone()),
                        }
                    }
                    made
                } else {
                    let mut b = Builder::new();
                    b.set_sequence_mode(true);
                    super::exec::copy_items(&mut b, &v, true);
                    b.finish_items(arena, None)?
                };
                // both copy the accumulators' values (XSLT 3.0 §18.4)
                if !super::exec::sheet(d)?.accumulators.is_empty() {
                    for (copy, original) in made.iter().zip(&v) {
                        if let (Some(c), Some(o)) = (copy.as_node(), original.as_node()) {
                            d.xsl.accumulators.copied(c, o);
                        }
                    }
                }
                Ok(made)
            }
            XslFn::Key => super::exec::key(&string_of(arg(0)?, "fn:key")?, &self.ns, arg(1)?, match self.args.get(2) {
                Some(t) => Some(t.eval(cx)?),
                None => None,
            }, cx),
            XslFn::Document => super::exec::document_fn(arg(0)?, match self.args.get(1) {
                Some(b) => Some(b.eval(cx)?),
                None => None,
            }, cx),
            XslFn::ExslNodeSet => exsl_node_set(arg(0)?, cx),
        }
    }

    fn part(&self) -> Option<crate::plan::Part<'_>> {
        let name = match self.f {
            XslFn::Current => "current",
            XslFn::Key => "key",
            XslFn::Document => "document",
            XslFn::CurrentGroup => "current-group",
            XslFn::CopyOf => "copy-of",
            XslFn::Snapshot => "snapshot",
            XslFn::AccumulatorBefore => "accumulator-before",
            XslFn::AccumulatorAfter => "accumulator-after",
            XslFn::UnparsedEntityUri | XslFn::UnparsedEntityPublicId => return None,
            _ => "an XSLT function",
        };
        Some(crate::plan::Part::Call(name, &self.args))
    }

    fn on_context(&self) -> Option<Expr> {
        Some(Expr::Ext(Arc::new(XslCall { f: self.f, args: vec![Expr::ContextItem], ns: self.ns.clone(), functions: self.functions.clone(), xpath10: self.xpath10 })))
    }

    fn kind(&self) -> &'static str {
        match self.f {
            XslFn::Key => "key",
            _ => "xsl-function",
        }
    }
}

/// exsl:node-set (EXSLT common), as libxslt's exsltNodeSetFunction answers
/// it: nodes as they are — a result tree fragment is a document node in
/// XSLT 3.0 already, so its children are reached as a node-set's — and a
/// value that is not a node by its string, a text node in a document of
/// its own (none for the empty string: a tree holds no empty text node).
fn exsl_node_set<'d>(v: Seq<'d>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    if v.iter().all(|i| matches!(i, Item::Node(_))) {
        return Ok(v);
    }
    let text = string_of(v, "exsl:node-set")?;
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.start_document();
    b.text(&text);
    b.end_document();
    let arena = cx.dynx().arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena"))?;
    Ok(match b.finish_items(arena, None)?.first() {
        Some(Item::Node(doc)) => doc.children().map(Item::Node).collect(),
        _ => Vec::new(),
    })
}

/// function-available (§20.2.1): a function in the static context — the
/// built-ins, XSLT's own, the stylesheet's — of that name (and arity).
pub fn function_available(uri: &str, local: &str, arity: Option<usize>, user: &[(String, String, usize)]) -> bool {
    if uri == EXSL_COMMON_NS {
        return local == "node-set" && arity.map_or(true, |n| n == 1);
    }
    if user.iter().any(|(u, l, a)| u == uri && l == local && arity.map_or(true, |n| n == *a)) {
        return true;
    }
    if uri == FN_NS && crate::plan::XSLT_ONLY.contains(&local) {
        return true;
    }
    if uri == crate::types::XS_NS {
        return arity.map_or(true, |n| n == 1) && (xdm_generated::atomic_types::atomic_type(local).is_some() || local == "numeric");
    }
    let arities: Vec<usize> = match arity {
        Some(n) => vec![n],
        None => (0..=20).collect(),
    };
    arities.into_iter().any(|n| {
        let id = crate::funcs::function_id_31(uri, local, n).or_else(|| crate::funcs::extra_id(uri, local, n));
        id.is_some_and(|id| crate::funcs::Builtin::resolve(uri, local, n, id).is_some())
    })
}
