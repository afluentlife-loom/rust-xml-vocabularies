//! The option parameter conventions (F&O 3.1 §1.5), shared by the
//! functions that take an options map (plan-0039 S2): fn:load-xquery-module
//! and fn:transform. `The value of the option is converted to the required
//! type using the function conversion rules'; one that does not convert
//! is a type error, XPTY0004; an option the function's table does not name
//! is ignored (`implementation-defined options may be recognized; other
//! options are ignored').

use crate::ctx::{coerce, Dyn};
use crate::types::{ItemT, Occ, SeqType};
use std::rc::Rc;
use xdm::rt::{Item, Seq, XMap};
use xdm::{AtomicValue, XdmError, XdmResult};

/// An options map read against a table of (option name, required type).
pub struct Options<'d> {
    map: Option<Rc<XMap<'d>>>,
    table: &'static [(&'static str, fn() -> SeqType)],
    function: &'static str,
}

impl<'d> Options<'d> {
    /// OPTIONS, the function's argument: absent, or one map (XPTY0004
    /// otherwise, with FUNCTION's name in the message).
    pub fn of(function: &'static str, options: Option<&[Item<'d>]>, table: &'static [(&'static str, fn() -> SeqType)]) -> XdmResult<Options<'d>> {
        let map = match options {
            None => None,
            Some([Item::Map(m)]) => Some(Rc::clone(m)),
            Some(_) => return Err(XdmError::new("XPTY0004", format!("{function}: the options are not one map"))),
        };
        Ok(Options { map, table, function })
    }

    /// Is NAME given?
    pub fn has(&self, name: &str) -> bool {
        self.map.as_ref().is_some_and(|m| m.get(&AtomicValue::string(name)).is_some())
    }

    /// NAME's value converted to its required type (the table's), None when
    /// it is not given; XPTY0004 when it does not convert.
    pub fn get(&self, name: &str, d: &Dyn<'d>) -> XdmResult<Option<Seq<'d>>> {
        let Some(v) = self.map.as_ref().and_then(|m| m.get(&AtomicValue::string(name)).cloned()) else { return Ok(None) };
        let Some((_, t)) = self.table.iter().find(|(n, _)| *n == name) else { return Ok(Some(v)) };
        coerce(v, &t(), name, d).map(Some).map_err(|e| XdmError::new("XPTY0004", format!("{}: the option {name}: {}", self.function, e.message)))
    }

    /// Every option of the table that is given, converted, in the table's
    /// order: the conventions' type errors raised before any option is
    /// acted on.
    pub fn check_all(&self, d: &Dyn<'d>) -> XdmResult<()> {
        for (n, _) in self.table {
            self.get(n, d)?;
        }
        Ok(())
    }

    /// The map's own entries, for an option the table types as a map.
    pub fn map(&self) -> Option<&XMap<'d>> {
        self.map.as_deref()
    }
}

/// A SequenceType for a table: an xs: atomic type LOCAL with OCC.
pub fn atomic(local: &'static str, occ: Occ) -> SeqType {
    SeqType { item: Some(ItemT::Atomic(local)), occ }
}

/// `map(K, item()*)` with an xs: atomic key type, once.
pub fn map_of(key: &'static str) -> SeqType {
    SeqType { item: Some(ItemT::Map(Some(Box::new((ItemT::Atomic(key), SeqType::any()))))), occ: Occ::One }
}

/// `item()?`.
pub fn item_opt() -> SeqType {
    SeqType { item: Some(ItemT::AnyItem), occ: Occ::Opt }
}
