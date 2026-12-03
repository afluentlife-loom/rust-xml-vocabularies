//! Maps and arrays (XDM 3.1 §2.8.2-3; F&O 3.1 §17) — persistent values,
//! reference-counted, immutable. A child module of `rt`.
//!
//! A map keeps its entries in insertion order in a vector: the order is
//! what `map:keys` answers (the spec leaves it implementation-dependent).
//! Keys are compared by op:same-key (F&O 3.1 §17.1.1); a map past
//! [`INDEXED`] entries is searched through an index of its keys' classes
//! (cl plan-0615). The compiled tier's printer refuses the `:persists`
//! heads, so only the IR evaluator (crates/xpath-ir) builds these.

use super::*;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};

/// A map: entries in insertion order, keys distinct under same-key.
///
/// Past [`INDEXED`] entries a lookup searches only the entries of its
/// key's class (cl plan-0615, decision 1037: a linear search made XT-Speedo
/// map-wordmap4-1 5.27x CL). The index is built at the first such lookup
/// and kept beside the entries: an entry pushed onto `entries` directly is
/// taken in at the next lookup (the index covers a prefix of them), `put`
/// replaces an entry by one of its class, and `remove` takes the entry out
/// of the index, the later entries' positions moved down one — never the
/// keys hashed again (map-wordmap5-0 removes once per word and asks
/// map:contains of each new map).
#[derive(Clone, Default)]
pub struct XMap<'d> {
    pub entries: Vec<(AtomicValue, Seq<'d>)>,
    index: RefCell<Option<Index>>,
}

impl std::fmt::Debug for XMap<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("XMap").field("entries", &self.entries).finish()
    }
}

/// The fewest entries a map is indexed at: below, its search in order is
/// cheaper than a hash of the key.
pub const INDEXED: usize = 16;

/// No entry: the end of a class's chain.
const NONE: u32 = u32::MAX;

/// An index of a map's first `chain.len()` entries by their class's hash:
/// HEADS the last entry of each hash, CHAIN each entry's previous one —
/// 32 bits each, so the index is about a tenth of what its entries hold (a
/// map that fn:parse-json builds under a memory ceiling holds it too:
/// xpath-ffi's meter_0458).
#[derive(Clone, Debug, Default)]
struct Index {
    heads: std::collections::HashMap<u32, u32>,
    chain: Vec<u32>,
}

impl Index {
    /// The entries not yet indexed taken in, in order.
    fn cover(&mut self, entries: &[(AtomicValue, Seq<'_>)]) {
        for (i, (k, _)) in entries.iter().enumerate().skip(self.chain.len()) {
            self.chain.push(self.heads.insert(class_hash(k), i as u32).unwrap_or(NONE));
        }
    }

    /// The entry at P removed from the entries: out of its chain, and every
    /// later position one less.
    fn drop_at(&mut self, p: usize) {
        if p >= self.chain.len() {
            return;
        }
        let prev = self.chain.remove(p);
        let p = p as u32;
        let moved = |i: u32| match i {
            NONE => NONE,
            i if i == p => prev,
            i if i > p => i - 1,
            i => i,
        };
        for c in self.chain.iter_mut() {
            *c = moved(*c);
        }
        self.heads.retain(|_, h| {
            *h = moved(*h);
            *h != NONE
        });
    }
}

/// An array: its members, each a sequence.
pub type XArray<'d> = Vec<Seq<'d>>;

pub fn map_item<'d>(m: XMap<'d>) -> Item<'d> {
    Item::Map(Rc::new(m))
}

pub fn array_item<'d>(a: XArray<'d>) -> Item<'d> {
    Item::Array(Rc::new(a))
}

/// xs:string, xs:anyURI and xs:untypedAtomic: compared by codepoints under
/// op:same-key (F&O 3.1 §17.1.1; same-key-001).
fn is_string_like(a: &AtomicValue) -> bool {
    matches!(a, AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_))
}

