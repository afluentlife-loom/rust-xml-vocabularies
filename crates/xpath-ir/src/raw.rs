//! The raw-IR walk: the decoded IR evaluated as it is, every head, name
//! and literal read again on every evaluation — the baseline plan-0012's
//! benchmark (S4, H3) measures the resolved plan against. It shares the
//! kernel and the function bodies with the plan, so the two differ only
//! in what the plan does once and the walk does each time: resolve a
//! function against the generated table, build a node test from its IR,
//! parse a literal, match a head by its name.
//!
//! It covers the heads the benchmark's expressions use and the literal,
//! operator and call heads around them; anything else is NOT YET.

use crate::ctx::{Cx, Dyn, Frame};
use crate::eval::{doc_order, is_reverse};
use crate::funcs;
use crate::ir::{Atom, Ir, IrNode};
use crate::plan::{axis_of, cmp_of, not_yet_error, Compiler, CompileError, NodeTest, StaticContext};
use xdm::rt::{self, Arith, Axis, Focus, Item, Seq};
use xdm::value::{Decimal, StrType};
use xdm::{AtomicValue, NodeRef, XdmError, XdmResult};

fn static_err(e: CompileError) -> XdmError {
    match e {
        CompileError::Static(e) => e,
        CompileError::NotYet { bucket, key } => not_yet_error(bucket, key),
    }
}

/// Evaluate IR with CONTEXT as the context item.
pub fn evaluate<'d>(ir: &Ir, context: Option<Item<'d>>) -> XdmResult<Seq<'d>> {
    let focus = match context {
        Some(i) => Focus { item: Some(i), position: 1, size: 1 },
        None => Focus::absent(),
    };
    let sc = StaticContext::default();
    let d = Dyn::empty();
    let frame = Frame::new(&d);
    walk(ir, &Cx::new(focus, &frame), &Compiler::new(&sc))
}

fn walk<'d>(ir: &Ir, cx: &Cx<'_, 'd>, c: &Compiler<'_>) -> XdmResult<Seq<'d>> {
    let f = &cx.focus;
    let n = match ir {
        Ir::Node(n) => n,
        Ir::Atom(Atom::Str(s)) => return Ok(rt::string(s)),
        Ir::Atom(_) | Ir::List(_) => return Err(not_yet_error("missing head", "a bare atom")),
    };
    let arg = |i: usize| -> XdmResult<Seq<'d>> { walk(&n.args[i], cx, c) };
    let h = n.name();
    match h {
        "literal" => match n.args.first() {
            Some(Ir::Atom(Atom::Str(s))) => Ok(vec![Item::Atomic(AtomicValue::String(s.as_str().into(), StrType::Str))]),
            Some(Ir::Atom(Atom::Bool(b))) => Ok(rt::boolean(*b)),
            _ => Err(not_yet_error("missing head", "literal shape")),
        },
        "integer" => match n.args.first() {
            Some(Ir::Atom(Atom::Num(t))) => t.parse::<i64>().map(rt::integer).map_err(|_| not_yet_error("type rule", "integer beyond i64")),
            _ => Err(not_yet_error("missing head", "integer shape")),
        },
        "decimal" => match n.args.first().and_then(|a| a.node()).and_then(|l| l.args.first()).or(n.args.first()) {
            Some(Ir::Atom(Atom::Str(t))) => Decimal::parse(t).map(|d| vec![Item::Atomic(AtomicValue::Decimal(d))]).ok_or_else(|| not_yet_error("type rule", "decimal")),
            _ => Err(not_yet_error("missing head", "decimal shape")),
        },
        "number" => match n.args.first() {
            Some(Ir::Atom(Atom::Num(t))) => t.parse::<f64>().map(rt::double).map_err(|_| not_yet_error("missing head", "number text")),
            _ => Err(not_yet_error("missing head", "number shape")),
        },
        "empty-sequence" => Ok(Vec::new()),
        "sequence" => {
            let mut out = Vec::new();
            for a in &n.args {
                out.extend(walk(a, cx, c)?);
            }
            Ok(out)
        }
        "context-item" => f.context(),
        "call" => {
            let name = n.call.as_ref().ok_or_else(|| not_yet_error("missing head", "call"))?;
            // resolved again, every time
            let (_, b) = c.resolve(&name.prefix, &name.local, n.args.len()).map_err(static_err)?;
            let mut vals = Vec::with_capacity(n.args.len());
            for a in &n.args {
                vals.push(walk(a, cx, c)?);
            }
            b.call_values(vals, cx)
        }
        "+" | "-" | "*" | "div" | "idiv" | "mod" if n.args.len() == 2 => {
            let op = match h {
                "+" => Arith::Add,
                "-" => Arith::Sub,
                "*" => Arith::Mul,
                "div" => Arith::Div,
                "idiv" => Arith::IDiv,
                _ => Arith::Mod,
            };
            funcs::arith(&arg(0)?, &arg(1)?, op)
        }
        "neg" | "-" => funcs::unary(&arg(0)?, true),
        "=" | "/=" | "<" | "<=" | ">" | ">=" => Ok(rt::boolean(funcs::general_compare(&arg(0)?, &arg(1)?, cmp_of(h))?)),
        "eq" | "ne" | "lt" | "le" | "gt" | "ge" => funcs::value_compare(&arg(0)?, &arg(1)?, cmp_of(h)),
        "and" => Ok(rt::boolean(funcs::ebv(&arg(0)?)? && funcs::ebv(&arg(1)?)?)),
        "or" => Ok(rt::boolean(funcs::ebv(&arg(0)?)? || funcs::ebv(&arg(1)?)?)),
        "if" => {
            if funcs::ebv(&arg(0)?)? {
                arg(1)
            } else {
                arg(2)
            }
        }
        "to" => funcs::range(&funcs::atomize(arg(0)?)?, &funcs::atomize(arg(1)?)?),
        "string-concat" => funcs::string_concat(arg(0)?, arg(1)?),
        "simple-map" => {
            let input = arg(0)?;
            let size = input.len();
            let mut out = Vec::new();
            for (i, item) in input.into_iter().enumerate() {
                out.extend(walk(&n.args[1], &cx.with_focus(Focus { item: Some(item), position: i + 1, size }), c)?);
            }
            Ok(out)
        }
        "filter" => {
            let base = arg(0)?;
            preds(base, &n.args[1..], cx, c)
        }
        "root" => {
            let mut r = f.node()?;
            while let Some(p) = r.parent() {
                r = p;
            }
            if r.kind() != xdm::NodeKind::Document {
                return Err(XdmError::new("XPDY0050", "the root of the context node's tree is not a document node"));
            }
            Ok(vec![Item::Node(r)])
        }
        "path" => {
            let mut cur = arg(0)?;
            for s in &n.args[1..] {
                cur = path_step(cur, s, cx, c)?;
            }
            Ok(cur)
        }
        _ if axis_of(h).is_some() => {
            let item = f.context_item()?;
            let node = item.as_node().ok_or_else(|| XdmError::new("XPTY0020", "the context item of an axis step is not a node"))?;
            let axis = axis_of(h).expect("checked");
            let mut out = step_from(node, axis, n, cx, c)?;
            if is_reverse(axis) {
                out.reverse();
            }
            Ok(out)
        }
        other => Err(not_yet_error("missing head", other)),
    }
}

