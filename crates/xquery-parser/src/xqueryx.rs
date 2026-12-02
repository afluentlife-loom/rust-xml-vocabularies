//! cl plan-0517 (decision 849): the reader's IR written as an XQueryX 3.1
//! document — Swift's XQueryXWriter (cl plan-0491) ported, itself the CL
//! engine's emitter (src/xquery/xqueryx-emit.lisp EMIT-XQUERYX) and XQUF 3.0
//! Appendix E.1's replace expression (src/xquery-update/xqueryx.lisp
//! EMIT-REPLACE), so this port's parse of a text can be held to the XQueryX
//! the CL engine exports for it (the update export's `xqueryx', cl
//! plan-0496) by canonical XML.
//!
//! One writer per IR head, as CL's DEFINE-XQX-EMIT; a head with no writer
//! is [`Unsupported`] naming it, never a guessed element. The text is CL's
//! to the byte where CL's is deterministic (element order, the one
//! xmlns:xqxuf on the outermost update element); a double's lexical form
//! follows SBCL's printer ([`crate::write::cl_double`]).

use crate::sx::Sx;
use crate::write::cl_double;
use std::collections::BTreeMap;
use std::fmt;

pub const NAMESPACE: &str = "http://www.w3.org/2005/XQueryX";
/// XQUF 3.0 Appendix E.1's target namespace, written with the prefix xqxuf.
pub const UPDATE_NAMESPACE: &str = "http://www.w3.org/2007/xquery-update-10";

/// A head (or a shape) the writer has no element for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub head: String,
    /// cl plan-0534: a form XQUF 3.0 Appendix E.1 gives no spelling, refused
    /// by name as CL's REFUSE-NO-STANDARD-SPELLING refuses it (cl
    /// plan-0501): what the schema holds where the form needs more.
    pub no_standard_spelling: Option<String>,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.no_standard_spelling {
            Some(reason) => write!(f, "no-standard-spelling: {reason}"),
            None => write!(f, "XQueryX emit: no emitter for the IR head {}", self.head),
        }
    }
}

impl std::error::Error for Unsupported {}

/// IR ([`crate::read`]'s first value) as an XQueryX document's text;
/// NAMESPACES its second value, the prolog's namespace declarations.
pub fn write(ir: &Sx, namespaces: &[(String, String)]) -> Result<String, Unsupported> {
    let mut w = Writer::default();
    w.out.push_str(&format!("<xqx:module xmlns:xqx=\"{NAMESPACE}\">"));
    let mut ir = ir;
    if ir.head() == Some("language-version") && ir.items().len() == 3 {
        w.element("versionDecl", &[], |w| w.text("version", "4.0", &[]));
        ir = &ir.items()[2];
    }
    if ir.head() == Some("module") {
        w.library_module(ir, namespaces)?;
    } else {
        w.main_module(ir, namespaces)?;
    }
    w.out.push_str("</xqx:module>");
    Ok(w.out)
}

type R = Result<(), Unsupported>;
type Settings = BTreeMap<&'static str, Sx>;

fn unsupported(what: impl Into<String>) -> Unsupported {
    Unsupported { head: what.into(), no_standard_spelling: None }
}

static NIL: Sx = Sx::Nil;

/// V's Ith item, NIL past its end.
fn nth(v: &[Sx], i: usize) -> &Sx {
    v.get(i).unwrap_or(&NIL)
}

/// V's items after the first N.
fn drop(v: &[Sx], n: usize) -> &[Sx] {
    v.get(n..).unwrap_or(&[])
}

fn string(x: &Sx) -> Option<&str> {
    match x {
        Sx::Str(s) => Some(s),
        _ => None,
    }
}

/// X and Y the same s-expression, NIL the empty list.
fn same(x: &Sx, y: &Sx) -> bool {
    if x.is_nil() || y.is_nil() {
        return x.is_nil() && y.is_nil();
    }
    match (x, y) {
        (Sx::List(a), Sx::List(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Sx::Pair(a1, b1), Sx::Pair(a2, b2)) => same(a1, a2) && same(b1, b2),
        (Sx::Dbl(a), Sx::Dbl(b)) => a == b || (a.is_nan() && b.is_nan()),
        _ => x == y,
    }
}

fn kw(x: Option<&Sx>) -> Option<&'static str> {
    match x {
        Some(Sx::Kw(k)) => Some(k),
        _ => None,
    }
}

/// GETF's value, unless NIL.
fn non_nil(x: Option<&Sx>) -> Option<&Sx> {
    x.filter(|x| !x.is_nil())
}

fn escape(s: &str, attribute: bool) -> String {
    let mut r = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => r.push_str("&amp;"),
            '<' => r.push_str("&lt;"),
            '>' => r.push_str("&gt;"),
            '"' if attribute => r.push_str("&quot;"),
            '\r' => r.push_str("&#xD;"),
            '\t' if attribute => r.push_str("&#x9;"),
            '\n' if attribute => r.push_str("&#xA;"),
            c => r.push(c),
        }
    }
    r
}

/// SBCL's printed double, its exponent marker `E' (EMIT-DOUBLE-LEXICAL):
/// always with an exponent.
fn double_lexical(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "INF".into() } else { "-INF".into() };
    }
    let text = cl_double(x);
    match text.split_once('e') {
        Some((m, e)) => format!("{m}E{e}"),
        None => text + "E0",
    }
}

fn binary_op(h: &str) -> Option<&'static str> {
    Some(match h {
        "eq" => "eqOp",
        "ne" => "neOp",
        "lt" => "ltOp",
        "le" => "leOp",
        "gt" => "gtOp",
        "ge" => "geOp",
        "=" => "equalOp",
        "/=" => "notEqualOp",
        "<" => "lessThanOp",
        "<=" => "lessThanOrEqualOp",
        ">" => "greaterThanOp",
        ">=" => "greaterThanOrEqualOp",
        "is" => "isOp",
        "precedes" => "nodeBeforeOp",
        "follows" => "nodeAfterOp",
        "+" => "addOp",
        "-" => "subtractOp",
        "*" => "multiplyOp",
        "div" => "divOp",
        "idiv" => "idivOp",
        "mod" => "modOp",
        "union" => "unionOp",
        "intersect" => "intersectOp",
        "except" => "exceptOp",
        "and" => "andOp",
        "or" => "orOp",
        "string-concat" => "stringConcatenateOp",
        "to" => "rangeSequenceExpr",
        "simple-map" => "simpleMapExpr",
        _ => return None,
    })
}

const AXES: [&str; 13] = [
    "child",
    "descendant",
    "attribute",
    "self",
    "descendant-or-self",
    "following-sibling",
    "following",
    "parent",
    "ancestor",
    "preceding-sibling",
    "preceding",
    "ancestor-or-self",
    "namespace",
];

fn is_axis(h: &str) -> bool {
    AXES.contains(&h)
}

fn kind_test_element(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "node" => "anyKindTest",
        "text" => "textTest",
        "comment" => "commentTest",
        "namespace-node" => "namespaceTest",
        "item" => "anyItemType",
        "empty-sequence" => "voidSequenceType",
        _ => return None,
    })
}

/// The computed attribute or namespace constructor's plist shape, not an
/// axis step (EVAL::AXIS-HEAD-CONSTRUCTOR-P).
/// COPY-MODIFY-PARTS (cl plan-0534): (BINDINGS, MODIFY, RETURN) when the
/// FLWOR whose clauses are CLAUSES is the reader's copy_modify_ir — let
/// clauses over (:xquf-copy S) returning (:xquf-modify VARS M R), VARS the
/// clauses' variables; None for any other FLWOR.
#[allow(clippy::type_complexity)]
fn copy_modify_parts(clauses: &[Sx]) -> Option<(Vec<(&Sx, &Sx)>, &Sx, &Sx)> {
    let (ret, lets) = clauses.split_last()?;
    if lets.is_empty() || ret.head() != Some("return") || ret.items().len() != 2 {
        return None;
    }
    let mut bindings = Vec::new();
    for l in lets {
        let i = l.items();
        if l.head() != Some("let") || i.len() != 4 || i[2] != Sx::Kw("=") || i[3].head() != Some("xquf-copy") || i[3].items().len() != 2 {
            return None;
        }
        bindings.push((&i[1], &i[3].items()[1]));
    }
    let m = &ret.items()[1];
    if m.head() != Some("xquf-modify") || m.items().len() != 4 {
        return None;
    }
    let refs: Vec<Sx> = bindings.iter().map(|(v, _)| Sx::form("variable", vec![(*v).clone()])).collect();
    if m.items()[1] != Sx::list(refs) {
        return None;
    }
    Some((bindings, &m.items()[2], &m.items()[3]))
}

/// XQXUF-EXPRESSION-P: is F written as an element of Appendix E.1's
/// xqxuf:expr substitution group, all a transformWithExpr may hold after
/// its pathExpr?
fn is_update_expression(f: &Sx) -> bool {
    matches!(f.head(), Some("xquf-insert" | "xquf-delete" | "xquf-replace-node" | "xquf-replace-value" | "xquf-rename" | "xquf-invoke-updating"))
        || (f.head() == Some("flwor") && copy_modify_parts(&f.items()[1..]).is_some())
}

