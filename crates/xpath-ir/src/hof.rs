//! The higher-order functions (F&O 3.1 §16.2, §17.1.6-7, §17.3.11-17):
//! each calls the function items it is given through
//! [`crate::ctx::call_item`] — named, inline, partial, a map or an array —
//! in the dynamic context of the call, and checks what the function test of
//! its parameter requires: the arity (XPTY0004), and a boolean from a
//! predicate.

use crate::ctx::{arity_of, call_item, Cx};
use crate::funcs::{atomize, prim};
use xdm::rt::{self, Cmp, Item, Seq};
use xdm::collation::Collation;
use xdm::{AtomicValue, XdmError, XdmResult};

/// The function argument F of WHAT, which must take ARITY arguments.
pub fn function_arg<'a, 'd>(f: &'a [Item<'d>], arity: usize, what: &str) -> XdmResult<&'a Item<'d>> {
    match f {
        [one] if arity_of(one) == Some(arity) => Ok(one),
        [one] if arity_of(one).is_some() => Err(XdmError::new("XPTY0004", format!("{what}: the function's arity is not {arity}"))),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: the argument is not one function item"))),
    }
}

fn boolean_result(v: Seq<'_>, what: &str) -> XdmResult<bool> {
    match prim(atomize(v)?).as_slice() {
        [Item::Atomic(AtomicValue::Boolean(b))] => Ok(*b),
        [Item::Atomic(AtomicValue::UntypedAtomic(s))] => match s.trim() {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err(XdmError::new("FORG0001", format!("{what}: \"{s}\" is not an xs:boolean"))),
        },
        _ => Err(XdmError::new("XPTY0004", format!("{what}: the function did not return one xs:boolean"))),
    }
}

pub fn for_each<'d>(seq: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let f = function_arg(f, 1, "fn:for-each")?;
    let mut out = Vec::new();
    for i in seq {
        out.extend(call_item(f, vec![vec![i.clone()]], cx)?);
    }
    Ok(out)
}

pub fn filter<'d>(seq: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let f = function_arg(f, 1, "fn:filter")?;
    let mut out = Vec::new();
    for i in seq {
        if boolean_result(call_item(f, vec![vec![i.clone()]], cx)?, "fn:filter")? {
            out.push(i.clone());
        }
    }
    Ok(out)
}

/// F&O 4.0's fn:every (EVERY) and fn:some: whether $predicate holds of
/// every item of SEQ, or of one. `$predicate as fn(item(), xs:integer) as
/// xs:boolean? := fn:boolean#1' (() its default, every-empty): called with
/// the item and its position, a predicate of lower arity with as many of
/// them as it takes (function coercion's lower arity, spec:xpath-40#id-function-coercion “Function Coercion”:
/// true#0, every-27); its xs:boolean? result () is false, an
/// xs:untypedAtomic cast. Its type is checked at the call's conversion
/// first, where 4.0 refuses a substantively disjoint one (plan-0099 S4).
pub fn quantified<'d>(seq: &[Item<'d>], f: Option<&[Item<'d>]>, every: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let what = if every { "fn:every" } else { "fn:some" };
    let f = match f {
        None | Some([]) => None,
        Some([one]) if matches!(arity_of(one), Some(0..=2)) => Some(one),
        Some([one]) if arity_of(one).is_some() => return Err(XdmError::new("XPTY0004", format!("{what}: the predicate's arity is above 2"))),
        Some(_) => return Err(XdmError::new("XPTY0004", format!("{what}: the predicate is not one function item"))),
    };
    for (k, i) in seq.iter().enumerate() {
        let holds = match f {
            None => crate::funcs::ebv(std::slice::from_ref(i))?,
            Some(f) => {
                let mut args = vec![vec![i.clone()], rt::integer(k as i64 + 1)];
                args.truncate(arity_of(f).unwrap_or(1));
                let r = call_item(f, args, cx)?;
                !r.is_empty() && boolean_result(r, what)?
            }
        };
        if holds != every {
            return Ok(rt::boolean(holds));
        }
    }
    Ok(rt::boolean(every))
}

pub fn fold_left<'d>(seq: &[Item<'d>], zero: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let f = function_arg(f, 2, "fn:fold-left")?;
    let mut acc = zero.to_vec();
    for i in seq {
        acc = call_item(f, vec![acc, vec![i.clone()]], cx)?;
    }
    Ok(acc)
}