/// A string-like key's text (its string value, [`is_string_like`]).
fn key_text(a: &AtomicValue) -> Option<&str> {
    match a {
        AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) | AtomicValue::AnyUri(s) => Some(s),
        _ => None,
    }
}

/// op:same-key (F&O 3.1 §17.1.1): numbers equal by value (NaN is the
/// same key as NaN), strings and untypedAtomic by codepoints, dates and
/// times equal only when both or neither carry a timezone, anything else
/// equal under `eq` — and false, never an error, where `eq` is undefined.
pub fn same_key(a: &AtomicValue, b: &AtomicValue) -> bool {
    crate::metered::compared();
    // two string-like keys by their text, borrowed (cl plan-0600: a key's
    // two copies and two strings per comparison were most of a word map's
    // build, XT-Speedo's map-wordmap1-1)
    if let (Some(x), Some(y)) = (key_text(a), key_text(b)) {
        return x == y;
    }
    let (a, b) = (a.clone().primitive(), b.clone().primitive());
    if is_numeric(&a) && is_numeric(&b) {
        let (x, y) = (number(&a), number(&b));
        if x.is_nan() || y.is_nan() {
            return x.is_nan() && y.is_nan();
        }
        if let (Some(p), Some(q)) = (exact(&a), exact(&b)) {
            return p == q;
        }
        // a double or float against a decimal: by the EXACT decimal value
        // of the binary number (map-put-023: 1.00000000001e0 and
        // 1.0000000000100000000001 are two keys)
        if [&a, &b].iter().any(|v| matches!(v, AtomicValue::Decimal(_) | AtomicValue::Integer(_))) {
            return exact_text(&a) == exact_text(&b);
        }
        return x == y;
    }
    if is_string_like(&a) && is_string_like(&b) {
        return a.string_value() == b.string_value();
    }
    let tz = |v: &AtomicValue| match v {
        AtomicValue::Date(d) | AtomicValue::Time(d) | AtomicValue::DateTime(d) => Some(d.tz.is_some()),
        // the Gregorian types too (F&O 3.1 §17.1.1 op:same-key: `both
        // have a timezone or neither does'; QT3 same-key-016..020)
        AtomicValue::G(_, d) => Some(d.tz.is_some()),
        _ => None,
    };
    if let (Some(p), Some(q)) = (tz(&a), tz(&b)) {
        if p != q {
            return false;
        }
    }
    compare_atomic(&a, &b, Cmp::Eq).unwrap_or(false)
}

/// A number's exact decimal expansion, trailing zeros trimmed.
fn exact_text(a: &AtomicValue) -> String {
    let s = match a {
        AtomicValue::Decimal(d) => {
            let s = d.to_canonical_string();
            if s.contains('.') { s } else { format!("{s}.0") }
        }
        AtomicValue::Integer(i) => format!("{i}.0"),
        other => format!("{:.1100}", number(other)),
    };
    let s = s.trim_end_matches('0');
    s.trim_end_matches('.').to_string()
}

/// An integer or decimal as (unscaled, scale) at its minimal scale.
fn exact(a: &AtomicValue) -> Option<(Int, u32)> {
    let d = match a {
        AtomicValue::Integer(i) => return Some((i.clone(), 0)),
        AtomicValue::Decimal(d) => d.clone().normalized(),
        _ => return None,
    };
    Some((d.unscaled, d.scale))
}

/// A key's class under op:same-key: two keys that are the same key have
/// the same class (numbers by value — an integral one by its integer, any
/// other by its double, which a same-key decimal shares; strings and
/// untypedAtomic by their text; every duration one class, since `eq'
/// compares xs:duration, xs:dayTimeDuration and xs:yearMonthDuration
/// alike, F&O 3.1 §8.2: PT0S and P0M are one key — cl plan-0615; anything
/// else by its type); keys of a class are told apart by [`same_key`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum KeyClass {
    Int(i64),
    Bits(u64),
    NaN,
    Text(String),
    Other(&'static str),
}