fn is_constructor(f: &Sx) -> bool {
    matches!(f.head(), Some("attribute" | "namespace"))
        && f.items().len() > 1
        && matches!(f.items()[1], Sx::Kw("name" | "prefix" | "prefix-expr" | "namespace" | "uri" | "value"))
}

fn is_primary(f: &Sx) -> bool {
    let Some(h) = f.head() else { return false };
    matches!(
        h,
        "literal"
            | "number"
            | "variable"
            | "context-item"
            | "call"
            | "sequence"
            | "element"
            | "text"
            | "document"
            | "comment"
            | "pi"
            | "named-fn-ref"
            | "inline-fn"
            | "map-ctor"
            | "square-array"
            | "curly-array"
    ) || ((h == "attribute" || h == "namespace") && is_constructor(f))
        || (h == "filter" && f.items().last().and_then(Sx::head) == Some("dynamic-call"))
}

/// The parts an attribute value was built from (ATTRIBUTE-VALUE-PARTS):
/// strings, and enclosed expressions.
fn attribute_value_parts(v: &Sx) -> Result<Vec<Sx>, Unsupported> {
    match v.head() {
        Some("string-concat") => {
            let mut parts = attribute_value_parts(nth(v.items(), 1))?;
            parts.extend(attribute_value_parts(nth(v.items(), 2))?);
            Ok(parts)
        }
        Some("literal") => match v.items().get(1) {
            Some(Sx::Str(s)) => Ok(if s.is_empty() { vec![] } else { vec![Sx::Str(s.clone())] }),
            _ => Err(unsupported("attribute-value")),
        },
        Some("call") => {
            let q = v.items();
            let string_join = Sx::List(vec![
                Sx::Kw("qfunc"),
                Sx::List(vec![Sx::Kw("uri"), Sx::str("http://www.w3.org/2005/xpath-functions")]),
                Sx::str("string-join"),
            ]);
            let space = Sx::List(vec![Sx::Kw("literal"), Sx::str(" ")]);
            if q.len() == 4 && same(&q[1], &string_join) && same(&q[3], &space) {
                return Ok(vec![q[2].clone()]);
            }
            Err(unsupported("attribute-value call"))
        }
        h => Err(unsupported(format!("attribute-value {}", h.unwrap_or("?")))),
    }
}

const OUTER_STAMPS: [&str; 4] = ["prolog-namespaces", "serialization-parameters", "construction-mode", "import-schemas"];
/// EMIT-DECIMAL-LEXICAL: the decimal D (its value's digits) written with
/// SCALE digits after the point, as the engine's XPATH-DECIMAL keeps them
/// from the literal (cl plan-0573: `5.00' stays `5.00', `5.' stays `5.').
fn decimal_lexical(d: &str, scale: usize) -> String {
    let (negative, d) = match d.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, d),
    };
    let (int, frac) = d.split_once('.').unwrap_or((d, ""));
    let digits = scale.max(frac.len());
    let mut frac = frac.to_string();
    while frac.len() < digits {
        frac.push('0');
    }
    format!("{}{int}.{frac}", if negative { "-" } else { "" })
}

const INNER_STAMPS: [&str; 8] = [
    "static-base-uri",
    "default-collation",
    "default-order-empty",
    "element-namespace-fixed",
    "default-element-namespace",
    "decimal-formats",
    "copy-namespaces",
    // cl plan-0573: XQUF 3.0 §4.1's (the reader's setter since)
    "revalidation",
];

/// FORM without the stamps of HEADS around it, and each stamp's value.
fn peel<'a>(heads: &[&str], form: &'a Sx) -> (&'a Sx, Settings) {
    let mut form = form;
    let mut settings = Settings::new();
    while let Some(h) = form.head() {
        if !heads.contains(&h) || form.items().len() != 3 {
            break;
        }
        settings.entry(h).or_insert_with(|| form.items()[1].clone());
        form = &form.items()[2];
    }
    (form, settings)
}

/// A declaration's expression without the module's inner stamps, which
/// must be the body's (STRIP-INNER-STAMPS).
fn strip<'a>(form: &'a Sx, settings: &Settings) -> Result<&'a Sx, Unsupported> {
    let (core, own) = peel(&INNER_STAMPS, form);
    let equal = own.len() == settings.len() && own.iter().all(|(k, v)| settings.get(k).is_some_and(|s| same(v, s)));
    if !equal {
        return Err(unsupported("stamps declaration-differs"));
    }
    Ok(core)
}

const SERIALIZATION_NAMESPACE: &str = "http://www.w3.org/2010/xslt-xquery-serialization";

#[derive(Default)]
struct Writer {
    out: String,
    /// Inside an update element that declares xqxuf (CALL-WITH-XQXUF).
    update_declared: bool,
}

impl Writer {
    // Writing

    fn element<T>(&mut self, name: &str, attributes: &[(&str, Option<&str>)], body: impl FnOnce(&mut Self) -> T) -> T {
        self.out.push_str("<xqx:");
        self.out.push_str(name);
        for (local, value) in attributes {
            if let Some(value) = value {
                self.out.push_str(&format!(" xqx:{local}=\"{}\"", escape(value, true)));
            }
        }
        self.out.push('>');
        let r = body(self);
        self.out.push_str("</xqx:");
        self.out.push_str(name);
        self.out.push('>');
        r
    }

    /// An empty element.
    fn empty(&mut self, name: &str) {
        self.element(name, &[], |_| ());
    }

    fn text(&mut self, name: &str, text: &str, attributes: &[(&str, Option<&str>)]) {
        self.element(name, attributes, |w| w.out.push_str(&escape(text, false)));
    }

    fn update<T>(&mut self, name: &str, body: impl FnOnce(&mut Self) -> T) -> T {
        self.out.push_str("<xqxuf:");
        self.out.push_str(name);
        let declared = self.update_declared;
        if !declared {
            self.out.push_str(&format!(" xmlns:xqxuf=\"{UPDATE_NAMESPACE}\""));
        }
        self.out.push('>');
        self.update_declared = true;
        let r = body(self);
        self.update_declared = declared;
        self.out.push_str("</xqxuf:");
        self.out.push_str(name);
        self.out.push('>');
        r
    }

    fn wrapped(&mut self, name: &str, form: &Sx) -> R {
        self.element(name, &[], |w| w.expr(form))
    }

    fn update_wrapped(&mut self, name: &str, form: &Sx) -> R {
        self.update(name, |w| w.expr(form))
    }

    // Names

    /// A variable's name: its local name, its namespace as xqx:URI
    /// (EMIT-SYMBOL-NAME); a lexical string with its prefix.
    fn variable_name(&mut self, element: &str, name: &Sx) -> R {
        match name {
            Sx::Var(uri, local) => self.text(element, local, &[("URI", (!uri.is_empty()).then_some(uri.as_str()))]),
            Sx::Str(s) => match s.split_once(':') {
                Some((prefix, local)) if !s.starts_with("Q{") => self.text(element, local, &[("prefix", Some(prefix))]),
                _ => self.text(element, s, &[]),
            },
            _ => return Err(unsupported("variable name")),
        }
        Ok(())
    }

    /// A function name: a bare string, (:qfunc PREFIX LOCAL) or (:qfunc
    /// (:uri U) LOCAL).
    fn function_name(&mut self, element: &str, name: &Sx) -> R {
        if let Sx::Str(s) = name {
            self.text(element, s, &[]);
            return Ok(());
        }
        let q = name.items();
        let (Some("qfunc"), 3, Sx::Str(local)) = (name.head(), q.len(), nth(q, 2)) else {
            return Err(unsupported("function-name"));
        };
        match q[1].items().last().and_then(string) {
            Some(uri) if q[1].head() == Some("uri") => self.text(element, local, &[("URI", Some(uri))]),
            _ => self.text(element, local, &[("prefix", string(&q[1]))]),
        }
        Ok(())
    }

    /// A type name, (PREFIX LOCAL): PREFIX a string, (:uri U) or NIL.
    fn type_name(&mut self, element: &str, prefix: &Sx, local: &Sx) -> R {
        let Sx::Str(l) = local else { return Err(unsupported("type name")) };
        match prefix.items().last().and_then(string) {
            Some(uri) if prefix.head() == Some("uri") => self.text(element, l, &[("URI", Some(uri))]),
            _ => self.text(element, l, &[("prefix", string(prefix).filter(|p| !p.is_empty()))]),
        }
        Ok(())
    }

    // Expressions

