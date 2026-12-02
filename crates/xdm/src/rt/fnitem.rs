//! Function items — the Rust tier's step 44. A child module of `rt`.
//!
//! A function item is DATA (`rt::FnItem`): an id the compiled stylesheet's
//! own `call_function` dispatches on, its arity, its name, and what it
//! captured. The higher-order functions are printed as loops over that
//! dispatcher; what is left for the kernel is the checks those loops make.

use super::*;
use crate::rt::coerce;

/// fn:filter's predicate result (F&O 3.1 §16.2.2): exactly one
/// xs:boolean, or XPTY0004 — the function coercion of its `as xs:boolean`.
pub fn filter_keep(seq: &[Item<'_>]) -> XdmResult<bool> {
    match seq {
        [Item::Atomic(AtomicValue::Boolean(b))] => Ok(*b),
        _ => Err(XdmError::new("XPTY0004", "fn:filter: the predicate must return exactly one xs:boolean")),
    }
}

/// The one function item a `function(*)` argument must be.
fn function_arg<'a, 'd>(seq: &'a [Item<'d>], what: &str) -> XdmResult<&'a FnItem<'d>> {
    match seq {
        [Item::Function(f)] => Ok(f),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: the argument is not one function item"))),
    }
}

/// fn:function-name (F&O 3.1 §16.1.2): the name, or the empty sequence
/// for an anonymous function.
pub fn function_name<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:function-name#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    function_name_body(&seq)
}

/// [`function_name`]'s body: its arguments converted — the compiled tier's by [`function_name`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn function_name_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let f = function_arg(seq, "fn:function-name")?;
    Ok(f.name.clone().map(|q| vec![Item::Atomic(AtomicValue::QName(q))]).unwrap_or_default())
}

/// fn:function-arity (F&O 3.1 §16.1.3).
pub fn function_arity<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:function-arity#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    function_arity_body(&seq)
}

/// [`function_arity`]'s body: its arguments converted — the compiled tier's by [`function_arity`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn function_arity_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let f = function_arg(seq, "fn:function-arity")?;
    Ok(integer(f.arity as i64))
}