/// [`KeyClass`] borrowed: a lookup's class without a copy of its key.
#[derive(Hash)]
enum ClassOf<'a> {
    Int(i64),
    Bits(u64),
    NaN,
    Text(&'a str),
    Other(&'static str),
}

fn class_of(a: &AtomicValue) -> ClassOf<'_> {
    match a {
        AtomicValue::Integer(_) | AtomicValue::DerivedInteger(..) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_) => {
            let x = number(a);
            if x.is_nan() {
                ClassOf::NaN
            } else if x.is_finite() && x.fract() == 0.0 && x.abs() < 9.0e15 {
                ClassOf::Int(x as i64)
            } else {
                ClassOf::Bits(x.to_bits())
            }
        }
        AtomicValue::Duration(_) => ClassOf::Other("xs:duration"),
        _ => match key_text(a) {
            Some(t) => ClassOf::Text(t),
            None => ClassOf::Other(a.type_name()),
        },
    }
}

pub fn key_class(a: &AtomicValue) -> KeyClass {
    match class_of(a) {
        ClassOf::Int(i) => KeyClass::Int(i),
        ClassOf::Bits(b) => KeyClass::Bits(b),
        ClassOf::NaN => KeyClass::NaN,
        ClassOf::Text(t) => KeyClass::Text(t.to_string()),
        ClassOf::Other(t) => KeyClass::Other(t),
    }
}

/// A key's class hashed to 32 bits, the same on every target and run
/// (std's DefaultHasher::new is SipHash under fixed keys); two classes that
/// share a hash are told apart by [`same_key`].
fn class_hash(a: &AtomicValue) -> u32 {
    crate::metered::compared();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    class_of(a).hash(&mut h);
    let h = h.finish();
    (h ^ (h >> 32)) as u32
}

/// What an indexed map's index holds an entry, about: its chain's 4 bytes
/// and its share of the hash table's 8-byte slots at its load.
pub const INDEX_ENTRY: usize = 16;

impl<'d> XMap<'d> {
    /// What a copy of this map's index holds, about (0 below [`INDEXED`]
    /// entries, where none is built): the bytes a copy asks the memory
    /// ceiling for beside its entries.
    pub fn index_bytes(&self) -> usize {
        if self.entries.len() < INDEXED { 0 } else { self.entries.len() * INDEX_ENTRY }
    }

    /// A map of ENTRIES, keys distinct under same-key.
    pub fn from_entries(entries: Vec<(AtomicValue, Seq<'d>)>) -> Self {
        XMap { entries, index: RefCell::new(None) }
    }

    /// The position of KEY's entry: in order below [`INDEXED`] entries,
    /// else among the entries of its class (the first, as the search in
    /// order finds it).
    fn position(&self, key: &AtomicValue) -> Option<usize> {
        if self.entries.len() < INDEXED || self.entries.len() >= NONE as usize {
            return self.entries.iter().position(|(k, _)| same_key(k, key));
        }
        let mut index = self.index.borrow_mut();
        let index = index.get_or_insert_with(Index::default);
        if index.chain.len() > self.entries.len() {
            *index = Index::default();
        }
        index.cover(&self.entries);
        let mut at = index.heads.get(&class_hash(key)).copied().unwrap_or(NONE);
        let mut found = None;
        while at != NONE {
            if same_key(&self.entries[at as usize].0, key) {
                found = Some(at as usize);
            }
            at = index.chain[at as usize];
        }
        found
    }

    pub fn get(&self, key: &AtomicValue) -> Option<&Seq<'d>> {
        self.position(key).map(|i| &self.entries[i].1)
    }

    /// The map with KEY bound to VALUE, replacing any same key (whose
    /// position it takes: a key of the same class, so the index holds).
    pub fn put(&mut self, key: AtomicValue, value: Seq<'d>) {
        match self.position(&key) {
            Some(i) => self.entries[i] = (key, value),
            None => self.entries.push((key, value)),
        }
    }