    fn expr(&mut self, f: &Sx) -> R {
        let Some(h) = f.head() else {
            return Err(unsupported(if f.is_nil() { "nil".to_string() } else { format!("{f:?}") }));
        };
        let a = drop(f.items(), 1);
        if let Some(op) = binary_op(h).filter(|_| a.len() == 2) {
            return self.element(op, &[], |w| match op {
                "rangeSequenceExpr" => {
                    w.wrapped("startExpr", &a[0])?;
                    w.wrapped("endExpr", &a[1])
                }
                "simpleMapExpr" => {
                    w.as_path(&a[0])?;
                    w.as_path(&a[1])
                }
                _ => {
                    w.wrapped("firstOperand", &a[0])?;
                    w.wrapped("secondOperand", &a[1])
                }
            });
        }
        if is_axis(h) {
            if is_constructor(f) {
                return self.computed_constructor(h, f);
            }
            return self.element("pathExpr", &[], |w| w.step(f));
        }
        match h {
            "literal" => {
                let Some(Sx::Str(s)) = a.first() else { return Err(unsupported("literal")) };
                self.element("stringConstantExpr", &[], |w| w.text("value", s, &[]));
            }
            "number" => match a.first() {
                Some(Sx::Int(d)) => self.element("integerConstantExpr", &[], |w| w.text("value", d, &[])),
                Some(Sx::Dec(d, scale)) => self.element("decimalConstantExpr", &[], |w| w.text("value", &decimal_lexical(d, *scale), &[])),
                Some(Sx::Dbl(d)) => self.element("doubleConstantExpr", &[], |w| w.text("value", &double_lexical(*d), &[])),
                _ => return Err(unsupported("number")),
            },
            "variable" => self.element("varRef", &[], |w| w.variable_name("name", nth(a, 0)))?,
            "context-item" => self.empty("contextItemExpr"),
            "sequence" => self.element("sequenceExpr", &[], |w| {
                for m in a {
                    w.expr(m)?;
                }
                // ONE member: written beside an empty sequence (CL's reason:
                // SEQUENCEEXPR collapses a one-child sequenceExpr)
                if a.len() == 1 {
                    w.empty("sequenceExpr");
                }
                Ok(())
            })?,
            "placeholder" => self.empty("argumentPlaceholder"),
            "call" => self.element("functionCallExpr", &[], |w| {
                w.function_name("functionName", nth(a, 0))?;
                w.arguments(drop(a, 1))
            })?,
            // the validate expression (XQuery 3.1 §3.21), as CL writes it
            // (cl plan-0573: the update rows' texts hold it): its type name
            // or its mode, then the operand
            "validate" if !a.is_empty() => self.element("validateExpr", &[], |w| {
                match (f.getf(2, "type"), f.getf(2, "mode")) {
                    (Some(Sx::Str(t)), _) => w.text("typeName", t, &[]),
                    (Some(t), _) if t.head() == Some("qname") => match (nth(t.items(), 1), nth(t.items(), 2)) {
                        (Sx::Str(p), Sx::Str(l)) => w.text("typeName", l, &[("prefix", Some(p.as_str()))]),
                        _ => return Err(unsupported("validate type")),
                    },
                    (Some(_), _) => return Err(unsupported("validate type")),
                    (None, Some(Sx::Kw(m))) => w.text("validationMode", m, &[]),
                    (None, _) => {}
                }
                w.wrapped("argExpr", &a[0])
            })?,
            "named-fn-ref" => {
                let (2, Sx::Int(n)) = (a.len(), nth(a, 1)) else { return Err(unsupported("named-fn-ref")) };
                self.element("namedFunctionRef", &[], |w| {
                    w.function_name("functionName", &a[0])?;
                    w.element("integerConstantExpr", &[], |w| w.text("value", n, &[]));
                    Ok(())
                })?
            }
            "neg" => self.element("unaryMinusOp", &[], |w| w.wrapped("operand", nth(a, 0)))?,
            "pos" => self.element("unaryPlusOp", &[], |w| w.wrapped("operand", nth(a, 0)))?,
            "if" => {
                if a.len() != 3 {
                    return Err(unsupported("if"));
                }
                self.element("ifThenElseExpr", &[], |w| {
                    w.wrapped("ifClause", &a[0])?;
                    w.wrapped("thenClause", &a[1])?;
                    w.wrapped("elseClause", &a[2])
                })?
            }
            "filter" => self.filter_form(f)?,
            "path" => self.element("pathExpr", &[], |w| {
                let mut steps = a;
                if let Some(first) = steps.first() {
                    if first.head() == Some("root") && first.items().len() == 2 && first.items()[1] == Sx::Kw("node") {
                        w.empty("rootExpr");
                        steps = &steps[1..];
                    }
                }
                for s in steps {
                    w.step(s)?;
                }
                Ok(())
            })?,
            "map-ctor" => self.element("mapConstructor", &[], |w| {
                for e in a {
                    let Sx::Pair(k, v) = e else { return Err(unsupported("map-ctor")) };
                    w.element("mapConstructorEntry", &[], |w| {
                        w.wrapped("mapKeyExpr", k)?;
                        w.wrapped("mapValueExpr", v)
                    })?;
                }
                Ok(())
            })?,
            "square-array" => self.element("arrayConstructor", &[], |w| {
                w.element("squareArray", &[], |w| {
                    for m in a {
                        w.wrapped("arrayElem", m)?;
                    }
                    Ok(())
                })
            })?,
            "curly-array" => self.element("arrayConstructor", &[], |w| {
                w.element("curlyArray", &[], |w| match a.first() {
                    Some(m) if !m.is_nil() => w.wrapped("arrayElem", m),
                    _ => Ok(()),
                })
            })?,
            "some" | "every" => self.element("quantifiedExpr", &[], |w| {
                w.text("quantifier", h, &[]);
                for b in nth(a, 0).items() {
                    w.quantified_binding(b)?;
                }
                w.wrapped("predicateExpr", nth(a, 1))
            })?,
            "inline-fn" => self.inline_function(a)?,
            "instance-of" => self.element("instanceOfExpr", &[], |w| {
                w.wrapped("argExpr", nth(a, 0))?;
                w.sequence_type("sequenceType", nth(a, 1))
            })?,
            "treat" => self.element("treatExpr", &[], |w| {
                w.wrapped("argExpr", nth(a, 0))?;
                w.sequence_type("sequenceType", nth(a, 1))
            })?,
            "cast" => self.element("castExpr", &[], |w| {
                w.wrapped("argExpr", nth(a, 0))?;
                w.single_type(nth(a, 1))
            })?,
            "castable" => self.element("castableExpr", &[], |w| {
                w.wrapped("argExpr", nth(a, 0))?;
                w.single_type(nth(a, 1))
            })?,
            "element" => self.element_constructor(f)?,
            "text" => self.element("computedTextConstructor", &[], |w| w.wrapped("argExpr", nth(a, 0)))?,
            "comment" => self.element("computedCommentConstructor", &[], |w| w.wrapped("argExpr", nth(a, 0)))?,
            "document" => {
                let content = f.getf(1, "content").map(Sx::items).unwrap_or(&[]);
                if content.len() > 1 {
                    return Err(unsupported("document several"));
                }
                let empty = Sx::form("sequence", vec![]);
                self.element("computedDocumentConstructor", &[], |w| w.wrapped("argExpr", content.first().unwrap_or(&empty)))?
            }
            "pi" => {
                let target = f.getf(1, "target").unwrap_or(&NIL);
                self.element("computedPIConstructor", &[], |w| {
                    if let Sx::Str(t) = target {
                        w.text("piTarget", t, &[]);
                    } else {
                        w.wrapped("piTargetExpr", target)?;
                    }
                    w.wrapped("piValueExpr", f.getf(1, "data").unwrap_or(&NIL))
                })?
            }
            "typeswitch" => self.typeswitch(a)?,
            "switch" => self.element("switchExpr", &[], |w| {
                w.wrapped("argExpr", nth(a, 0))?;
                for c in drop(a, 1) {
                    let ca = drop(c.items(), 1);
                    match c.head() {
                        Some("case") => w.element("switchExprCaseClause", &[], |w| {
                            for v in nth(ca, 0).items() {
                                w.wrapped("switchCaseExpr", v)?;
                            }
                            w.wrapped("resultExpr", nth(ca, 1))
                        })?,
                        Some("default") => w.element("switchExprDefaultClause", &[], |w| w.wrapped("resultExpr", nth(ca, 0)))?,
                        _ => return Err(unsupported("switch clause")),
                    }
                }
                Ok(())
            })?,
            "try" => {
                if drop(a, 1).iter().any(|c| c.head() == Some("finally")) {
                    return Err(unsupported("finally"));
                }
                self.element("tryCatchExpr", &[], |w| {
                    w.wrapped("tryClause", nth(a, 0))?;
                    for c in drop(a, 1) {
                        let ca = drop(c.items(), 1);
                        w.element("catchClause", &[], |w| {
                            w.element("catchErrorList", &[], |w| {
                                for t in nth(ca, 0).items() {
                                    w.catch_name_test(t)?;
                                }
                                Ok(())
                            })?;
                            w.wrapped("catchExpr", nth(ca, 1))
                        })?;
                    }
                    Ok(())
                })?
            }
            "extension" => self.element("extensionExpr", &[], |w| {
                for name in nth(a, 0).items() {
                    w.element("pragma", &[], |w| {
                        let Sx::Str(n) = name else { return Err(unsupported("pragma-name")) };
                        match n.find('}') {
                            Some(close) if n.starts_with("Q{") => {
                                w.text("pragmaName", &n[close + 1..], &[("URI", Some(&n[2..close]))])
                            }
                            _ => w.qname_text("pragmaName", n),
                        }
                        w.empty("pragmaContents");
                        Ok(())
                    })?;
                }
                if a.len() > 1 && !a[1].is_nil() {
                    w.wrapped("argExpr", &a[1])?;
                }
                Ok(())
            })?,
            // copy modify and transform with are FLWORs in the IR (cl
            // plan-0534, the reader's copy_modify_ir): written as theirs
            "flwor" if copy_modify_parts(a).is_some() => self.copy_modify(a)?,
            "flwor" => self.element("flworExpr", &[], |w| {
                for c in a {
                    w.flwor_clause(c)?;
                }
                Ok(())
            })?,
            "for" | "let" => self.element("flworExpr", &[], |w| {
                w.element(if h == "for" { "forClause" } else { "letClause" }, &[], |w| {
                    for b in nth(a, 0).items() {
                        let bi = drop(b.items(), 1);
                        let ty = b.getf(3, "type");
                        if b.getf(3, "over").is_some() {
                            return Err(unsupported("for over"));
                        }
                        if h == "for" {
                            w.for_item(nth(bi, 0), nth(bi, 1), None, ty, false)?;
                        } else {
                            w.let_item(nth(bi, 0), nth(bi, 1), ty)?;
                        }
                    }
                    Ok(())
                })?;
                w.wrapped("returnClause", nth(a, 1))
            })?,
            "xquf-replace-value" | "xquf-replace-node" => {
                // XQUF 3.0 §5.3's replace expression as XQUF 3.0 Appendix
                // E.1's replaceExpr: the empty replaceValue for `replace
                // value of node'
                if a.len() != 2 {
                    return Err(unsupported(h));
                }
                self.update("replaceExpr", |w| {
                    if h == "xquf-replace-value" {
                        w.update("replaceValue", |_| ());
                    }
                    w.update_wrapped("targetExpr", &a[0])?;
                    w.update_wrapped("replacementExpr", &a[1])
                })?
            }
            // cl plan-0573 (decision 959): XQUF 3.0 Appendix E.1's
            // insertExpr, its position the choice element and the empty
            // element in it (CL's +XQXUF-INSERT-POSITIONS+)
            "xquf-insert" => {
                let (3, Sx::Kw(position)) = (a.len(), nth(a, 0)) else { return Err(unsupported(h)) };
                let (choice, inner) = match *position {
                    "into" => ("insertInto", None),
                    "as-first" => ("insertInto", Some("insertAsFirst")),
                    "as-last" => ("insertInto", Some("insertAsLast")),
                    "after" => ("insertAfter", None),
                    "before" => ("insertBefore", None),
                    other => return Err(unsupported(format!("xquf-insert {other}"))),
                };
                self.update("insertExpr", |w| {
                    w.update_wrapped("sourceExpr", &a[1])?;
                    w.update(choice, |w| {
                        if let Some(inner) = inner {
                            w.update(inner, |_| ());
                        }
                    });
                    w.update_wrapped("targetExpr", &a[2])
                })?
            }
            "xquf-delete" if a.len() == 1 => self.update("deleteExpr", |w| w.update_wrapped("targetExpr", &a[0]))?,
            "xquf-rename" if a.len() == 2 => self.update("renameExpr", |w| {
                w.update_wrapped("targetExpr", &a[0])?;
                w.update_wrapped("newNameExpr", &a[1])
            })?,
            // XQUF 3.0 §5.5: Appendix E.1's updatingFunctionCall is an
            // xqx:functionCallExpr — a function NAME and its arguments — so
            // only a primary that is a named function reference of the
            // call's arity has a spelling; any other is refused by name
            "xquf-invoke-updating" if a.len() == 2 => {
                let function = &a[0];
                let arguments = a[1].items();
                if function.head() != Some("named-fn-ref") {
                    let kind = function.head().unwrap_or("variable");
                    return Err(Unsupported {
                        head: format!("xquf-invoke-updating {kind}"),
                        no_standard_spelling: Some(format!("invoke updating over :{kind}, no named function reference: XQUF 3.0 Appendix E.1's updatingFunctionCall is an xqx:functionCallExpr, a function name and its arguments")),
                    });
                }
                let fi = function.items();
                if !matches!(nth(fi, 2), Sx::Int(n) if *n == arguments.len().to_string()) {
                    return Err(Unsupported {
                        head: "xquf-invoke-updating arity".into(),
                        no_standard_spelling: Some("invoke updating over a named function reference whose arity is not the call's: XQUF 3.0 Appendix E.1's updatingFunctionCall is an xqx:functionCallExpr, a function name and its arguments, which carries no arity of its own".into()),
                    });
                }
                self.update("updatingFunctionCall", |w| {
                    w.function_name("functionName", nth(fi, 1))?;
                    w.arguments(arguments)
                })?
            }
            _ => return Err(unsupported(h)),
        }
        Ok(())
    }