pub fn fold_right<'d>(seq: &[Item<'d>], zero: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let f = function_arg(f, 2, "fn:fold-right")?;
    let mut acc = zero.to_vec();
    for i in seq.iter().rev() {
        acc = call_item(f, vec![vec![i.clone()], acc], cx)?;
    }
    Ok(acc)
}

pub fn for_each_pair<'d>(a: &[Item<'d>], b: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let f = function_arg(f, 2, "fn:for-each-pair")?;
    let mut out = Vec::new();
    for (x, y) in a.iter().zip(b) {
        out.extend(call_item(f, vec![vec![x.clone()], vec![y.clone()]], cx)?);
    }
    Ok(out)
}

/// fn:apply (F&O 3.1 §16.2.7): the array's members as the arguments;
/// FOAP0001 when their number is not the function's arity.
pub fn apply<'d>(f: &[Item<'d>], args: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let arr = rt::array_arg(args, "fn:apply")?;
    let [f] = f else { return Err(XdmError::new("XPTY0004", "fn:apply: the function is not one item")) };
    let arity = arity_of(f).ok_or_else(|| XdmError::new("XPTY0004", "fn:apply: not a function item"))?;
    if arity != arr.len() {
        return Err(XdmError::new("FOAP0001", format!("fn:apply: a function of arity {arity} given {} arguments", arr.len())));
    }
    call_item(f, arr.to_vec(), cx)
}

/// The sort keys' order (F&O 3.1 §14.2.? fn:sort, "deep-less-than"): the
/// empty sequence first, then item by item — NaN before any number and
/// equal to NaN, strings in collation C's order (None the codepoint
/// collation), anything `lt` cannot compare XPTY0004.
pub(crate) fn key_cmp(a: &[Item<'_>], b: &[Item<'_>], c: Option<&Collation>) -> XdmResult<std::cmp::Ordering> {
    use std::cmp::Ordering::*;
    for (x, y) in a.iter().zip(b) {
        let (Item::Atomic(p), Item::Atomic(q)) = (x, y) else { unreachable!("atomized keys") };
        let p = match p {
            AtomicValue::UntypedAtomic(s) => AtomicValue::string(s),
            other => other.clone().primitive(),
        };
        let q = match q {
            AtomicValue::UntypedAtomic(s) => AtomicValue::string(s),
            other => other.clone().primitive(),
        };
        let nan = |v: &AtomicValue| matches!(v, AtomicValue::Double(d) if d.is_nan()) || matches!(v, AtomicValue::Float(f) if f.is_nan());
        match (nan(&p), nan(&q)) {
            (true, true) => continue,
            (true, false) => {
                return if rt::number(&q).is_nan() || matches!(q, AtomicValue::Integer(_) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_)) {
                    Ok(Less)
                } else {
                    Err(XdmError::new("XPTY0004", "fn:sort: keys of incomparable types"))
                }
            }
            (false, true) => {
                return if matches!(p, AtomicValue::Integer(_) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_)) {
                    Ok(Greater)
                } else {
                    Err(XdmError::new("XPTY0004", "fn:sort: keys of incomparable types"))
                }
            }
            _ => {}
        }
        let text = |v: &AtomicValue| matches!(v, AtomicValue::String(..) | AtomicValue::AnyUri(_));
        if c.is_some() && text(&p) && text(&q) {
            // a collation's comparison weighs its characters (cl plan-0469)
            let (sp, sq) = (Item::Atomic(p.clone()).string_value()?, Item::Atomic(q.clone()).string_value()?);
            xdm::metered::due_running(sp.len() + sq.len(), "fn:sort")?;
            match crate::funcs::collate(&sp, &sq, c) {
                Equal => continue,
                o => return Ok(o),
            }
        }
        let lt = |l: &AtomicValue, r: &AtomicValue| -> XdmResult<bool> {
            match rt::value_compare(&[Item::Atomic(l.clone())], &[Item::Atomic(r.clone())], Cmp::Lt)?.as_slice() {
                [Item::Atomic(AtomicValue::Boolean(b))] => Ok(*b),
                _ => Ok(false),
            }
        };
        if lt(&p, &q).map_err(|_| XdmError::new("XPTY0004", "fn:sort: keys of incomparable types"))? {
            return Ok(Less);
        }
        if lt(&q, &p).map_err(|_| XdmError::new("XPTY0004", "fn:sort: keys of incomparable types"))? {
            return Ok(Greater);
        }
    }
    Ok(a.len().cmp(&b.len()))
}