    pub fn remove(&mut self, key: &AtomicValue) {
        while let Some(p) = self.position(key) {
            self.entries.remove(p);
            if let Some(index) = self.index.get_mut() {
                index.drop_at(p);
            }
        }
    }
}

/// One map or array argument, or XPTY0004.
pub fn map_arg<'a, 'd>(seq: &'a [Item<'d>], what: &str) -> XdmResult<&'a XMap<'d>> {
    match seq {
        [Item::Map(m)] => Ok(m),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: the argument is not one map"))),
    }
}

pub fn array_arg<'a, 'd>(seq: &'a [Item<'d>], what: &str) -> XdmResult<&'a XArray<'d>> {
    match seq {
        [Item::Array(a)] => Ok(a),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: the argument is not one array"))),
    }
}

/// One atomic key, or XPTY0004.
pub fn key_arg(seq: &[Item<'_>], what: &str) -> XdmResult<AtomicValue> {
    match seq {
        [one] => one.atomize(),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: the key is not one atomic value"))),
    }
}

/// An array position (1-based) inside SIZE, or FOAY0001.
pub fn array_index(seq: &[Item<'_>], size: usize, what: &str) -> XdmResult<usize> {
    let i = match seq {
        [one] => match one.atomize()?.primitive() {
            AtomicValue::Integer(i) => i,
            other => return Err(XdmError::new("XPTY0004", format!("{what}: an {} position is not an xs:integer", other.type_name()))),
        },
        _ => return Err(XdmError::new("XPTY0004", format!("{what}: the position is not one xs:integer"))),
    };
    match i.to_i64() {
        Some(p) if p >= 1 && p as u64 <= size as u64 => Ok(p as usize - 1),
        _ => Err(XdmError::new("FOAY0001", format!("{what}: position {i} is outside an array of size {size}"))),
    }
}

/// map:merge's duplicates option (F&O 3.1 §17.1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duplicates {
    Reject,
    UseFirst,
    UseLast,
    UseAny,
    Combine,
}

/// map:merge: the maps' entries in order, a key seen twice resolved by
/// DUPLICATES (FOJS0003 under reject).
pub fn map_merge<'d>(maps: &[Item<'d>], duplicates: Duplicates) -> XdmResult<Item<'d>> {
    let mut out = XMap::default();
    // entries by key class: a merge of n maps is n lookups, not n^2
    // comparisons (map-keys-014 merges 500,000)
    let mut index: std::collections::HashMap<KeyClass, Vec<usize>> = std::collections::HashMap::new();
    for m in maps {
        let Item::Map(m) = m else {
            return Err(XdmError::new("XPTY0004", "map:merge: an item is not a map"));
        };
        for (k, v) in &m.entries {
            let class = key_class(k);
            let slot = index.get(&class).and_then(|is| is.iter().copied().find(|i| same_key(&out.entries[*i].0, k)));
            match slot.map(|i| &mut out.entries[i]) {
                None => {
                    index.entry(class).or_default().push(out.entries.len());
                    out.entries.push((k.clone(), v.clone()))
                }
                Some(e) => match duplicates {
                    Duplicates::Reject => return Err(XdmError::new("FOJS0003", format!("map:merge: duplicate key {}", k.string_value()))),
                    Duplicates::UseFirst | Duplicates::UseAny => {}
                    // the last entry, its key included (map-merge-011:
                    // 3, 3.0e0 and xs:float('3.0') merge to the float key)
                    Duplicates::UseLast => *e = (k.clone(), v.clone()),
                    Duplicates::Combine => e.1.extend(v.iter().cloned()),
                },
            }
        }
    }
    Ok(map_item(out))
}

/// array:flatten (F&O 3.1 §17.3.18): members spliced, recursively.
pub fn flatten_into<'d>(seq: &[Item<'d>], out: &mut Seq<'d>) {
    for i in seq {
        match i {
            Item::Array(a) => {
                for m in a.iter() {
                    flatten_into(m, out);
                }
            }
            other => out.push(other.clone()),
        }
    }
}
