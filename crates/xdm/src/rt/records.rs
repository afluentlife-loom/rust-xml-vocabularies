//! F&O 4.0's built-in labeled record types (Appendix C) as the call door
//! meets them (cl plan-0234, David's decision 350): a map matches a record
//! type when every key is a declared field's name and every field's value —
//! the empty sequence for an absent one — is an instance of the field's
//! declared type (spec:xpath-40#id-record-test “Record Types”: "A map containing an entry whose key
//! is not the name of a declared field cannot be coerced to the record type";
//! "a field that is absent from the map supplied on construction is filled
//! with the empty sequence"). Until then a labeled record matched any map by
//! its kind. A function field is held to its declared function type, which
//! the kernel matches by kind (a function item), as it matches any typed
//! function.
//!
//! The rows are the records the export's 4.0 index uses as PARAMETER types,
//! the only ones a call's door converts to (tests/records.rs holds the list
//! to the index): fn:sort-key-record and fn:array-sort-key-record (fn:sort-by,
//! array:sort-by), fn:dateTime-record (fn:build-dateTime) and
//! fn:uri-structure-record (fn:build-uri), each field's type as the F&O 4.0
//! draft's section declares it (the cl engine's *DERIVED-FN-RECORDS-40*, read
//! from the same draft). A record named here and not carried keeps the
//! map-by-kind reading.

use xdm_generated::function_table::{ItemType, Occurrence, SequenceType};

const fn st(item: ItemType, occurrence: Occurrence) -> SequenceType {
    SequenceType { item, occurrence }
}

const STRING_OPT: SequenceType = st(ItemType::Atomic("string"), Occurrence::Optional);
const INTEGER_OPT: SequenceType = st(ItemType::Atomic("integer"), Occurrence::Optional);
const BOOLEAN_OPT: SequenceType = st(ItemType::Atomic("boolean"), Occurrence::Optional);
const ORDER: SequenceType = st(ItemType::Enum(&["ascending", "descending"]), Occurrence::Optional);
const ATOMIC_STAR: SequenceType = st(ItemType::Atomic("anyAtomicType"), Occurrence::ZeroOrMore);

/// The fn: namespace's built-in records the door meets: (local name, its
/// fields in the draft's order, each (name, declared type)).
pub const RECORD_FIELDS: &[(&str, &[(&str, SequenceType)])] = &[
    (
        "sort-key-record",
        &[
            ("key", st(ItemType::FunctionTyped { params: &[st(ItemType::AnyItem, Occurrence::One)], result: &ATOMIC_STAR }, Occurrence::Optional)),
            ("collation", STRING_OPT),
            ("order", ORDER),
        ],
    ),
    (
        "array-sort-key-record",
        &[
            ("key", st(ItemType::FunctionTyped { params: &[st(ItemType::AnyItem, Occurrence::ZeroOrMore)], result: &ATOMIC_STAR }, Occurrence::Optional)),
            ("collation", STRING_OPT),
            ("order", ORDER),
        ],
    ),
    (
        "dateTime-record",
        &[
            ("year", INTEGER_OPT),
            ("month", INTEGER_OPT),
            ("day", INTEGER_OPT),
            ("hours", INTEGER_OPT),
            ("minutes", INTEGER_OPT),
            ("seconds", st(ItemType::Atomic("decimal"), Occurrence::Optional)),
            ("timezone", st(ItemType::Atomic("dayTimeDuration"), Occurrence::Optional)),
        ],
    ),
    (
        "uri-structure-record",
        &[
            ("uri", STRING_OPT),
            ("scheme", STRING_OPT),
            ("absolute", BOOLEAN_OPT),
            ("hierarchical", BOOLEAN_OPT),
            ("authority", STRING_OPT),
            ("userinfo", STRING_OPT),
            ("host", STRING_OPT),
            ("port", INTEGER_OPT),
            ("path", STRING_OPT),
            ("query", STRING_OPT),
            ("fragment", STRING_OPT),
            ("path-segments", st(ItemType::Atomic("string"), Occurrence::ZeroOrMore)),
            ("query-parameters", st(ItemType::MapTyped { key: "string", value: &st(ItemType::Atomic("string"), Occurrence::ZeroOrMore) }, Occurrence::Optional)),
            ("filepath", STRING_OPT),
        ],
    ),
];

/// The F&O function namespace, the built-in records' (Appendix C: "These
/// definitions are all in the standard function namespace").
pub const FN_NS: &str = "http://www.w3.org/2005/xpath-functions";

/// The fields of the built-in record NAMESPACE:LOCAL, if carried.
pub fn record_fields(namespace: &str, local: &str) -> Option<&'static [(&'static str, SequenceType)]> {
    (namespace == FN_NS).then(|| RECORD_FIELDS.iter().find(|(r, _)| *r == local).map(|(_, f)| *f)).flatten()
}

/// Does the map M match the record whose FIELDS these are: every key a
/// field's name (an xs:string, xs:anyURI or xs:untypedAtomic), every
/// field's value, absent the empty sequence, an instance of its type?
pub fn map_matches_record(m: &super::XMap<'_>, fields: &[(&str, SequenceType)]) -> bool {
    use super::coerce::atomic_instance;
    let key_name = |k: &crate::AtomicValue| {
        let textual = atomic_instance(k, "string") || atomic_instance(k, "anyURI") || atomic_instance(k, "untypedAtomic");
        textual.then(|| super::Item::Atomic(k.clone()).string_value().ok()).flatten()
    };
    let names: Option<Vec<String>> = m.entries.iter().map(|(k, _)| key_name(k)).collect();
    let Some(names) = names else { return false };
    if !names.iter().all(|n| fields.iter().any(|(f, _)| f == n)) {
        return false;
    }
    fields.iter().all(|(f, t)| {
        let value: &[super::Item<'_>] = names.iter().position(|n| n == f).map_or(&[], |i| &m.entries[i].1);
        super::coerce::occurrence_admits(t.occurrence, value.len()) && value.iter().all(|i| super::coerce::item_matches(&t.item, i))
    })
}