/// The items of SEQ in the order of their keys (KEY applied, or data()),
/// stable.
fn sorted<'d, T: Clone>(items: &[T], c: Option<&Collation>, key: impl Fn(&T) -> XdmResult<Seq<'d>>) -> XdmResult<Vec<T>> {
    let mut keyed = Vec::with_capacity(items.len());
    for (i, it) in items.iter().enumerate() {
        // each key, and below each comparison, against the deadline (cl
        // plan-0469, decision 752)
        xdm::metered::due_running(1, "fn:sort")?;
        keyed.push((prim(atomize(key(it)?)?), i));
    }
    // a stable merge sort over a comparator that may fail: the keys'
    // order need not be total (a float, a decimal and a double that
    // promotion compares differently, fn-sort-23), which slice::sort_by
    // answers with a panic
    fn merge_sort<'d>(v: Vec<(Seq<'d>, usize)>, c: Option<&Collation>) -> XdmResult<Vec<(Seq<'d>, usize)>> {
        if v.len() <= 1 {
            return Ok(v);
        }
        let mut v = v;
        let right = v.split_off(v.len() / 2);
        let (l, r) = (merge_sort(v, c)?, merge_sort(right, c)?);
        let mut out = Vec::with_capacity(l.len() + r.len());
        let (mut li, mut ri) = (l.into_iter().peekable(), r.into_iter().peekable());
        while let (Some(a), Some(b)) = (li.peek(), ri.peek()) {
            xdm::metered::due_running(1, "fn:sort")?;
            if key_cmp(&b.0, &a.0, c)? == std::cmp::Ordering::Less {
                out.push(ri.next().expect("peeked"));
            } else {
                out.push(li.next().expect("peeked"));
            }
        }
        out.extend(li);
        out.extend(ri);
        Ok(out)
    }
    let order = merge_sort(keyed, c)?;
    let mut out = Vec::with_capacity(order.len());
    for (k, (_, i)) in order.into_iter().enumerate() {
        if k % xdm::metered::STRIDE == 0 {
            xdm::metered::due_running(xdm::metered::STRIDE, "fn:sort")?;
        }
        out.push(items[i].clone());
    }
    Ok(out)
}

/// The collation argument of fn:sort / array:sort, an `xs:string?`: the
/// empty sequence or none the default collation.
fn sort_collation(c: Option<&[Item<'_>]>, cx: &Cx<'_, '_>) -> XdmResult<Option<Collation>> {
    match c {
        None | Some([]) => crate::funcs::resolve_collation(None, false, cx),
        some => crate::funcs::resolve_collation(some, false, cx),
    }
}

pub fn sort<'d>(seq: &[Item<'d>], collation: Option<&[Item<'d>]>, key: Option<&[Item<'d>]>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let c = sort_collation(collation, cx)?;
    let c = c.as_ref();
    match key {
        None => sorted(seq, c, |i| Ok(vec![i.clone()])),
        Some(k) => {
            let f = function_arg(k, 1, "fn:sort")?;
            sorted(seq, c, |i| call_item(f, vec![vec![i.clone()]], cx))
        }
    }
}

pub fn array_sort<'d>(arr: &[Item<'d>], collation: Option<&[Item<'d>]>, key: Option<&[Item<'d>]>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let a = rt::array_arg(arr, "array:sort")?;
    let c = sort_collation(collation, cx)?;
    let c = c.as_ref();
    // each member copied against the deadline (cl plan-0469)
    let mut members: Vec<Seq<'d>> = Vec::with_capacity(a.len());
    for m in a.iter() {
        xdm::metered::due_running(1, "array:sort")?;
        members.push(m.clone());
    }
    let out = match key {
        None => sorted(&members, c, |m| Ok(m.clone()))?,
        Some(k) => {
            let f = function_arg(k, 1, "array:sort")?;
            sorted(&members, c, |m| call_item(f, vec![m.clone()], cx))?
        }
    };
    Ok(vec![rt::array_item(out)])
}

pub fn array_for_each<'d>(arr: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let a = rt::array_arg(arr, "array:for-each")?;
    let f = function_arg(f, 1, "array:for-each")?;
    let mut out = Vec::with_capacity(a.len());
    for m in a.iter() {
        out.push(call_item(f, vec![m.clone()], cx)?);
    }
    Ok(vec![rt::array_item(out)])
}

