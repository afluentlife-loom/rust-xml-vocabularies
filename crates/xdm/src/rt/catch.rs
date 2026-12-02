//! xsl:try / xsl:catch and fn:error — the Rust tier's step 40. A child
//! module of `rt`, so the printer names these `rt::…` and they share
//! rt's private helpers.
//!
//! An error is an `XdmError`: a code, a message, and — for `fn:error`'s
//! own `$code` outside the standard errors namespace — the code's QName.
//! A catch clause's `errors=` tokens arrive RESOLVED by the engine's
//! compiler (namespace URI and local name, either one a wildcard), so a
//! match here is a comparison of expanded names, never of prefixes.

use super::*;
use crate::rt::coerce;
use crate::error::ERR_NS;

/// One resolved `errors=` NameTest (XSLT 3.0 §6.4): `ns` / `local`
/// `None` is `*` in that position; both `None` is the `*` token.
#[derive(Clone, Copy, Debug)]
pub struct CatchPattern {
    pub ns: Option<&'static str>,
    pub local: Option<&'static str>,
}

/// True when the raised error E is one a catch with PATTERNS handles.
pub fn catch_matches(e: &XdmError, patterns: &[CatchPattern]) -> bool {
    patterns.iter().any(|p| {
        p.ns.map_or(true, |ns| ns == e.namespace()) && p.local.map_or(true, |l| l == e.code)
    })
}

/// `$err:code` (XSLT 3.0 §6.4): the error's code as an xs:QName — the
/// standard errors namespace with the prefix `err` for a code the kernel
/// raised, `fn:error`'s own QName, prefix kept, otherwise.
pub fn error_code<'d>(e: &XdmError) -> Seq<'d> {
    let q = match &e.name {
        None => crate::tree::QName::new(Some(ERR_NS), Some("err"), &e.code),
        Some(q) => (**q).clone(),
    };
    vec![Item::Atomic(AtomicValue::QName(q))]
}

/// fn:error (F&O 3.1 §3.1.1) — always an error. No code, or an empty
/// one, is `err:FOER0000`; `$code` must otherwise be an xs:QName
/// (XPTY0004); `$description` is the message. `$value` rides on no error
/// here: `$err:value` is a door in the printer.
pub fn fn_error<'d>(code: Option<&[Item<'_>]>, description: Option<&[Item<'_>]>) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:error#2");
    let code = coerce::entry_opt(sig, 0, code, false)?;
    let description = coerce::entry_opt(sig, 1, description, false)?;
    fn_error_body(code.as_deref(), description.as_deref())
}

/// [`fn_error`]'s body: its arguments converted — the compiled tier's by [`fn_error`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_error_body<'d>(code: Option<&[Item<'_>]>, description: Option<&[Item<'_>]>) -> XdmResult<Seq<'d>> {
    let message = match description {
        Some(d) => d.iter().map(|i| i.string_value()).collect::<XdmResult<Vec<_>>>()?.join(" "),
        None => "fn:error() was called".to_string(),
    };
    let name = match code {
        None | Some([]) => crate::tree::QName::new(Some(ERR_NS), Some("err"), "FOER0000"),
        Some([Item::Atomic(AtomicValue::QName(q))]) => q.clone(),
        Some([_]) => return Err(XdmError::new("XPTY0004", "fn:error: $code is not an xs:QName")),
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:error: $code is a sequence of more than one item")),
    };
    Err(XdmError::named(name, message))
}
