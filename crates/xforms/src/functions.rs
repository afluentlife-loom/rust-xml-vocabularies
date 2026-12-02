//! The XForms 1.1 Function Library (XForms 1.1 §7.6 – §7.11), as
//! form-functions.lisp registers it: each function a declared function of
//! the static context (eval.rs claims the unprefixed calls), its body an
//! `Expr::Ext` reading its arguments, converted by the engine's own
//! string(), number() and boolean() (xdm::rt's), and the evaluation's site.
//!
//! An error in a function is XForms 1.1 §7.5's: what exception it becomes
//! is the evaluating expression's business, so it is a dynamic error here
//! (code XFFN), which FM-EVAL turns into its ON-ERROR's answer.

use crate::dom::{Kind, NodeId};
use crate::eval::{item_node, site, site_fm, store_node, XF_FN_NS};
use crate::events::EvVal;
use std::sync::Arc;
use xdm::rt::{self, Item, Seq};
use xdm::{AtomicValue, XdmError, XdmResult};
use xpath_ir::ctx::Cx;
use xpath_ir::plan::{Expr, Ext, InlineFn};
use xpath_ir::xqeval::UserFn;

/// (NAME MIN-ARITY MAX-ARITY), +XFORMS-FUNCTIONS+'s rows.
pub const TABLE: [(&str, usize, usize); 28] = [
    ("boolean-from-string", 1, 1),
    ("is-card-number", 0, 1),
    ("avg", 1, 1),
    ("min", 1, 1),
    ("max", 1, 1),
    ("count-non-empty", 1, 1),
    ("index", 1, 1),
    ("power", 2, 2),
    ("random", 0, 1),
    ("property", 1, 1),
    ("digest", 2, 3),
    ("hmac", 3, 4),
    ("local-date", 0, 0),
    ("local-dateTime", 0, 0),
    ("now", 0, 0),
    ("days-from-date", 1, 1),
    ("days-to-date", 1, 1),
    ("seconds-from-dateTime", 1, 1),
    ("seconds-to-dateTime", 1, 1),
    ("adjust-dateTime-to-timezone", 1, 1),
    ("seconds", 1, 1),
    ("months", 1, 1),
    ("instance", 0, 1),
    ("current", 0, 0),
    ("id", 1, 2),
    ("context", 0, 0),
    ("choose", 3, 3),
    ("event", 1, 1),
];

pub fn is_xforms_function(name: &str, arity: usize) -> bool {
    TABLE.iter().any(|(n, lo, hi)| *n == name && *lo <= arity && arity <= *hi)
}

pub fn is_declared_name(name: &str) -> bool {
    TABLE.iter().any(|(n, _, _)| *n == name)
}

/// The declared functions: every row at every arity it takes.
pub fn user_functions() -> Vec<UserFn> {
    let mut v = Vec::new();
    for (name, lo, hi) in TABLE {
        for arity in lo..=hi {
            let body = Expr::Ext(Arc::new(XfCall { name, arity }));
            let f = InlineFn { params: (0..arity).map(|i| (format!("arg{}", i + 1), None)).collect(), result: None, body, captures: Vec::new(), updating: false };
            v.push(UserFn { uri: XF_FN_NS.to_string(), prefix: None, local: name.to_string(), f: Arc::new(f) });
        }
    }
    v
}

#[derive(Debug)]
struct XfCall {
    name: &'static str,
    arity: usize,
}

fn ferr(name: &str, message: impl Into<String>) -> XdmError {
    XdmError::new("XFFN", format!("XForms function {name}(): {}", message.into()))
}