    /// EMIT-COPY-MODIFY (cl plan-0534, Swift's copyModify): the FLWOR
    /// CLAUSES, copy_modify_parts's, written as Appendix E.1's
    /// transformWithExpr (XQUF 3.0 §5.7) when they are the reader's
    /// transform_with_ir, else copyModifyExpr (XQUF 3.0 §5.6). A transform
    /// with whose modify is not one xqxuf:expr is refused
    /// no-standard-spelling.
    fn copy_modify(&mut self, clauses: &[Sx]) -> R {
        let (bindings, modify, result) = copy_modify_parts(clauses).ok_or_else(|| unsupported("flwor"))?;
        if let [(_, operand)] = bindings.as_slice() {
            let u = (modify.head() == Some("xquf-focus") && modify.items().len() == 3).then(|| &modify.items()[2]);
            let mut whole = vec![Sx::Kw("flwor")];
            whole.extend(clauses.iter().cloned());
            if Sx::List(whole) == crate::actions::transform_with_ir((*operand).clone(), u.cloned()) {
                if let Some(u) = u.filter(|u| !is_update_expression(u)) {
                    let kind = u.head().unwrap_or("?");
                    return Err(Unsupported {
                        head: format!("xquf-transform-with {kind}"),
                        no_standard_spelling: Some(format!("transform with whose modify is :{kind}, not one update expression: XQUF 3.0 Appendix E.1's transformWithExpr holds a pathExpr and at most one xqxuf:expr")),
                    });
                }
                return self.update("transformWithExpr", |w| {
                    w.as_path(operand)?;
                    match u {
                        Some(u) => w.expr(u),
                        None => Ok(()),
                    }
                });
            }
        }
        self.update("copyModifyExpr", |w| {
            w.update("transformCopies", |w| {
                for (variable, source) in &bindings {
                    w.update("transformCopy", |w| {
                        w.expr(&Sx::form("variable", vec![(*variable).clone()]))?;
                        w.update_wrapped("copySource", source)
                    })?;
                }
                Ok(())
            })?;
            w.update_wrapped("modifyExpr", modify)?;
            w.update_wrapped("returnExpr", result)
        })
    }

    fn arguments(&mut self, args: &[Sx]) -> R {
        if args.is_empty() {
            return Ok(());
        }
        self.element("arguments", &[], |w| {
            for x in args {
                w.expr(x)?;
            }
            Ok(())
        })
    }

    // Postfix and paths

    fn primary(&mut self, f: &Sx) -> R {
        if is_primary(f) {
            return self.expr(f);
        }
        self.element("sequenceExpr", &[], |w| w.expr(f))
    }

    fn as_path(&mut self, f: &Sx) -> R {
        if let Some(h) = f.head() {
            if h == "path" || (is_axis(h) && !is_constructor(f)) || (h == "filter" && !is_primary(f)) {
                return self.expr(f);
            }
        }
        self.element("pathExpr", &[], |w| w.element("stepExpr", &[], |w| w.element("filterExpr", &[], |w| w.primary(f))))
    }

    fn postfix(&mut self, p: &Sx) -> R {
        match p.head() {
            Some("dynamic-call") => self.element("arguments", &[], |w| {
                for x in drop(p.items(), 1) {
                    w.expr(x)?;
                }
                Ok(())
            }),
            Some("lookup-op") => self.element("lookup", &[], |w| w.lookup_key(nth(p.items(), 1))),
            _ => self.element("predicate", &[], |w| w.expr(p)),
        }
    }

    fn lookup_key(&mut self, key: &Sx) -> R {
        match key {
            Sx::Star => self.empty("star"),
            Sx::Int(d) => self.element("integerConstantExpr", &[], |w| w.text("value", d, &[])),
            Sx::Str(s) => self.text("NCName", s, &[]),
            _ => {
                if key.head() != Some("paren") || key.items().len() != 2 {
                    return Err(unsupported("lookup-key"));
                }
                self.element("sequenceExpr", &[], |w| w.expr(&key.items()[1]))?
            }
        }
        Ok(())
    }

