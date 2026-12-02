//! Errors as codes.
//!
//! Every W3C error the engine can raise is a CODE (`FORG0006`,
//! `XPTY0004`, …) with a message; the parent's `+spec-error-codes+`
//! declares the full set and `xdm-generated` will carry it. Here an
//! error is a value, not a panic: the compiled tier's error ABI is
//! "total arrows into a sum with codes as values", which is also the
//! shape the Lisp engine's conformance work already converged on.

use std::fmt;

/// A W3C error code and its message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XdmError {
    /// The code as the spec spells it, e.g. `"FORG0006"` — the LOCAL
    /// part of the code's QName.
    pub code: String,
    pub message: String,
    /// The code's full QName when it is NOT in the standard errors
    /// namespace `http://www.w3.org/2005/xqt-errors` — `fn:error`'s own
    /// `$code`, with the prefix it was written with. `None` for every
    /// code the kernel raises itself.
    pub name: Option<Box<crate::tree::QName>>,
}

/// The standard errors namespace (XPath 3.1 §2.3.2), `err:`.
pub const ERR_NS: &str = "http://www.w3.org/2005/xqt-errors";

impl XdmError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        XdmError {
            code: code.to_string(),
            message: message.into(),
            name: None,
        }
    }

    /// An error whose code is the QName NAME (`fn:error`). A name in the
    /// standard errors namespace is stored as a plain code, so it is the
    /// same error a kernel raise would make.
    pub fn named(name: crate::tree::QName, message: impl Into<String>) -> Self {
        let code = name.local.to_string();
        let name = if name.namespace.as_deref() == Some(ERR_NS) { None } else { Some(Box::new(name)) };
        XdmError { code, message: message.into(), name }
    }

    /// The code's namespace URI ("" for none).
    pub fn namespace(&self) -> &str {
        match &self.name {
            None => ERR_NS,
            Some(q) => q.namespace.as_deref().unwrap_or(""),
        }
    }
}

impl fmt::Display for XdmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for XdmError {}

pub type XdmResult<T> = Result<T, XdmError>;
