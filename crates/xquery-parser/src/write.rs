//! The exporter's IR->JSON (tools/emit-qt3-cases.lisp), ported: the IR
//! the actions build, written as the wire form the export carries, so a
//! parse is compared with the export node by node. Every clause of IR->JSON
//! is here in its order, with the static context it reads (the statically
//! known namespaces and the default element namespace); a shape it does
//! not model is UNTRANSLATABLE, as there.
//!
//! The module half (MODULE-JSON-FIELDS, DECLARATION-JSON, SETTINGS-JSON,
//! DATUM-JSON, PEEL-STAMPS) is here too: an XQuery row's "prolog",
//! "settings", "externals" and "library".

use super::sx::Sx;
use crate::json::Json;

pub const FN_URI: &str = "http://www.w3.org/2005/xpath-functions";

/// XPath's implicit bindings (DOM::+IMPLICIT-NAMESPACE-BINDINGS+).
pub const IMPLICIT_NAMESPACES: &[(&str, &str)] = &[
    ("xml", "http://www.w3.org/XML/1998/namespace"),
    ("xs", "http://www.w3.org/2001/XMLSchema"),
    ("fn", "http://www.w3.org/2005/xpath-functions"),
    ("math", "http://www.w3.org/2005/xpath-functions/math"),
    ("map", "http://www.w3.org/2005/xpath-functions/map"),
    ("array", "http://www.w3.org/2005/xpath-functions/array"),
    ("err", "http://www.w3.org/2005/xqt-errors"),
];

/// XQuery 3.1 §4.13's prefixes beyond XPath's (+XQUERY-PREDECLARED-NAMESPACES+).
pub const XQUERY_PREDECLARED: &[(&str, &str)] = &[("xsi", "http://www.w3.org/2001/XMLSchema-instance"), ("local", "http://www.w3.org/2005/xquery-local-functions")];

/// The static context the writer reads.
#[derive(Clone, Debug, Default)]
pub struct Statics {
    /// *STATIC-NAMESPACES*, first binding wins.
    pub namespaces: Vec<(String, String)>,
    /// *DEFAULT-ELEMENT-NAMESPACE*.
    pub default_element_namespace: String,
}

/// A shape the writer does not model, named as the exporter names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Untranslatable(pub String);

type W = Result<Json, Untranslatable>;

fn node(h: &str, a: Vec<Json>) -> Json {
    Json::Obj(vec![("h".into(), Json::Str(h.into())), ("a".into(), Json::Arr(a))])
}