fn arg_string(seq: &[Item<'_>]) -> XdmResult<String> {
    let s = rt::fn_string(seq)?;
    Ok(match s.first() {
        Some(Item::Atomic(a)) => a.string_value(),
        _ => String::new(),
    })
}

fn arg_number(seq: &[Item<'_>]) -> XdmResult<f64> {
    let s = rt::fn_number(seq, false)?;
    Ok(match s.first() {
        Some(Item::Atomic(AtomicValue::Double(x))) => *x,
        _ => f64::NAN,
    })
}

fn arg_boolean(seq: &[Item<'_>]) -> XdmResult<bool> {
    rt::ebv(seq)
}

fn string<'d>(s: impl AsRef<str>) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::string(s.as_ref()))]
}

fn boolean<'d>(b: bool) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::Boolean(b))]
}

/// NODE-NUMBER-STRING: XPath 1.0's Number, else NaN.
pub fn node_number_string(s: &str) -> f64 {
    let t = s.trim_matches([' ', '\t', '\n', '\r']);
    let body = t.strip_prefix('-').unwrap_or(t);
    let ok = !body.is_empty() && {
        let (int, frac) = match body.split_once('.') {
            Some((i, f)) => (i, Some(f)),
            None => (body, None),
        };
        int.chars().all(|c| c.is_ascii_digit()) && frac.is_none_or(|f| f.chars().all(|c| c.is_ascii_digit())) && (!int.is_empty() || frac.is_some_and(|f| !f.is_empty()))
    };
    if !ok {
        return f64::NAN;
    }
    let text = if body.starts_with('.') { format!("0{body}") } else if body.ends_with('.') { format!("{body}0") } else { body.to_string() };
    let v: f64 = text.parse().unwrap_or(f64::NAN);
    if t.starts_with('-') {
        -v
    } else {
        v
    }
}

impl Ext for XfCall {
    fn eval<'a, 'd>(&self, cx: &Cx<'a, 'd>) -> XdmResult<Seq<'d>> {
        let s = site();
        let fm = site_fm(&s);
        let args: Vec<Seq<'d>> = (0..self.arity).map(|i| cx.local(i)).collect();
        let nodes = |seq: &Seq<'d>| -> Vec<NodeId> { seq.iter().filter_map(|i| item_node(fm, i)).collect() };
        let numbers = |seq: &Seq<'d>| -> Option<Vec<f64>> {
            let ns: Vec<f64> = nodes(seq).into_iter().map(|n| node_number_string(&fm.store.string_value(n))).collect();
            if ns.is_empty() || ns.iter().any(|x| x.is_nan()) {
                None
            } else {
                Some(ns)
            }
        };
        let name = self.name;
        Ok(match name {
            "boolean-from-string" => {
                let v = arg_string(&args[0])?;
                boolean(v.eq_ignore_ascii_case("true") || v == "1")
            }
            "is-card-number" => {
                let v = match args.first() {
                    Some(a) => arg_string(a)?,
                    None => s.current.map(|n| fm.store.string_value(n)).unwrap_or_default(),
                };
                boolean((12..=19).contains(&v.chars().count()) && v.chars().all(|c| c.is_ascii_digit()) && luhn(&v))
            }
            "avg" => rt::double(numbers(&args[0]).map(|ns| ns.iter().sum::<f64>() / ns.len() as f64).unwrap_or(f64::NAN)),
            "min" => rt::double(numbers(&args[0]).map(|ns| ns.into_iter().fold(f64::INFINITY, f64::min)).unwrap_or(f64::NAN)),
            "max" => rt::double(numbers(&args[0]).map(|ns| ns.into_iter().fold(f64::NEG_INFINITY, f64::max)).unwrap_or(f64::NAN)),
            "count-non-empty" => rt::double(nodes(&args[0]).into_iter().filter(|n| !fm.store.string_value(*n).is_empty()).count() as f64),
            "index" => {
                let id = arg_string(&args[0])?;
                match fm.repeat_index_by_id(&id) {
                    Ok(Some(i)) => rt::double(i as f64),
                    Ok(None) => rt::double(f64::NAN),
                    Err(h) => {
                        *s.halt.borrow_mut() = Some(h);
                        return Err(XdmError::new("XFHALT", "a halt inside index()"));
                    }
                }
            }
            "power" => {
                let (b, e) = (arg_number(&args[0])?, arg_number(&args[1])?);
                let r = b.powf(e);
                // NaN when either is, and when the result is no real number:
                // a negative base's fractional power, an overflow (the
                // oracle's EXPT signals, and its handler answers NaN)
                rt::double(if b.is_nan() || e.is_nan() || (!r.is_finite() && b.is_finite() && e.is_finite()) { f64::NAN } else { r })
            }
            "random" => {
                // the form's generator, seeded by the host (decision 461);
                // random(true) reseeds it from its own next draw, so a fixed
                // seed fixes every value the form draws
                if let Some(a) = args.first() {
                    if arg_boolean(a)? {
                        let mut st = fm.st.borrow_mut();
                        st.rng = xpath_ir::ctx::splitmix(st.rng).1;
                    }
                }
                rt::double(next_random(fm))
            }
            "property" => {
                let n = arg_string(&args[0])?;
                match n.as_str() {
                    "version" => string("1.1"),
                    "conformance-level" => string("full"),
                    _ if qname_but_not_ncname(&n) => string(""),
                    _ => return Err(ferr(name, format!("reserved property name {n:?}"))),
                }
            }
            "digest" => {
                let alg = arg_string(&args[1])?;
                let enc = match args.get(2) {
                    Some(a) => Some(arg_string(a)?),
                    None => None,
                };
                let data = arg_string(&args[0])?;
                let d = crate::hash::digest(&alg, data.as_bytes()).ok_or_else(|| ferr(name, format!("unsupported hash algorithm {alg:?}")))?;
                string(encode(name, &d, enc.as_deref())?)
            }
            "hmac" => {
                let alg = arg_string(&args[2])?;
                let enc = match args.get(3) {
                    Some(a) => Some(arg_string(a)?),
                    None => None,
                };
                if crate::hash::digest(&alg, b"").is_none() {
                    return Err(ferr(name, format!("unsupported hash algorithm {alg:?}")));
                }
                let key = arg_string(&args[0])?;
                let data = arg_string(&args[1])?;
                let mac = crate::hash::hmac(&alg, key.as_bytes(), data.as_bytes()).expect("a known algorithm");
                string(encode(name, &mac, enc.as_deref())?)
            }
            "days-from-date" => {
                let t = arg_string(&args[0])?;
                let t = t.trim_matches(' ');
                rt::double(match crate::dates::parse_date_parts(t, false) {
                    Some(p) => crate::dates::days_from_civil(p.y, p.mo, p.d) as f64,
                    None => match crate::dates::parse_date_parts(t, true) {
                        Some(p) => (crate::dates::date_time_seconds(&p) / 86400.0).floor(),
                        None => f64::NAN,
                    },
                })
            }
            "days-to-date" => {
                let n = arg_number(&args[0])?;
                if n.is_finite() {
                    let (y, m, d) = crate::dates::civil_from_days((n + 0.5).floor() as i64);
                    string(format!("{y:04}-{m:02}-{d:02}"))
                } else {
                    string("")
                }
            }
            "seconds-from-dateTime" => {
                let t = arg_string(&args[0])?;
                rt::double(crate::dates::parse_date_parts(t.trim_matches(' '), true).map(|p| crate::dates::date_time_seconds(&p)).unwrap_or(f64::NAN))
            }
            "seconds-to-dateTime" => {
                let n = arg_number(&args[0])?;
                string(if n.is_finite() { crate::dates::format_date_time((n + 0.5).floor(), 0) } else { String::new() })
            }
            "adjust-dateTime-to-timezone" => {
                let t = arg_string(&args[0])?;
                let t = t.trim_matches(' ');
                let tz = fm.timezone;
                string(match crate::dates::parse_date_parts(t, true) {
                    None => String::new(),
                    Some(p) if p.tz.is_none() => format!("{t}{}", &crate::dates::format_date_time(0.0, tz)[19..]),
                    Some(p) => crate::dates::format_date_time(crate::dates::date_time_seconds(&p), tz),
                })
            }
            "seconds" => {
                let t = arg_string(&args[0])?;
                rt::double(crate::dates::parse_duration(t.trim_matches(' ')).map(|d| d.sign * (d.s + 60.0 * d.mi + 3600.0 * d.h + 86400.0 * d.d)).unwrap_or(f64::NAN))
            }
            "months" => {
                let t = arg_string(&args[0])?;
                rt::double(crate::dates::parse_duration(t.trim_matches(' ')).map(|d| d.sign * (d.mo + 12.0 * d.y)).unwrap_or(f64::NAN))
            }
            "now" => string(crate::dates::format_date_time(crate::dates::now_seconds(), 0)),
            "local-dateTime" => string(crate::dates::format_date_time(crate::dates::now_seconds(), fm.timezone)),
            "local-date" => {
                let dt = crate::dates::format_date_time(crate::dates::now_seconds(), fm.timezone);
                string(format!("{}{}", &dt[..10], &dt[19..]))
            }
            "instance" => {
                let id = match args.first() {
                    Some(a) => arg_string(a)?,
                    None => String::new(),
                };
                let model = &fm.models[s.model];
                let doc = {
                    let inst = model.instances.borrow();
                    let i = if id.is_empty() { inst.first() } else { inst.iter().find(|i| i.id.as_deref() == Some(id.as_str())) };
                    i.and_then(|i| i.doc)
                };
                match doc.and_then(|d| fm.store.document_element(d)) {
                    Some(e) => store_node(cx, fm, e).into_iter().collect(),
                    None => Vec::new(),
                }
            }
            "current" => s.current.and_then(|n| store_node(cx, fm, n)).into_iter().collect(),
            "context" => s.context.or(s.current).and_then(|n| store_node(cx, fm, n)).into_iter().collect(),
            "id" => {
                let mut ids: Vec<String> = Vec::new();
                for item in args[0].iter() {
                    let text = match item_node(fm, item) {
                        Some(n) => fm.store.string_value(n),
                        None => match item {
                            Item::Atomic(a) => a.string_value(),
                            _ => String::new(),
                        },
                    };
                    ids.extend(text.trim_matches(' ').split_whitespace().map(str::to_string));
                }
                let from: Vec<NodeId> = match args.get(1) {
                    Some(a) if !nodes(a).is_empty() => nodes(a),
                    _ => s.current.into_iter().collect(),
                };
                let mut roots: Vec<NodeId> = Vec::new();
                for n in from {
                    let r = fm.store.root(n);
                    if !roots.contains(&r) {
                        roots.push(r);
                    }
                }
                let mut out = Vec::new();
                for r in roots {
                    for e in fm.store.subtree_elements(r) {
                        if fm.element_id(e).is_some_and(|i| ids.contains(&i)) {
                            if let Some(it) = store_node(cx, fm, e) {
                                out.push(it);
                            }
                        }
                    }
                }
                out
            }
            "choose" => {
                let t = arg_boolean(&args[0])?;
                if t {
                    args[1].clone()
                } else {
                    args[2].clone()
                }
            }
            "event" => {
                let n = arg_string(&args[0])?;
                match &s.event {
                    None => string(""),
                    Some(ev) => match ev.iter().find(|(k, _)| *k == n) {
                        None => Vec::new(),
                        Some((_, EvVal::Str(v))) => string(v),
                        Some((_, EvVal::Num(x))) => rt::double(*x),
                        Some((_, EvVal::Nodes(ns))) => ns.iter().filter_map(|n| store_node(cx, fm, *n)).collect(),
                    },
                }
            }
            _ => return Err(ferr(name, "not a function of the library")),
        })
    }

    fn kind(&self) -> &'static str {
        "xforms-function"
    }
}