fn preds<'d>(mut input: Seq<'d>, ps: &[Ir], cx: &Cx<'_, 'd>, c: &Compiler<'_>) -> XdmResult<Seq<'d>> {
    for p in ps {
        let size = input.len();
        let mut out = Vec::new();
        for (i, item) in input.into_iter().enumerate() {
            let inner = cx.with_focus(Focus { item: Some(item), position: i + 1, size });
            let v = funcs::prim(walk(p, &inner, c)?);
            if rt::predicate_holds(&v, &inner.focus)? {
                out.extend(inner.focus.item);
            }
        }
        input = out;
    }
    Ok(input)
}

/// One step from one node, its node test built from the IR again.
fn step_from<'d>(n: NodeRef<'d>, axis: Axis, step: &IrNode, cx: &Cx<'_, 'd>, c: &Compiler<'_>) -> XdmResult<Seq<'d>> {
    let test: NodeTest = c.name_test(step.args.first().ok_or_else(|| not_yet_error("missing head", "a step without a test"))?).map_err(static_err)?;
    let mut out: Seq<'d> = Vec::new();
    match axis {
        Axis::Child => out.extend(n.children().filter(|x| test.matches(axis, *x)).map(Item::Node)),
        Axis::Attribute => out.extend(n.attributes().filter(|x| test.matches(axis, *x)).map(Item::Node)),
        Axis::SelfAxis => {
            if test.matches(axis, n) {
                out.push(Item::Node(n))
            }
        }
        Axis::Parent => out.extend(n.parent().filter(|p| test.matches(axis, *p)).map(Item::Node)),
        other => out.extend(rt::axis_nodes(n, other).into_iter().filter(|x| test.matches(axis, *x)).map(Item::Node)),
    }
    preds(out, &step.args[1..], cx, c)
}

fn path_step<'d>(input: Seq<'d>, s: &Ir, cx: &Cx<'_, 'd>, c: &Compiler<'_>) -> XdmResult<Seq<'d>> {
    if let Some(n) = s.node() {
        if let Some(axis) = axis_of(n.name()) {
            if let [one] = input.as_slice() {
                let node = one.as_node().ok_or_else(|| XdmError::new("XPTY0019", "an axis step was applied to an item that is not a node"))?;
                let mut out = step_from(node, axis, n, cx, c)?;
                if is_reverse(axis) {
                    out.reverse();
                }
                return Ok(out);
            }
            let mut out = Vec::new();
            for item in &input {
                let node = item.as_node().ok_or_else(|| XdmError::new("XPTY0019", "an axis step was applied to an item that is not a node"))?;
                out.extend(step_from(node, axis, n, cx, c)?);
            }
            return Ok(doc_order(out));
        }
    }
    rt::path_expr_step(input, |f| walk(s, &cx.with_focus(f.clone()), c))
}