    fn filter_form(&mut self, f: &Sx) -> R {
        let base = nth(f.items(), 1);
        let postfixes = drop(f.items(), 2);
        let cut = postfixes.iter().rposition(|p| p.head() == Some("dynamic-call"));
        match cut {
            Some(cut) if cut == postfixes.len() - 1 => {
                let pre = &postfixes[..cut];
                let k = pre.iter().rposition(|p| matches!(p.head(), Some("dynamic-call" | "lookup-op"))).map_or(0, |i| i + 1);
                let (chain, predicates) = pre.split_at(k);
                self.element("dynamicFunctionInvocationExpr", &[], |w| {
                    w.element("functionItem", &[], |w| {
                        if chain.is_empty() {
                            w.primary(base)
                        } else {
                            let mut v = vec![Sx::Kw("filter"), base.clone()];
                            v.extend(chain.iter().cloned());
                            w.primary(&Sx::List(v))
                        }
                    })?;
                    if !predicates.is_empty() {
                        w.element("predicates", &[], |w| {
                            for p in predicates {
                                w.expr(p)?;
                            }
                            Ok(())
                        })?;
                    }
                    w.element("arguments", &[], |w| {
                        for x in drop(postfixes[cut].items(), 1) {
                            w.expr(x)?;
                        }
                        Ok(())
                    })
                })
            }
            _ => self.element("pathExpr", &[], |w| w.filter_step(f)),
        }
    }

    fn filter_step(&mut self, f: &Sx) -> R {
        let is_filter = f.head() == Some("filter") && !is_primary(f);
        let postfixes = if is_filter { drop(f.items(), 2) } else { &[] };
        let cut = postfixes.iter().rposition(|p| p.head() == Some("dynamic-call"));
        let built;
        let base = if !is_filter {
            f
        } else if let Some(cut) = cut {
            let mut v = vec![Sx::Kw("filter"), f.items()[1].clone()];
            v.extend(postfixes[..=cut].iter().cloned());
            built = Sx::List(v);
            &built
        } else {
            &f.items()[1]
        };
        let tail = cut.map_or(postfixes, |c| &postfixes[c + 1..]);
        self.element("stepExpr", &[], |w| {
            w.element("filterExpr", &[], |w| w.primary(base))?;
            for p in tail {
                w.postfix(p)?;
            }
            Ok(())
        })
    }

    fn step(&mut self, s: &Sx) -> R {
        if let Some(h) = s.head() {
            if is_axis(h) && !is_constructor(s) {
                let a = drop(s.items(), 1);
                return self.element("stepExpr", &[], |w| {
                    w.text("xpathAxis", h, &[]);
                    w.node_test(nth(a, 0))?;
                    if a.len() > 1 {
                        w.element("predicates", &[], |w| {
                            for p in &a[1..] {
                                w.expr(p)?;
                            }
                            Ok(())
                        })?;
                    }
                    Ok(())
                });
            }
        }
        self.filter_step(s)
    }

    fn node_test(&mut self, t: &Sx) -> R {
        match t {
            Sx::Kw("node") => self.empty("anyKindTest"),
            Sx::Star => self.empty("Wildcard"),
            Sx::Str(s) => self.text("nameTest", s, &[]),
            _ => match t.head() {
                Some("kind-test") => self.kind_test(t)?,
                Some("qname" | "qname-uri") => self.eqname_element("nameTest", t)?,
                Some("namespace" | "namespace-uri" | "wildcard-local") => self.wildcard(t)?,
                h => return Err(unsupported(format!("node test {}", h.unwrap_or("?")))),
            },
        }
        Ok(())
    }

    fn wildcard(&mut self, t: &Sx) -> R {
        let (2, Sx::Str(s)) = (t.items().len(), nth(t.items(), 1)) else { return Err(unsupported("wildcard")) };
        self.element("Wildcard", &[], |w| match t.head() {
            Some("namespace") => {
                w.text("NCName", s, &[]);
                w.empty("star");
            }
            Some("namespace-uri") => {
                w.text("uri", s, &[]);
                w.empty("star");
            }
            _ => {
                w.empty("star");
                w.text("NCName", s, &[]);
            }
        });
        Ok(())
    }

    fn eqname_element(&mut self, element: &str, name: &Sx) -> R {
        if let Sx::Str(s) = name {
            self.text(element, s, &[]);
            return Ok(());
        }
        let q = name.items();
        match name.head() {
            Some("qname") => {
                let (3, Sx::Str(l)) = (q.len(), nth(q, 2)) else { return Err(unsupported("eqname")) };
                self.text(element, l, &[("prefix", string(&q[1]))]);
            }
            Some("qname-uri") => {
                let (3, Sx::Str(l)) = (q.len(), nth(q, 2)) else { return Err(unsupported("eqname")) };
                self.text(element, l, &[("URI", string(&q[1]))]);
            }
            _ => {
                let Some(Sx::Str(l)) = q.first() else { return Err(unsupported("eqname")) };
                self.text(element, l, &[]);
            }
        }
        Ok(())
    }

    fn kind_test_name(&mut self, element: &str, name: &Sx) -> R {
        self.element(element, &[], |w| {
            if *name == Sx::Star {
                w.empty("star");
                Ok(())
            } else {
                w.eqname_element("QName", name)
            }
        })
    }

    fn kind_test(&mut self, t: &Sx) -> R {
        let a = drop(t.items(), 1);
        let Some(kind) = kw(a.first()) else { return Err(unsupported("kind-test")) };
        match kind {
            "element" | "attribute" => {
                let (test, name) = if kind == "element" { ("elementTest", "elementName") } else { ("attributeTest", "attributeName") };
                self.element(test, &[], |w| {
                    if a.len() > 1 && !a[1].is_nil() {
                        w.kind_test_name(name, &a[1])?;
                    }
                    if a.len() > 2 && !a[2].is_nil() {
                        w.eqname_element("typeName", &a[2])?;
                    }
                    if a.len() > 3 && !a[3].is_nil() {
                        w.empty("nillable");
                    }
                    Ok(())
                })?
            }
            "processing-instruction" => self.element("piTest", &[], |w| {
                if let Sx::Str(s) = nth(a, 1) {
                    w.text("piTarget", s, &[]);
                }
            }),
            "document-node" => self.element("documentTest", &[], |w| {
                if a.len() > 1 && !a[1].is_nil() {
                    w.node_test(&a[1])?;
                }
                Ok(())
            })?,
            "schema-element" => self.eqname_element("schemaElementTest", nth(a, 1))?,
            "schema-attribute" => self.eqname_element("schemaAttributeTest", nth(a, 1))?,
            _ => match kind_test_element(kind) {
                Some(name) if a.len() == 1 => self.empty(name),
                _ => return Err(unsupported(format!("kind-test {kind}"))),
            },
        }
        Ok(())
    }

    // Types

    fn item_type(&mut self, item: &Sx) -> R {
        match item.head() {
            Some("atomic-type") => {
                let q = item.items();
                if q.len() != 3 {
                    return Err(unsupported("atomic-type"));
                }
                self.type_name("atomicType", &q[1], &q[2])
            }
            Some("kind-test") if item.items().len() == 2 && item.items()[1] == Sx::Kw("item") => {
                self.empty("anyItemType");
                Ok(())
            }
            Some("kind-test") => self.kind_test(item),
            Some("function-test") => self.function_test(item),
            h => Err(unsupported(format!("item-type {}", h.unwrap_or("?")))),
        }
    }

    /// EMIT-FUNCTION-LIKE-TEST's function test (cl plan-0573: the updating
    /// function assertion, XQUF 3.0 §2.3.2, among its annotations):
    /// (:function-test :wildcard [:annotations A]) as anyFunctionTest,
    /// (:function-test PARAMS RETURN [:annotations A]) as typedFunctionTest
    /// with its paramTypeList always written; each assertion's name with its
    /// URI, then its constants.
    fn function_test(&mut self, item: &Sx) -> R {
        let it = item.items();
        let wildcard = it.get(1) == Some(&Sx::Kw("wildcard"));
        let options = if wildcard { drop(it, 2) } else { drop(it, 3) };
        let mut annotations: &[Sx] = &[];
        let mut i = 0;
        while i + 1 < options.len() {
            if options[i] == Sx::Kw("annotations") {
                annotations = options[i + 1].items();
            }
            i += 2;
        }
        let annotate = |w: &mut Self| -> R {
            for a in annotations {
                let Some(Sx::Pair(uri, local)) = a.items().first() else { return Err(unsupported("function assertion")) };
                let (Sx::Str(uri), Sx::Str(local)) = (&**uri, &**local) else { return Err(unsupported("function assertion")) };
                w.element("annotation", &[], |w| {
                    w.text("annotationName", local, &[("URI", Some(uri.as_str()))]);
                    let values = drop(a.items(), 1);
                    if !values.is_empty() {
                        w.element("arguments", &[], |w| {
                            for v in values {
                                w.expr(v)?;
                            }
                            Ok(())
                        })?;
                    }
                    Ok(())
                })?;
            }
            Ok(())
        };
        if wildcard {
            return self.element("anyFunctionTest", &[], annotate);
        }
        self.element("typedFunctionTest", &[], |w| {
            annotate(w)?;
            w.element("paramTypeList", &[], |w| {
                for p in nth(it, 1).items() {
                    w.sequence_type("sequenceType", p)?;
                }
                Ok(())
            })?;
            w.sequence_type("sequenceType", nth(it, 2))
        })
    }

