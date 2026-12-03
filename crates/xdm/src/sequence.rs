//! Sequences of items.
//!
//! A `Sequence` is a `Vec<Item>` for now: the first stylesheets
//! materialize, and the lazy carrier the Lisp engine confines behind
//! one door (`eval-for-take`) becomes a fused loop in the compiled tier
//! rather than a type here.

use crate::error::{XdmError, XdmResult};
use crate::value::{AtomicValue, Item};

#[derive(Clone, Debug, Default)]
pub struct Sequence(pub Vec<Item>);

impl Sequence {
    pub fn empty() -> Self {
        Sequence(Vec::new())
    }

    pub fn singleton(item: Item) -> Self {
        Sequence(vec![item])
    }

    pub fn from_items(items: Vec<Item>) -> Self {
        Sequence(items)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Item> {
        self.0.iter()
    }

    pub fn push(&mut self, item: Item) {
        self.0.push(item)
    }

    pub fn extend(&mut self, other: Sequence) {
        self.0.extend(other.0)
    }

    /// The effective boolean value, XPath 3.1 §2.4.3: an empty sequence
    /// is false; a sequence whose first item is a node is true; a
    /// singleton boolean is itself, a singleton string or untypedAtomic
    /// is true when non-empty, a singleton number is true unless zero
    /// or NaN; anything else is FORG0006.
    pub fn effective_boolean_value(&self) -> XdmResult<bool> {
        match self.0.as_slice() {
            [] => Ok(false),
            [Item::Node(_), ..] => Ok(true),
            [Item::Atomic(a)] => Ok(match a {
                AtomicValue::Boolean(b) => *b,
                AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) => !s.is_empty(),
                AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _) => !i.is_zero(),
                AtomicValue::Decimal(d) => !d.is_zero(),
                AtomicValue::Double(x) => !(x.is_nan() || *x == 0.0),
                AtomicValue::Float(x) => !(x.is_nan() || *x == 0.0),
                // No effective boolean value (XPath 3.1 §2.4.3).
                AtomicValue::AnyUri(s) => !s.is_empty(),
                AtomicValue::Date(_) | AtomicValue::Time(_) | AtomicValue::DateTime(_) | AtomicValue::QName(_) | AtomicValue::Duration(_)
                | AtomicValue::HexBinary(_) | AtomicValue::Base64Binary(_) | AtomicValue::G(..) => {
                    return Err(XdmError::new("FORG0006", "effective boolean value of a date, time or QName"))
                }
            }),
            _ => Err(XdmError::new(
                "FORG0006",
                "effective boolean value of a sequence of more than one atomic value",
            )),
        }
    }

    /// The items' string values joined with SEP.
    pub fn string_join(&self, sep: &str) -> String {
        self.0
            .iter()
            .map(|i| i.string_value())
            .collect::<Vec<_>>()
            .join(sep)
    }
}

impl From<Item> for Sequence {
    fn from(item: Item) -> Self {
        Sequence::singleton(item)
    }
}

impl From<AtomicValue> for Sequence {
    fn from(v: AtomicValue) -> Self {
        Sequence::singleton(Item::Atomic(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ebv_rules() {
        assert_eq!(Sequence::empty().effective_boolean_value(), Ok(false));
        assert_eq!(Sequence::from(AtomicValue::Boolean(true)).effective_boolean_value(), Ok(true));
        assert_eq!(Sequence::from(AtomicValue::string("")).effective_boolean_value(), Ok(false));
        assert_eq!(Sequence::from(AtomicValue::string("x")).effective_boolean_value(), Ok(true));
        assert_eq!(Sequence::from(AtomicValue::Integer(0.into())).effective_boolean_value(), Ok(false));
        assert_eq!(Sequence::from(AtomicValue::Double(f64::NAN)).effective_boolean_value(), Ok(false));
        let two = Sequence::from_items(vec![
            Item::Atomic(AtomicValue::Integer(1.into())),
            Item::Atomic(AtomicValue::Integer(2.into())),
        ]);
        assert_eq!(two.effective_boolean_value().unwrap_err().code, "FORG0006");
    }
}