fn luhn(digits: &str) -> bool {
    let mut sum = 0;
    for (i, c) in digits.chars().rev().enumerate() {
        let d = c.to_digit(10).unwrap_or(0);
        sum += if i % 2 == 1 {
            let x = 2 * d;
            if x > 9 {
                x - 9
            } else {
                x
            }
        } else {
            d
        };
    }
    sum % 10 == 0
}

fn qname_but_not_ncname(s: &str) -> bool {
    match s.find(':') {
        Some(c) => c > 0 && c < s.len() - 1 && !s[c + 1..].contains(':'),
        None => false,
    }
}

fn encode(name: &str, octets: &[u8], encoding: Option<&str>) -> XdmResult<String> {
    match encoding {
        None | Some("base64") => Ok(xdm::value::base64_encode(octets)),
        Some("hex") => Ok(octets.iter().map(|b| format!("{b:02x}")).collect()),
        Some(e) => Err(ferr(name, format!("unknown encoding method {e:?}"))),
    }
}

/// random()'s generator, FM's: a splitmix64 step, [0, 1).
fn next_random(fm: &crate::model::FormModel) -> f64 {
    let mut st = fm.st.borrow_mut();
    let (state, out) = xpath_ir::ctx::splitmix(st.rng);
    st.rng = state;
    (out >> 11) as f64 / (1u64 << 53) as f64
}

impl crate::model::FormModel {
    /// The kind of a node, for the functions that read one.
    pub fn is_element(&self, n: NodeId) -> bool {
        self.store.kind(n) == Kind::Element
    }
}