    fn sequence_type(&mut self, element: &str, ty: &Sx) -> R {
        let a = drop(ty.items(), 1);
        let Some(item) = a.first() else { return Err(unsupported("seq-type")) };
        self.element(element, &[], |w| {
            if item.items().len() == 2 && item.head() == Some("kind-test") && item.items()[1] == Sx::Kw("empty-sequence") {
                w.empty("voidSequenceType");
                return Ok(());
            }
            // an occurrence on a typed function test belongs to the test,
            // not to its return type (CL's EMIT-SEQUENCE-TYPE)
            if kw(a.get(1)).is_some() && item.head() == Some("function-test") && item.items().get(1) != Some(&Sx::Kw("wildcard")) {
                w.element("parenthesizedItemType", &[], |w| w.item_type(item))?;
            } else {
                w.item_type(item)?;
            }
            if let Some(occurrence) = kw(a.get(1)) {
                w.text("occurrenceIndicator", occurrence, &[]);
            }
            Ok(())
        })
    }

    fn single_type(&mut self, ty: &Sx) -> R {
        let a = drop(ty.items(), 1);
        let Some(t) = a.first().filter(|t| t.head() == Some("atomic-type") && t.items().len() == 3) else {
            return Err(unsupported("cast-target"));
        };
        self.element("singleType", &[], |w| {
            w.type_name("atomicType", &t.items()[1], &t.items()[2])?;
            if a.get(1) == Some(&Sx::Kw("optional")) {
                w.empty("optional");
            }
            Ok(())
        })
    }

    // Constructors

    fn qname_text(&mut self, element: &str, name: &str) {
        match name.split_once(':') {
            Some((prefix, local)) => self.text(element, local, &[("prefix", Some(prefix))]),
            None => self.text(element, name, &[]),
        }
    }

    fn direct_attribute(&mut self, attribute: &Sx) -> R {
        let parts = attribute_value_parts(attribute.getf(1, "value").unwrap_or(&NIL))?;
        let Some(Sx::Str(name)) = attribute.getf(1, "name") else { return Err(unsupported("attribute name")) };
        self.element("attributeConstructor", &[], |w| {
            w.qname_text("attributeName", name);
            if parts.iter().all(|p| string(p).is_some()) {
                let joined: String = parts.iter().filter_map(string).collect();
                w.text("attributeValue", &joined, &[]);
                Ok(())
            } else {
                w.element("attributeValueExpr", &[], |w| {
                    for p in &parts {
                        if let Some(s) = string(p) {
                            w.element("stringConstantExpr", &[], |w| w.text("value", s, &[]));
                        } else {
                            w.expr(p)?;
                        }
                    }
                    Ok(())
                })
            }
        })
    }

    fn computed_name(&mut self, name: &Sx, namespace: Option<&Sx>) -> R {
        match (name, namespace.and_then(string)) {
            (Sx::Str(s), Some(ns)) => self.text("tagName", s, &[("URI", Some(ns))]),
            (Sx::Str(s), None) => self.qname_text("tagName", s),
            _ => self.wrapped("tagNameExpr", name)?,
        }
        Ok(())
    }

    fn element_constructor(&mut self, f: &Sx) -> R {
        let name = f.getf(1, "name").unwrap_or(&NIL);
        let namespace = non_nil(f.getf(1, "namespace"));
        let namespaces = f.getf(1, "namespaces").map(Sx::items).unwrap_or(&[]);
        let attrs = f.getf(1, "attrs").map(Sx::items).unwrap_or(&[]);
        let content = f.getf(1, "content").map(Sx::items).unwrap_or(&[]);
        match name {
            Sx::Str(n) if namespace.is_none() => self.element("elementConstructor", &[], |w| {
                w.qname_text("tagName", n);
                if !namespaces.is_empty() || !attrs.is_empty() {
                    w.element("attributeList", &[], |w| {
                        for b in namespaces {
                            let Sx::Pair(p, u) = b else { return Err(unsupported("namespace declaration")) };
                            w.element("namespaceDeclaration", &[], |w| {
                                if let Some(p) = string(p).filter(|p| !p.is_empty()) {
                                    w.text("prefix", p, &[]);
                                }
                                w.text("uri", string(u).unwrap_or(""), &[]);
                            });
                        }
                        for a in attrs {
                            w.direct_attribute(a)?;
                        }
                        Ok(())
                    })?;
                }
                if !content.is_empty() {
                    // an enclosed expression's element constructor as
                    // itself: elementContent cannot carry its mark
                    // (Sx::enclosed_content_item, cl plan-0649), so the
                    // XQueryX written is the one written before it — CL's
                    // EMIT-XQUERYX
                    w.element("elementContent", &[], |w| {
                        for c in content {
                            w.expr(c.enclosed_element().unwrap_or(c))?;
                        }
                        Ok(())
                    })?;
                }
                Ok(())
            }),
            _ => {
                if !namespaces.is_empty() || !attrs.is_empty() || content.len() > 1 {
                    return Err(unsupported("element computed-with-direct-parts"));
                }
                self.element("computedElementConstructor", &[], |w| {
                    w.computed_name(name, namespace)?;
                    if let Some(c) = content.first() {
                        w.wrapped("contentExpr", c.enclosed_element().unwrap_or(c))?;
                    }
                    Ok(())
                })
            }
        }
    }

    fn computed_constructor(&mut self, h: &str, f: &Sx) -> R {
        if h == "attribute" {
            self.element("computedAttributeConstructor", &[], |w| {
                w.computed_name(f.getf(1, "name").unwrap_or(&NIL), non_nil(f.getf(1, "namespace")))?;
                w.wrapped("valueExpr", f.getf(1, "value").unwrap_or(&NIL))
            })
        } else {
            self.element("computedNamespaceConstructor", &[], |w| {
                if let Some(s) = f.getf(1, "prefix").and_then(string) {
                    w.text("prefix", s, &[]);
                } else if let Some(p) = f.getf(1, "prefix-expr") {
                    w.wrapped("prefixExpr", p)?;
                }
                w.wrapped("URIExpr", f.getf(1, "uri").unwrap_or(&NIL))
            })
        }
    }

    // typeswitch, try, inline functions, quantifiers

    fn typeswitch(&mut self, a: &[Sx]) -> R {
        self.element("typeswitchExpr", &[], |w| {
            w.wrapped("argExpr", nth(a, 0))?;
            for clause in drop(a, 1) {
                let mut rest = drop(clause.items(), 1);
                let mut name = None;
                if rest.first() == Some(&Sx::Kw("as")) {
                    name = Some(nth(rest, 1));
                    rest = drop(rest, 2);
                }
                match clause.head() {
                    Some("case") => w.element("typeswitchExprCaseClause", &[], |w| {
                        if let Some(name) = name {
                            w.variable_name("variableBinding", name)?;
                        }
                        let ty = nth(rest, 0);
                        if ty.head() == Some("type-union") {
                            w.element("sequenceTypeUnion", &[], |w| {
                                for m in drop(ty.items(), 1) {
                                    w.sequence_type("sequenceType", m)?;
                                }
                                Ok(())
                            })?;
                        } else {
                            w.sequence_type("sequenceType", ty)?;
                        }
                        w.wrapped("resultExpr", nth(rest, 1))
                    })?,
                    Some("default") => w.element("typeswitchExprDefaultClause", &[], |w| {
                        if let Some(name) = name {
                            w.variable_name("variableBinding", name)?;
                        }
                        w.wrapped("resultExpr", nth(rest, 0))
                    })?,
                    _ => return Err(unsupported("typeswitch clause")),
                }
            }
            Ok(())
        })
    }

    fn catch_name_test(&mut self, t: &Sx) -> R {
        if *t == Sx::Kw("wildcard") || t.head() == Some("wildcard") {
            self.empty("Wildcard");
            return Ok(());
        }
        let q = drop(t.items(), 1);
        if q.len() != 2 {
            return Err(unsupported("catch name test"));
        }
        let (prefix, local) = (&q[0], &q[1]);
        let any = Sx::Kw("any");
        let uri = || prefix.items().last().and_then(string);
        if *local == any && prefix.head() == Some("uri") {
            self.element("Wildcard", &[], |w| {
                w.text("uri", uri().unwrap_or(""), &[]);
                w.empty("star");
            });
        } else if *local == any {
            self.element("Wildcard", &[], |w| {
                w.text("NCName", string(prefix).unwrap_or(""), &[]);
                w.empty("star");
            });
        } else if *prefix == any {
            self.element("Wildcard", &[], |w| {
                w.empty("star");
                w.text("NCName", string(local).unwrap_or(""), &[]);
            });
        } else if prefix.head() == Some("uri") {
            self.text("nameTest", string(local).unwrap_or(""), &[("URI", uri())]);
        } else {
            self.text("nameTest", string(local).unwrap_or(""), &[("prefix", string(prefix))]);
        }
        Ok(())
    }