fn obj(members: Vec<(&str, Json)>) -> Json {
    Json::Obj(members.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// SBCL's `~a' of a double under *READ-DEFAULT-FLOAT-FORMAT* double-float:
/// the shortest digits that read back, fixed between 10^-3 and 10^7, else
/// `d.ddde±N'.
pub fn cl_double(x: f64) -> String {
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    let sci = format!("{:e}", x.abs());
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let sign = if x < 0.0 { "-" } else { "" };
    let a = x.abs();
    if (1e-3..1e7).contains(&a) {
        let point = exp + 1; // digits before the point
        let s = if point <= 0 {
            format!("0.{}{}", "0".repeat((-point) as usize), digits)
        } else if point as usize >= digits.len() {
            format!("{}{}.0", digits, "0".repeat(point as usize - digits.len()))
        } else {
            format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
        };
        format!("{sign}{s}")
    } else {
        let m = if digits.len() == 1 { format!("{digits}.0") } else { format!("{}.{}", &digits[..1], &digits[1..]) };
        format!("{sign}{m}e{exp}")
    }
}

impl Statics {
    /// PREFIX-URI: a string prefix looked up, (:uri U) read as U.
    fn prefix_uri(&self, prefix: &Sx) -> Option<String> {
        match prefix {
            Sx::List(v) if v.len() == 2 && v[0] == Sx::Kw("uri") => match &v[1] {
                Sx::Str(u) => Some(u.clone()),
                _ => None,
            },
            Sx::Str(p) => self.namespaces.iter().find(|(k, _)| k == p).map(|(_, u)| u.clone()),
            _ => None,
        }
    }

    /// RESOLVED-FIELDS: "uri", or "unbound" and "prefix".
    fn resolved_fields(&self, prefix: &Sx, unprefixed: &str) -> Vec<(String, Json)> {
        if prefix.is_nil() || *prefix == Sx::str("") {
            return vec![("uri".into(), Json::Str(unprefixed.into()))];
        }
        match self.prefix_uri(prefix) {
            Some(u) => vec![("uri".into(), Json::Str(u))],
            None => vec![
                ("unbound".into(), Json::Bool(true)),
                (
                    "prefix".into(),
                    Json::Str(match prefix {
                        Sx::Str(p) => p.clone(),
                        other => format!("{other:?}"),
                    }),
                ),
            ],
        }
    }

    /// VARIABLE-NAME-JSON.
    pub fn variable_name(&self, name: &Sx) -> Result<String, Untranslatable> {
        match name {
            Sx::Var(uri, local) => Ok(if uri.is_empty() { local.clone() } else { format!("Q{{{uri}}}{local}") }),
            Sx::Str(s) => Ok(match s.find(':') {
                Some(c) => match self.prefix_uri(&Sx::str(&s[..c])) {
                    Some(u) => format!("Q{{{u}}}{}", &s[c + 1..]),
                    None => s.clone(),
                },
                None => s.clone(),
            }),
            other => Err(Untranslatable(format!("{other:?}"))),
        }
    }

    fn qname_json(&self, prefix: &Sx, local: &Sx, unprefixed: &str) -> W {
        let p = match prefix {
            Sx::Str(s) => s.clone(),
            _ => String::new(),
        };
        let l = match local {
            Sx::Str(s) => s.clone(),
            other => return Err(Untranslatable(format!("qname local {other:?}"))),
        };
        let mut m = vec![("h".to_string(), Json::Str("qname".into())), ("a".to_string(), Json::Arr(vec![Json::Str(p), Json::Str(l)]))];
        m.extend(self.resolved_fields(prefix, unprefixed));
        Ok(Json::Obj(m))
    }

    fn kind_test_json(&self, form: &[Sx]) -> W {
        let kind = match form.get(1) {
            Some(Sx::Kw(k)) => *k,
            _ => return Err(Untranslatable("kind-test".into())),
        };
        let element_like = matches!(kind, "element" | "schema-element");
        let mut fields: Vec<(String, Json)> = Vec::new();
        let has_name = |f: &Vec<(String, Json)>| f.iter().any(|(k, _)| k == "name");
        for part in &form[2..] {
            match part {
                Sx::Star => fields.push(("name".into(), Json::Str("*".into()))),
                Sx::Kw("nillable") => fields.push(("nillable".into(), Json::Bool(true))),
                Sx::List(v) if v.first() == Some(&Sx::Kw("kind-test")) => fields.push(("inner".into(), self.kind_test_json(v)?)),
                Sx::List(v) if v.first() == Some(&Sx::Kw("qname")) => {
                    let k = if has_name(&fields) { "type" } else { "name" };
                    fields.push((k.into(), self.qname_json(&v[1], &v[2], "")?));
                }
                Sx::List(v) if v.first() == Some(&Sx::Kw("qname-uri")) => {
                    let k = if has_name(&fields) { "type" } else { "name" };
                    fields.push((k.into(), self.ir(part)?));
                }
                Sx::List(v) if v.len() == 1 && matches!(v[0], Sx::Str(_)) => {
                    let def = if element_like { self.default_element_namespace.clone() } else { String::new() };
                    fields.push(("name".into(), self.qname_json(&Sx::Nil, &v[0], &def)?));
                }
                Sx::List(v) if matches!(v.first(), Some(Sx::List(q)) if q.first() == Some(&Sx::Kw("qname"))) => {
                    let q = v[0].items();
                    fields.push(("name".into(), self.qname_json(&q[1], &q[2], "")?));
                }
                Sx::Str(s) => fields.push(("target".into(), Json::Str(s.clone()))),
                _ => return Err(Untranslatable("kind-test".into())),
            }
        }
        let mut m = vec![("h".to_string(), Json::Str("kind-test".into())), ("a".to_string(), Json::Arr(vec![node(kind, vec![])]))];
        m.extend(fields);
        Ok(Json::Obj(m))
    }

    fn node_test_json(&self, test: &Sx, axis: &str) -> W {
        match test {
            Sx::Str(s) => {
                let uri = if matches!(axis, "attribute" | "namespace") { String::new() } else { self.default_element_namespace.clone() };
                Ok(obj(vec![("h", Json::Str("name".into())), ("a", Json::Arr(vec![Json::Str(s.clone())])), ("uri", Json::Str(uri))]))
            }
            Sx::Star => Ok(node("wildcard", vec![])),
            Sx::List(v) if v.first() == Some(&Sx::Kw("qname")) => self.qname_json(&v[1], &v[2], ""),
            Sx::List(v) if v.first() == Some(&Sx::Kw("namespace")) => {
                let p = match &v[1] {
                    Sx::Str(s) => s.clone(),
                    _ => String::new(),
                };
                let mut m = vec![("h".to_string(), Json::Str("ns-wildcard".into())), ("a".to_string(), Json::Arr(vec![Json::Str(p)]))];
                m.extend(self.resolved_fields(&v[1], ""));
                Ok(Json::Obj(m))
            }
            Sx::List(v) if v.first() == Some(&Sx::Kw("namespace-uri")) => {
                let u = match &v[1] {
                    Sx::Str(s) => s.clone(),
                    _ => String::new(),
                };
                Ok(obj(vec![("h", Json::Str("ns-wildcard".into())), ("a", Json::Arr(vec![Json::Str(String::new())])), ("uri", Json::Str(u))]))
            }
            _ => self.ir(test),
        }
    }

    fn all(&self, xs: &[Sx]) -> Result<Vec<Json>, Untranslatable> {
        xs.iter().map(|x| self.ir(x)).collect()
    }

    /// IR->JSON.
    pub fn ir(&self, ir: &Sx) -> W {
        let v = match ir {
            Sx::Nil => return Ok(node("empty-sequence", vec![])),
            Sx::List(v) if v.is_empty() => return Ok(node("empty-sequence", vec![])),
            Sx::T => return Ok(node("literal", vec![Json::Bool(true)])),
            Sx::Dec(d, _) => return Ok(node("decimal", vec![Json::Str(d.clone())])),
            Sx::Int(i) => return Ok(node("integer", vec![Json::Num(i.clone())])),
            Sx::Dbl(d) => return Ok(node("number", vec![Json::Num(cl_double(*d))])),
            Sx::Str(s) => return Ok(node("literal", vec![Json::Str(s.clone())])),
            Sx::Star => return Ok(node("wildcard", vec![])),
            Sx::Kw(k) => return Ok(node(k, vec![])),
            Sx::Var(..) => return Ok(Json::Str(self.variable_name(ir)?)),
            Sx::Pair(a, b) => return Ok(node("pair", vec![self.ir(a)?, self.ir(b)?])),
            Sx::List(v) => v,
        };
        let head = &v[0];
        if let Sx::Kw(h) = head {
            match (*h, v.get(1)) {
                ("number", Some(Sx::Dec(d, _))) => return Ok(node("decimal", vec![Json::Str(d.clone())])),
                ("number", Some(Sx::Int(i))) => return Ok(node("integer", vec![Json::Num(i.clone())])),
                ("number", Some(Sx::Kw(inf @ ("+inf" | "-inf")))) => {
                    let lit = if *inf == "+inf" { "INF" } else { "-INF" };
                    return self.ir(&Sx::form("call", vec![Sx::form("qfunc", vec![Sx::str("xs"), Sx::str("double")]), Sx::form("literal", vec![Sx::str(lit)])]));
                }
                ("number", Some(Sx::Dbl(d))) => return Ok(node("number", vec![Json::Num(cl_double(*d))])),
                ("literal", Some(Sx::Str(s))) if v.len() == 2 => return Ok(node("literal", vec![Json::Str(s.clone())])),
                ("variable", Some(name)) => return Ok(node("variable", vec![Json::Str(self.variable_name(name)?)])),
                ("binding", Some(name)) => {
                    let mut b = node("binding", vec![Json::Str(self.variable_name(name)?), self.ir(v.get(2).unwrap_or(&Sx::Nil))?]);
                    // a for binding over members or entries (PARSER:FOR-BINDING-40)
                    // keeps :over, :value and its types beside "a", as the
                    // exporter's :binding clause writes them since cl plan-0366
                    // (decision 606); any other binding as before
                    let opt = |k: &str| v.get(3..).unwrap_or(&[]).chunks(2).find(|p| p.len() == 2 && matches!(&p[0], Sx::Kw(x) if *x == k)).map(|p| &p[1]);
                    if let (Some(Sx::Kw(over)), Json::Obj(members)) = (opt("over"), &mut b) {
                        members.push(("over".into(), Json::Str(over.to_string())));
                        if let Some(val) = opt("value") {
                            members.push(("value".into(), Json::Str(self.variable_name(val)?)));
                        }
                        if let Some(t) = opt("type") {
                            members.push(("type".into(), self.ir(t)?));
                        }
                        if let Some(t) = opt("value-type") {
                            members.push(("value-type".into(), self.ir(t)?));
                        }
                    }
                    return Ok(b);
                }
                ("fn-param", Some(name)) => {
                    let mut a = vec![Json::Str(self.variable_name(name)?)];
                    if v.len() > 2 {
                        a.push(self.ir(&v[2])?);
                    }
                    return Ok(node("fn-param", a));
                }
                ("kind-test", _) => return self.kind_test_json(v),
                (axis, Some(test)) if AXES.contains(&axis) => {
                    let mut a = vec![self.node_test_json(test, axis)?];
                    a.extend(self.all(&v[2..])?);
                    return Ok(node(axis, a));
                }
                ("qname", _) => return self.qname_json(&v[1], &v[2], ""),
                ("qname-uri", _) => return self.qname_json(&Sx::form("uri", vec![v[1].clone()]), &v[2], ""),
                ("atomic-type", _) => {
                    let p = match &v[1] {
                        Sx::Str(s) => Sx::Str(s.clone()),
                        _ => Sx::str(""),
                    };
                    let mut m = vec![("h".to_string(), Json::Str("atomic-type".into())), ("a".to_string(), Json::Arr(vec![self.ir(&p)?, self.ir(&v[2])?]))];
                    m.extend(self.resolved_fields(&v[1], &self.default_element_namespace));
                    return Ok(Json::Obj(m));
                }
                ("named-fn-ref", _) => {
                    let name = &v[1];
                    let (prefix, local) = match name {
                        Sx::List(q) => (q[1].clone(), q[2].clone()),
                        other => (Sx::Nil, other.clone()),
                    };
                    let local = match local {
                        Sx::Str(s) => s,
                        _ => return Err(Untranslatable("named-fn-ref".into())),
                    };
                    let arity = match &v[2] {
                        Sx::Int(i) => i.clone(),
                        _ => return Err(Untranslatable("named-fn-ref".into())),
                    };
                    let mut m = vec![
                        ("h".to_string(), Json::Str("named-fn-ref".into())),
                        ("a".to_string(), Json::Arr(vec![self.ir(name)?, node("integer", vec![Json::Num(arity)])])),
                        ("name".to_string(), Json::Str(local)),
                    ];
                    m.extend(self.resolved_fields(&prefix, FN_URI));
                    return Ok(Json::Obj(m));
                }
                ("map-ctor", _) => {
                    let mut a = Vec::new();
                    for e in &v[1..] {
                        match e {
                            Sx::Pair(k, val) => a.push(node("map-entry", vec![self.ir(k)?, self.ir(val)?])),
                            _ => return Err(Untranslatable("map-ctor".into())),
                        }
                    }
                    return Ok(node("map-ctor", a));
                }
                ("element", _) => {
                    let bindings = ir.getf(1, "namespaces");
                    if let Some(Sx::List(bs)) = bindings {
                        if !bs.is_empty() {
                            let mut inner = self.clone();
                            let mut added = Vec::new();
                            let mut default = None;
                            for b in bs {
                                if let Sx::Pair(p, u) = b {
                                    if let (Sx::Str(p), Sx::Str(u)) = (&**p, &**u) {
                                        if p.is_empty() {
                                            default.get_or_insert_with(|| u.clone());
                                        } else {
                                            added.push((p.clone(), u.clone()));
                                        }
                                    }
                                }
                            }
                            added.extend(inner.namespaces);
                            inner.namespaces = added;
                            if let Some(d) = default {
                                inner.default_element_namespace = d;
                            }
                            return Ok(node("element", inner.all(&v[1..])?));
                        }
                    }
                }
                _ => {}
            }
        }
        match head {
            Sx::Kw("call") => self.ir(&Sx::List(v[1..].to_vec())),
            Sx::Str(name) => {
                let mut m = vec![
                    ("h".to_string(), Json::Str("call".into())),
                    ("ns".to_string(), Json::Str("fn".into())),
                    ("uri".to_string(), Json::Str(FN_URI.into())),
                    ("name".to_string(), Json::Str(name.clone())),
                ];
                m.push(("a".to_string(), Json::Arr(self.all(&v[1..])?)));
                Ok(Json::Obj(m))
            }
            Sx::List(q) if q.first() == Some(&Sx::Kw("qfunc")) => {
                let prefix = &q[1];
                let local = match &q[2] {
                    Sx::Str(s) => s.clone(),
                    _ => return Err(Untranslatable("qfunc".into())),
                };
                let mut m = vec![
                    ("h".to_string(), Json::Str("call".into())),
                    (
                        "ns".to_string(),
                        Json::Str(match prefix {
                            Sx::Str(s) => s.clone(),
                            _ => String::new(),
                        }),
                    ),
                ];
                m.extend(self.resolved_fields(prefix, FN_URI));
                m.push(("name".to_string(), Json::Str(local)));
                m.push(("a".to_string(), Json::Arr(self.all(&v[1..])?)));
                Ok(Json::Obj(m))
            }
            Sx::List(_) | Sx::Pair(..) | Sx::Var(..) => Ok(Json::Arr(self.all(v)?)),
            Sx::Kw(h) => Ok(node(h, self.all(&v[1..])?)),
            other => Err(Untranslatable(format!("{other:?}"))),
        }
    }
}

/// The heads that are axis steps (+AXES+).
pub const AXES: &[&str] =
    &["child", "descendant", "descendant-or-self", "parent", "ancestor", "ancestor-or-self", "following-sibling", "preceding-sibling", "following", "preceding", "self", "attribute", "namespace"];

// ---------------------------------------------------------------
// the module's members (MODULE-JSON-FIELDS)

const STAMP_HEADS: &[&str] = &[
    "serialization-parameters",
    "construction-mode",
    "import-schemas",
    "static-base-uri",
    "default-collation",
    "default-order-empty",
    "element-namespace-fixed",
    "default-element-namespace",
    "decimal-formats",
    "copy-namespaces",
    // cl plan-0573: the revalidation declaration's (XQUF 3.0 §4.1)
    "revalidation",
];

/// PEEL-STAMPS: IR without its stamp chain, and the chain in its order.
pub fn peel_stamps(ir: &Sx) -> (&Sx, Vec<(&'static str, &Sx)>) {
    let mut settings = Vec::new();
    let mut ir = ir;
    while let Some(h) = ir.head() {
        if !STAMP_HEADS.contains(&h) {
            break;
        }
        let it = ir.items();
        settings.push((h, &it[1]));
        ir = &it[2];
    }
    (ir, settings)
}

/// DATUM-JSON.
pub fn datum_json(d: &Sx) -> W {
    Ok(match d {
        Sx::Nil => Json::Null,
        Sx::List(v) if v.is_empty() => Json::Null,
        Sx::T => Json::Bool(true),
        Sx::Str(s) => Json::Str(s.clone()),
        Sx::Int(i) => Json::Num(i.clone()),
        Sx::Dbl(x) => Json::Num(cl_double(*x)),
        Sx::Kw(k) => Json::Str(k.to_string()),
        Sx::Var(u, l) => Json::Str(if u.is_empty() { l.clone() } else { format!("Q{{{u}}}{l}") }),
        Sx::List(v) => Json::Arr(v.iter().map(datum_json).collect::<Result<_, _>>()?),
        Sx::Pair(a, b) => Json::Arr(vec![datum_json(a)?, datum_json(b)?]),
        other => return Err(Untranslatable(format!("datum {other:?}"))),
    })
}

/// What MODULE-JSON-FIELDS writes for one module IR: the members, and the
/// body's JSON (None for a library module).
pub struct ModuleJson {
    pub members: Vec<(String, Json)>,
    pub body: Option<Json>,
    /// A library module's settings: the stamps on its declared
    /// expressions, which MODULE-JSON-FIELDS (and so the export) does not
    /// write for a library (plan-0034 S1: fn:load-xquery-module compiles a
    /// library with its own prolog's settings).
    pub library_settings: Option<Json>,
}

impl Statics {
    fn declared_expression(&self, ir: &Sx, module_settings: &mut Option<Vec<(&'static str, Sx)>>) -> W {
        let (inner, settings) = peel_stamps(ir);
        let settings: Vec<(&'static str, Sx)> = settings.into_iter().map(|(k, v)| (k, v.clone())).collect();
        match module_settings {
            None => *module_settings = Some(settings),
            Some(m) if *m != settings => return Err(Untranslatable("stamps".into())),
            _ => {}
        }
        self.ir(inner)
    }

    fn function_name_json(&self, name: &Sx) -> Result<Vec<(String, Json)>, Untranslatable> {
        let (prefix, local) = match name {
            Sx::Str(s) => (Sx::Nil, s.clone()),
            Sx::List(v) if v.len() == 2 => (
                v[0].clone(),
                match &v[1] {
                    Sx::Str(s) => s.clone(),
                    _ => return Err(Untranslatable("function name".into())),
                },
            ),
            _ => return Err(Untranslatable("function name".into())),
        };
        let mut m = vec![("local".to_string(), Json::Str(local))];
        m.extend(self.resolved_fields(&prefix, FN_URI));
        if let Sx::Str(p) = &prefix {
            m.push(("prefix".into(), Json::Str(p.clone())));
        }
        Ok(m)
    }

    fn keys_json(&self, decl_head: &str, plist: &[Sx], ms: &mut Option<Vec<(&'static str, Sx)>>) -> Result<Vec<(String, Json)>, Untranslatable> {
        let mut out = Vec::new();
        let mut i = 0;
        while i + 1 < plist.len() {
            let (key, value) = (&plist[i], &plist[i + 1]);
            let k = match key {
                Sx::Kw(k) => *k,
                _ => return Err(Untranslatable(format!("{decl_head} key"))),
            };
            match k {
                "=" | "value" => out.push(("value".into(), self.declared_expression(value, ms)?)),
                "body" => out.push(("body".into(), self.declared_expression(value, ms)?)),
                "type" => out.push(("type".into(), self.ir(value)?)),
                "return-type" => out.push(("return-type".into(), self.ir(value)?)),
                "params" => {
                    let mut ps = Vec::new();
                    for p in value.items() {
                        let (name, rest): (&Sx, &[Sx]) = match p {
                            Sx::List(v) if !v.is_empty() && !matches!(v[0], Sx::Kw(_)) => (&v[0], &v[1..]),
                            other => (other, &[]),
                        };
                        let mut m = vec![("name".to_string(), Json::Str(self.variable_name(name)?))];
                        let ty = rest.chunks(2).find(|c| c[0] == Sx::Kw("type")).map(|c| &c[1]);
                        let default = rest.chunks(2).find(|c| c[0] == Sx::Kw("default")).map(|c| &c[1]);
                        if let Some(t) = ty {
                            if !t.is_nil() {
                                m.push(("type".into(), self.ir(t)?));
                            }
                        }
                        if let Some(d) = default {
                            m.push(("default".into(), self.declared_expression(d, ms)?));
                        }
                        ps.push(Json::Obj(m));
                    }
                    out.push(("params".into(), Json::Arr(ps)));
                }
                "annotations" => {
                    let mut anns = Vec::new();
                    for a in value.items() {
                        let it = a.items();
                        let (uri, local) = match it.first() {
                            Some(Sx::Pair(u, l)) => (u, l),
                            _ => return Err(Untranslatable("annotation".into())),
                        };
                        anns.push(obj(vec![
                            ("uri", Json::Str(sx_string(uri))),
                            ("local", Json::Str(sx_string(local))),
                            ("a", Json::Arr(self.all(&it[1..])?)),
                        ]));
                    }
                    out.push(("annotations".into(), Json::Arr(anns)));
                }
                "private" => out.push(("private".into(), Json::Bool(!value.is_nil()))),
                "external" => {
                    out.push(("external".into(), Json::Bool(true)));
                    if !(value.is_nil() || *value == Sx::T) {
                        out.push(("default".into(), self.declared_expression(value, ms)?));
                    }
                }
                _ => return Err(Untranslatable(decl_head.into())),
            }
            i += 2;
        }
        Ok(out)
    }

    fn declaration_json(&self, d: &Sx, ms: &mut Option<Vec<(&'static str, Sx)>>) -> W {
        let it = d.items();
        match d.head() {
            Some("variable") => {
                let mut m = vec![("h".to_string(), Json::Str("var-decl".into())), ("name".to_string(), Json::Str(self.variable_name(&it[1])?))];
                m.extend(self.keys_json("variable", &it[2..], ms)?);
                Ok(Json::Obj(m))
            }
            Some("function") => {
                let mut m = vec![("h".to_string(), Json::Str("function-decl".into()))];
                m.extend(self.function_name_json(&it[1])?);
                m.extend(self.keys_json("function", &it[2..], ms)?);
                Ok(Json::Obj(m))
            }
            Some("context-item-decl") => {
                let mut m = vec![("h".to_string(), Json::Str("context-item-decl".into()))];
                m.extend(self.keys_json("context-item-decl", &it[1..], ms)?);
                Ok(Json::Obj(m))
            }
            Some("import-module") => Ok(obj(vec![
                ("h", Json::Str("import-module".into())),
                (
                    "prefix",
                    match &it[1] {
                        Sx::Str(p) => Json::Str(p.clone()),
                        _ => Json::Null,
                    },
                ),
                ("uri", Json::Str(sx_string(&it[2]))),
                ("at", Json::Arr(it[3].items().iter().map(|s| Json::Str(sx_string(s))).collect())),
            ])),
            _ => Err(Untranslatable(format!("{d:?}"))),
        }
    }

    /// MODULE-JSON-FIELDS.
    pub fn module_json(&self, ir: &Sx) -> Result<ModuleJson, Untranslatable> {
        let mut ir = ir;
        let mut language = None;
        if ir.is_form("language-version") {
            language = Some(ir.items()[1].clone());
            ir = &ir.items()[2];
        }
        let (inner, top) = peel_stamps(ir);
        let main = inner.is_form("main-module");
        let library = inner.is_form("module");
        let prolog = if main || library { inner.getf(1, "prolog").cloned().unwrap_or(Sx::Nil) } else { Sx::Nil };
        let mut ms: Option<Vec<(&'static str, Sx)>> = None;
        let mut settings: Vec<(&'static str, Sx)> = top.iter().map(|(k, v)| (*k, (*v).clone())).collect();
        let mut body = None;
        if main {
            let b = inner.getf(1, "body").unwrap_or(&Sx::Nil);
            let (bi, per) = peel_stamps(b);
            body = Some(self.ir(bi)?);
            let per: Vec<(&'static str, Sx)> = per.into_iter().map(|(k, v)| (k, v.clone())).collect();
            settings.extend(per.iter().cloned());
            ms = Some(per);
        } else if !library {
            body = Some(self.ir(inner)?);
        }
        let mut decls = Vec::new();
        let mut externals = Vec::new();
        for d in prolog.items() {
            decls.push(self.declaration_json(d, &mut ms)?);
            let ext = |pl: &[Sx]| pl.chunks(2).any(|c| c[0] == Sx::Kw("external"));
            if d.is_form("variable") && ext(&d.items()[2..]) {
                externals.push(Json::Str(self.variable_name(&d.items()[1])?));
            }
            if d.is_form("context-item-decl") && ext(&d.items()[1..]) {
                externals.push(Json::Str(".".into()));
            }
        }
        let mut members = Vec::new();
        if let Some(l) = language {
            members.push(("language".into(), Json::Str(sx_string(&l).trim_matches(':').to_string())));
        }
        if !settings.is_empty() {
            let mut o = Vec::new();
            for (k, v) in &settings {
                o.push((k.to_string(), datum_json(v)?));
            }
            members.push(("settings".into(), Json::Obj(o)));
        }
        if library {
            members.push((
                "library".into(),
                obj(vec![("prefix", Json::Str(sx_string(inner.getf(1, "prefix").unwrap_or(&Sx::Nil)))), ("uri", Json::Str(sx_string(inner.getf(1, "uri").unwrap_or(&Sx::Nil))))]),
            ));
        }
        if !decls.is_empty() {
            members.push(("prolog".into(), Json::Arr(decls)));
        }
        if !externals.is_empty() {
            members.push(("externals".into(), Json::Arr(externals)));
        }
        let library_settings = match (&ms, library) {
            (Some(per), true) if !per.is_empty() => Some(Json::Obj(per.iter().map(|(k, v)| Ok((k.to_string(), datum_json(v)?))).collect::<Result<_, Untranslatable>>()?)),
            _ => None,
        };
        Ok(ModuleJson { members, body, library_settings })
    }
}

fn sx_string(s: &Sx) -> String {
    match s {
        Sx::Str(s) => s.clone(),
        Sx::Kw(k) => k.to_string(),
        _ => String::new(),
    }
}