pub fn array_filter<'d>(arr: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let a = rt::array_arg(arr, "array:filter")?;
    let f = function_arg(f, 1, "array:filter")?;
    let mut out = Vec::new();
    for m in a.iter() {
        if boolean_result(call_item(f, vec![m.clone()], cx)?, "array:filter")? {
            out.push(m.clone());
        }
    }
    Ok(vec![rt::array_item(out)])
}

pub fn array_fold<'d>(arr: &[Item<'d>], zero: &[Item<'d>], f: &[Item<'d>], left: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let a = rt::array_arg(arr, if left { "array:fold-left" } else { "array:fold-right" })?;
    let f = function_arg(f, 2, if left { "array:fold-left" } else { "array:fold-right" })?;
    let mut acc = zero.to_vec();
    if left {
        for m in a.iter() {
            acc = call_item(f, vec![acc, m.clone()], cx)?;
        }
    } else {
        for m in a.iter().rev() {
            acc = call_item(f, vec![m.clone(), acc], cx)?;
        }
    }
    Ok(acc)
}

pub fn array_for_each_pair<'d>(a: &[Item<'d>], b: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let (x, y) = (rt::array_arg(a, "array:for-each-pair")?, rt::array_arg(b, "array:for-each-pair")?);
    let f = function_arg(f, 2, "array:for-each-pair")?;
    let mut out = Vec::new();
    for (m, n) in x.iter().zip(y.iter()) {
        out.push(call_item(f, vec![m.clone(), n.clone()], cx)?);
    }
    Ok(vec![rt::array_item(out)])
}

pub fn map_for_each<'d>(map: &[Item<'d>], f: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let m = rt::map_arg(map, "map:for-each")?;
    let f = function_arg(f, 2, "map:for-each")?;
    let mut out = Vec::new();
    for (k, v) in &m.entries {
        out.extend(call_item(f, vec![vec![Item::Atomic(k.clone())], v.clone()], cx)?);
    }
    Ok(out)
}

/// map:find (F&O 3.1 §17.1.7): every value KEY has in a map anywhere in
/// INPUT, searching maps' values and arrays' members, as an array.
pub fn map_find<'d>(input: &[Item<'d>], key: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let k = crate::funcs::single_key(key, "map:find")?;
    fn walk<'d>(seq: &[Item<'d>], k: &AtomicValue, out: &mut Vec<Seq<'d>>) {
        for i in seq {
            match i {
                Item::Map(m) => {
                    for (key, v) in &m.entries {
                        if rt::same_key(key, k) {
                            out.push(v.clone());
                        }
                    }
                    for (_, v) in &m.entries {
                        walk(v, k, out);
                    }
                }
                Item::Array(a) => {
                    for m in a.iter() {
                        walk(m, k, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(input, &k, &mut out);
    Ok(vec![rt::array_item(out)])
}

/// F&O 4.0's fn:starts-with-subsequence (0), fn:ends-with-subsequence (1)
/// and fn:contains-subsequence (2), the engine's three over one inner loop
/// (%MATCHES-AT-P): $compare called with $input's item first, its
/// xs:boolean? result () false; omitted or (), fn:deep-equal of the two
/// items (%SUBSEQUENCE-COMPARE). cl plan-0346 G5.
pub fn subsequence<'d>(which: u8, input: &[Item<'d>], sub: &[Item<'d>], compare: Option<&[Item<'d>]>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let what = ["fn:starts-with-subsequence", "fn:ends-with-subsequence", "fn:contains-subsequence"][which as usize];
    let f = match compare {
        None | Some([]) => None,
        Some(f) => Some(function_arg(f, 2, what)?),
    };
    let same = |a: &Item<'d>, b: &Item<'d>| -> XdmResult<bool> {
        match f {
            None => crate::funcs::deep_equal_in(std::slice::from_ref(a), std::slice::from_ref(b), None),
            Some(f) => {
                let r = call_item(f, vec![vec![a.clone()], vec![b.clone()]], cx)?;
                Ok(!r.is_empty() && boolean_result(r, what)?)
            }
        }
    };
    let at = |k: usize| -> XdmResult<bool> {
        for (j, b) in sub.iter().enumerate() {
            if !same(&input[k + j], b)? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    if input.len() < sub.len() {
        return Ok(rt::boolean(false));
    }
    let last = input.len() - sub.len();
    let found = match which {
        0 => at(0)?,
        1 => at(last)?,
        _ => {
            let mut any = false;
            for k in 0..=last {
                if at(k)? {
                    any = true;
                    break;
                }
            }
            any
        }
    };
    Ok(rt::boolean(found))
}