    fn inline_function(&mut self, a: &[Sx]) -> R {
        if a.len() < 3 {
            return Err(unsupported("inline-fn"));
        }
        let mut opts = vec![Sx::Kw("opts")];
        opts.extend(a[3..].iter().cloned());
        let opts = Sx::List(opts);
        self.element("inlineFunctionExpr", &[], |w| {
            w.declaration_annotations(&opts, 1)?;
            w.element("paramList", &[], |w| {
                for p in a[0].items() {
                    let pi = p.items();
                    w.element("param", &[], |w| {
                        w.variable_name("varName", nth(pi, 1))?;
                        if pi.len() > 2 && !pi[2].is_nil() {
                            w.sequence_type("typeDeclaration", &pi[2])?;
                        }
                        Ok(())
                    })?;
                }
                Ok(())
            })?;
            if !a[1].is_nil() {
                w.sequence_type("typeDeclaration", &a[1])?;
            }
            w.wrapped("functionBody", &a[2])
        })
    }

    fn quantified_binding(&mut self, b: &Sx) -> R {
        let bi = drop(b.items(), 1);
        self.element("quantifiedExprInClause", &[], |w| {
            w.element("typedVariableBinding", &[], |w| {
                w.variable_name("varName", nth(bi, 0))?;
                if let Some(t) = b.getf(3, "type") {
                    w.sequence_type("typeDeclaration", t)?;
                }
                Ok(())
            })?;
            w.wrapped("sourceExpr", nth(bi, 1))
        })
    }

    /// The <annotation> children for a declaration whose plist (after
    /// SKIP items) is OPTS (EMIT-DECLARATION-ANNOTATIONS).
    fn declaration_annotations(&mut self, opts: &Sx, skip: usize) -> R {
        if let Some(annotations) = non_nil(opts.getf(skip, "annotations")) {
            for a in annotations.items() {
                // ((URI . LOCAL) VALUE …)
                let Some(Sx::Pair(uri, local)) = a.items().first() else { return Err(unsupported("annotation")) };
                let (Sx::Str(uri), Sx::Str(local)) = (&**uri, &**local) else { return Err(unsupported("annotation")) };
                self.element("annotation", &[], |w| {
                    let uri = (uri != "http://www.w3.org/2012/xquery").then_some(uri.as_str());
                    w.text("annotationName", local, &[("URI", uri)]);
                    let values = drop(a.items(), 1);
                    if !values.is_empty() {
                        w.element("arguments", &[], |w| {
                            for v in values {
                                if !matches!(v.head(), Some("literal" | "number")) {
                                    return Err(unsupported("annotation constant"));
                                }
                                w.expr(v)?;
                            }
                            Ok(())
                        })?;
                    }
                    Ok(())
                })?;
            }
        } else if non_nil(opts.getf(skip, "private")).is_some() {
            self.element("annotation", &[], |w| w.text("annotationName", "private", &[]));
        }
        Ok(())
    }

    // FLWOR

    fn typed_binding(&mut self, name: &Sx, ty: Option<&Sx>) -> R {
        self.element("typedVariableBinding", &[], |w| {
            w.variable_name("varName", name)?;
            if let Some(ty) = non_nil(ty) {
                w.sequence_type("typeDeclaration", ty)?;
            }
            Ok(())
        })
    }

    fn for_item(&mut self, name: &Sx, e: &Sx, at: Option<&Sx>, ty: Option<&Sx>, allowing_empty: bool) -> R {
        self.element("forClauseItem", &[], |w| {
            w.typed_binding(name, ty)?;
            if allowing_empty {
                w.empty("allowingEmpty");
            }
            if let Some(at) = non_nil(at) {
                w.variable_name("positionalVariableBinding", at)?;
            }
            w.wrapped("forExpr", e)
        })
    }

    fn let_item(&mut self, name: &Sx, e: &Sx, ty: Option<&Sx>) -> R {
        self.element("letClauseItem", &[], |w| {
            w.typed_binding(name, ty)?;
            w.wrapped("letExpr", e)
        })
    }

    fn flwor_clause(&mut self, c: &Sx) -> R {
        let a = drop(c.items(), 1);
        match c.head() {
            Some("for") => {
                if c.getf(2, "over").is_some() {
                    return Err(unsupported("for over"));
                }
                self.element("forClause", &[], |w| {
                    w.for_item(
                        nth(a, 0),
                        c.getf(2, "in").unwrap_or(&NIL),
                        c.getf(2, "at"),
                        c.getf(2, "type"),
                        non_nil(c.getf(2, "allowing-empty")).is_some(),
                    )
                })
            }
            Some("let") => self.element("letClause", &[], |w| w.let_item(nth(a, 0), c.getf(2, "=").unwrap_or(&NIL), c.getf(2, "type"))),
            Some("where") => self.wrapped("whereClause", nth(a, 0)),
            Some("count") => self.element("countClause", &[], |w| w.element("varRef", &[], |w| w.variable_name("name", nth(a, 0)))),
            Some("return") => self.wrapped("returnClause", nth(a, 0)),
            Some("order-by") => self.element("orderByClause", &[], |w| {
                for spec in a {
                    w.order_spec(spec)?;
                }
                Ok(())
            }),
            Some("group-by") => self.element("groupByClause", &[], |w| {
                for key in a {
                    w.element("groupingSpec", &[], |w| match key {
                        Sx::List(ki) if key.head().is_none() => {
                            w.variable_name("varName", nth(ki, 0))?;
                            if key.getf(1, "type").is_some() {
                                return Err(unsupported("group-by typed key"));
                            }
                            if let Some(coll) = key.getf(1, "collation").and_then(string) {
                                w.text("collation", coll, &[]);
                            }
                            Ok(())
                        }
                        _ => w.variable_name("varName", key),
                    })?;
                }
                Ok(())
            }),
            h => Err(unsupported(format!("flwor-clause {}", h.unwrap_or("?")))),
        }
    }

    fn order_spec(&mut self, spec: &Sx) -> R {
        let s = spec.items();
        let Some(e) = s.first() else { return Err(unsupported("order spec")) };
        let descending = s.get(1) == Some(&Sx::Kw("desc"));
        let empty = spec.getf(2, "empty");
        let collation = spec.getf(2, "collation").and_then(string);
        self.element("orderBySpec", &[], |w| {
            w.wrapped("orderByExpr", e)?;
            if descending || empty.is_some() || collation.is_some() {
                w.element("orderModifier", &[], |w| {
                    if descending {
                        w.text("orderingKind", "descending", &[]);
                    }
                    if let Some(k) = kw(empty) {
                        w.text("emptyOrderingMode", &format!("empty {k}"), &[]);
                    }
                    if let Some(collation) = collation {
                        w.text("collation", collation, &[]);
                    }
                });
            }
            Ok(())
        })
    }

    // Modules

    fn main_module(&mut self, ir: &Sx, namespaces: &[(String, String)]) -> R {
        let (core, outer) = peel(&OUTER_STAMPS, ir);
        let is_module = core.head() == Some("main-module");
        let prolog = if is_module { core.getf(1, "prolog").map(Sx::items).unwrap_or(&[]) } else { &[] };
        let (body, inner) = peel(&INNER_STAMPS, if is_module { core.getf(1, "body").unwrap_or(&NIL) } else { core });
        self.element("mainModule", &[], |w| {
            w.prolog_element(prolog, namespaces, &outer, &inner)?;
            w.wrapped("queryBody", body)
        })
    }

    fn library_module(&mut self, ir: &Sx, namespaces: &[(String, String)]) -> R {
        let prolog = ir.getf(1, "prolog").map(Sx::items).unwrap_or(&[]);
        let mut inner = Settings::new();
        for d in prolog {
            let form = match d.head() {
                Some("function") => d.getf(2, "body"),
                Some("variable") => d.getf(2, "=").or_else(|| d.getf(2, "external")),
                _ => None,
            };
            if let Some(form) = non_nil(form) {
                inner = peel(&INNER_STAMPS, form).1;
                break;
            }
        }
        self.element("libraryModule", &[], |w| {
            w.element("moduleDecl", &[], |w| {
                w.text("prefix", ir.getf(1, "prefix").and_then(string).unwrap_or(""), &[]);
                w.text("uri", ir.getf(1, "uri").and_then(string).unwrap_or(""), &[]);
            });
            w.prolog_element(prolog, namespaces, &Settings::new(), &inner)
        })
    }

    fn prolog_element(&mut self, prolog: &[Sx], namespaces: &[(String, String)], outer: &Settings, inner: &Settings) -> R {
        // PROLOG-NAMESPACE-PLAN
        let schemas = outer.get("import-schemas").map(Sx::items).unwrap_or(&[]);
        let schema_uris: Vec<&str> = schemas
            .iter()
            .filter_map(|s| match s {
                Sx::Pair(u, _) => string(u),
                _ => s.items().first().and_then(string),
            })
            .collect();
        let den = inner.get("default-element-namespace").and_then(string);
        let den_by_import = den.is_some_and(|d| schema_uris.contains(&d) && !namespaces.iter().any(|b| b.1 == d));
        let mut claimed: Vec<(String, String)> = Vec::new();
        for u in &schema_uris {
            if let Some(b) = namespaces.iter().find(|b| b.1 == *u) {
                claimed.push(b.clone());
            }
        }
        for d in prolog.iter().filter(|d| d.head() == Some("import-module")) {
            let di = d.items();
            if let (Some(p), Some(u)) = (string(nth(di, 1)), string(nth(di, 2))) {
                claimed.push((p.to_string(), u.to_string()));
            }
        }
        let mut declared: Vec<(String, String)> = namespaces.iter().filter(|b| !claimed.contains(b)).cloned().collect();
        let bound = namespaces.iter().find(|b| b.1 == SERIALIZATION_NAMESPACE);
        let output_prefix = bound.map_or("output", |b| b.0.as_str());
        if outer.contains_key("serialization-parameters") && bound.is_none() {
            declared.push((output_prefix.to_string(), SERIALIZATION_NAMESPACE.to_string()));
        }
        // a revalidation declaration of skip is no declaration (cl plan-0573)
        let has_inner = INNER_STAMPS.iter().any(|s| inner.contains_key(s) && !(*s == "revalidation" && kw(inner.get(s)) == Some("skip")));
        if prolog.is_empty() && declared.is_empty() && outer.is_empty() && !has_inner {
            return Ok(());
        }
        self.element("prolog", &[], |w| {
            for (p, u) in &declared {
                w.element("namespaceDecl", &[], |w| {
                    w.text("prefix", p, &[]);
                    w.text("uri", u, &[]);
                });
            }
            w.setters(outer, inner, den_by_import)?;
            // the schema and module imports
            for s in schemas {
                let (uri, locations) = match s {
                    Sx::Pair(u, l) => (string(u).unwrap_or(""), l.items()),
                    _ => (s.items().first().and_then(string).unwrap_or(""), drop(s.items(), 1)),
                };
                w.element("schemaImport", &[], |w| {
                    if let Some(b) = namespaces.iter().find(|b| b.1 == uri) {
                        w.text("namespacePrefix", &b.0, &[]);
                    } else if Some(uri) == den {
                        w.empty("defaultElementNamespace");
                    }
                    w.text("targetNamespace", uri, &[]);
                    for l in locations.iter().filter_map(string) {
                        w.text("targetLocation", l, &[]);
                    }
                });
            }
            for d in prolog.iter().filter(|d| d.head() == Some("import-module")) {
                let di = d.items();
                w.element("moduleImport", &[], |w| {
                    if let Some(p) = string(nth(di, 1)) {
                        w.text("namespacePrefix", p, &[]);
                    }
                    w.text("targetNamespace", string(nth(di, 2)).unwrap_or(""), &[]);
                    for l in nth(di, 3).items().iter().filter_map(string) {
                        w.text("targetLocation", l, &[]);
                    }
                });
            }
            for d in prolog.iter().filter(|d| d.head() != Some("import-module")) {
                w.part_two(d, inner)?;
            }
            for p in outer.get("serialization-parameters").map(Sx::items).unwrap_or(&[]) {
                let Sx::Pair(l, v) = p else { return Err(unsupported("output option")) };
                let Some(local) = string(l) else { return Err(unsupported("output option")) };
                w.element("optionDecl", &[], |w| {
                    w.text("optionName", local, &[("prefix", Some(output_prefix))]);
                    w.text("optionContents", string(v).unwrap_or(""), &[]);
                });
            }
            Ok(())
        })
    }

    fn setters(&mut self, outer: &Settings, inner: &Settings, den_by_import: bool) -> R {
        if inner.contains_key("element-namespace-fixed") {
            return Err(unsupported("element-namespace-fixed"));
        }
        if let Some(den) = inner.get("default-element-namespace").and_then(string) {
            if !den_by_import {
                self.element("defaultNamespaceDecl", &[], |w| {
                    w.text("defaultNamespaceCategory", "element", &[]);
                    w.text("uri", den, &[]);
                });
            }
        }
        if let Some(base) = inner.get("static-base-uri").and_then(string) {
            self.text("baseUriDecl", base, &[]);
        }
        if let Some(mode) = kw(outer.get("construction-mode")) {
            self.text("constructionDecl", mode, &[]);
        }
        if let Some(copy) = inner.get("copy-namespaces") {
            if let [Sx::Kw(preserve), Sx::Kw(inherit)] = copy.items() {
                self.element("copyNamespacesDecl", &[], |w| {
                    w.text("preserveMode", preserve, &[]);
                    w.text("inheritMode", inherit, &[]);
                });
            }
        }
        if let Some(empty) = kw(inner.get("default-order-empty")) {
            self.text("emptyOrderingDecl", &format!("empty {empty}"), &[]);
        }
        if let Some(collation) = inner.get("default-collation").and_then(string) {
            self.text("defaultCollationDecl", collation, &[]);
        }
        if non_nil(inner.get("decimal-formats")).is_some() {
            // decimal formats: not met by the slice's texts
            return Err(unsupported("decimal-formats"));
        }
        // cl plan-0573: XQUF 3.0 §4.1's revalidation declaration as Appendix
        // E.1's revalidationDecl, after the core's setters (CL's
        // EMIT-REVALIDATION-DECL); skip, the default every module receives,
        // is no declaration and is not written (CL's DEFAULTED-SETTING-P)
        if let Some(mode) = kw(inner.get("revalidation")).filter(|m| *m != "skip") {
            self.update("revalidationDecl", |w| w.out.push_str(mode));
        }
        Ok(())
    }

    fn part_two(&mut self, d: &Sx, inner: &Settings) -> R {
        match d.head() {
            Some("function") => {
                let di = d.items();
                if d.getf(2, "public").is_some() {
                    return Err(unsupported("function annotations"));
                }
                self.element("functionDecl", &[], |w| {
                    w.declaration_annotations(d, 2)?;
                    let q = nth(di, 1).items();
                    if q.len() != 2 {
                        return Err(unsupported("function name"));
                    }
                    w.type_name("functionName", &q[0], &q[1])?;
                    w.element("paramList", &[], |w| {
                        for p in d.getf(2, "params").map(Sx::items).unwrap_or(&[]) {
                            w.element("param", &[], |w| {
                                if let Sx::List(pi) = p {
                                    w.variable_name("varName", nth(pi, 0))?;
                                    if let Some(t) = p.getf(1, "type") {
                                        w.sequence_type("typeDeclaration", t)?;
                                    }
                                    Ok(())
                                } else {
                                    w.variable_name("varName", p)
                                }
                            })?;
                        }
                        Ok(())
                    })?;
                    if let Some(rt) = non_nil(d.getf(2, "return-type")) {
                        w.sequence_type("typeDeclaration", rt)?;
                    }
                    if let Some(body) = non_nil(d.getf(2, "body")) {
                        w.wrapped("functionBody", strip(body, inner)?)
                    } else {
                        w.empty("externalDefinition");
                        Ok(())
                    }
                })
            }
            Some("variable") => {
                if d.getf(2, "public").is_some() {
                    return Err(unsupported("variable annotations"));
                }
                let name = nth(d.items(), 1);
                let external = drop(d.items(), 2).contains(&Sx::Kw("external"));
                self.element("varDecl", &[], |w| {
                    w.declaration_annotations(d, 2)?;
                    w.variable_name("varName", name)?;
                    if let Some(t) = non_nil(d.getf(2, "type")) {
                        w.sequence_type("typeDeclaration", t)?;
                    }
                    if external {
                        w.element("external", &[], |w| match non_nil(d.getf(2, "external")) {
                            Some(v) => w.wrapped("varValue", strip(v, inner)?),
                            None => Ok(()),
                        })
                    } else {
                        w.wrapped("varValue", strip(d.getf(2, "=").unwrap_or(&NIL), inner)?)
                    }
                })
            }
            Some("context-item-decl") => {
                if d.getf(1, "context-value").is_some() {
                    return Err(unsupported("context-item-decl context-value"));
                }
                let external = drop(d.items(), 1).contains(&Sx::Kw("external"));
                let value = d.getf(1, "value");
                self.element("contextItemDecl", &[], |w| {
                    if let Some(t) = d.getf(1, "type").filter(|t| t.items().len() > 1) {
                        w.element("contextItemType", &[], |w| w.item_type(&t.items()[1]))?;
                    }
                    if external {
                        w.element("external", &[], |w| match non_nil(value) {
                            Some(v) => w.wrapped("varValue", strip(v, inner)?),
                            None => Ok(()),
                        })
                    } else {
                        w.wrapped("varValue", strip(value.unwrap_or(&NIL), inner)?)
                    }
                })
            }
            h => Err(unsupported(format!("prolog {}", h.unwrap_or("?")))),
        }
    }
}
