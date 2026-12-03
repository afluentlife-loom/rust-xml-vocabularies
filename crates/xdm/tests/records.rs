//! A labeled record is matched as a record, not as a map by its kind (cl
//! plan-0234, David's decision 350): weft_xdm::rt::records. Until then
//! item_matches answered true for any map against fn:sort-key-record, so the
//! door converting fn:sort-by's `$keys as fn:sort-key-record*' could refuse
//! no map at all. No body in this port takes a record yet (fn:sort-by,
//! array:sort-by, fn:build-dateTime and fn:build-uri are not implemented),
//! so this is the rule's only witness; tools/green.sh runs it.
use weft_xdm::rt::coerce::{coerce_seq, item_matches};
use weft_xdm::rt::records::{record_fields, FN_NS, RECORD_FIELDS};
use weft_xdm::rt::{self, Item, XMap};
use weft_xdm::AtomicValue;
use xdm_generated::function_signatures_40::FUNCTION_SIGNATURES_40;
use xdm_generated::function_table::{ItemType, Occurrence, SequenceType};

fn record(local: &'static str) -> ItemType {
    ItemType::NamedRecord { namespace_uri: FN_NS, local_name: local }
}

fn map<'d>(entries: Vec<(&str, Vec<Item<'d>>)>) -> Item<'d> {
    rt::map_item(XMap::from_entries(entries.into_iter().map(|(k, v)| (AtomicValue::string(k), v)).collect()))
}

#[test]
fn a_sort_key_record_is_matched_field_by_field() {
    let t = record("sort-key-record");
    let key = rt::function_item(0, 1, None, Vec::new());
    // the record as declared: any subset of its three fields, each its type
    assert!(item_matches(&t, &map(vec![])));
    assert!(item_matches(&t, &map(vec![("key", key.clone()), ("order", rt::string("descending"))])));
    assert!(item_matches(&t, &map(vec![("collation", rt::string("http://www.w3.org/2005/xpath-functions/collation/codepoint")), ("order", vec![])])));
    // a key no field names; an order outside the enumeration; a key that is
    // no function; a collation of two strings
    assert!(!item_matches(&t, &map(vec![("keys", key.clone())])));
    assert!(!item_matches(&t, &map(vec![("order", rt::string("up"))])));
    assert!(!item_matches(&t, &map(vec![("key", rt::string("name"))])));
    assert!(!item_matches(&t, &map(vec![("collation", [rt::string("a"), rt::string("b")].concat())])));
    // and the door says so (spec:xpath-40#id-item-coercion-rules “Item Coercion Rules”; XPTY0004)
    let keys = SequenceType { item: t, occurrence: Occurrence::ZeroOrMore };
    assert!(coerce_seq(vec![map(vec![("order", rt::string("ascending"))])], &keys, 1, true).is_ok());
    assert_eq!(coerce_seq(vec![map(vec![("keys", key)])], &keys, 1, true).unwrap_err().code, "XPTY0004");
}

#[test]
fn a_record_the_port_does_not_carry_is_a_map_by_its_kind() {
    let t = record("schema-type-record");
    assert!(record_fields(FN_NS, "schema-type-record").is_none());
    assert!(item_matches(&t, &map(vec![("anything", rt::string("x"))])));
    assert!(!item_matches(&t, &rt::string("x")[0]));
}

/// The records carried are exactly those the export's 4.0 index uses as a
/// parameter type: a new one in a re-export fails here, an enquiry.
#[test]
fn the_carried_records_are_the_indexs_parameter_records() {
    let mut used: Vec<&str> = FUNCTION_SIGNATURES_40
        .iter()
        .flat_map(|(_, s)| s.params.iter())
        .filter_map(|p| match p.item {
            ItemType::NamedRecord { namespace_uri, local_name } if namespace_uri == FN_NS => Some(local_name),
            _ => None,
        })
        .collect();
    used.sort();
    used.dedup();
    let mut carried: Vec<&str> = RECORD_FIELDS.iter().map(|(r, _)| *r).collect();
    carried.sort();
    assert_eq!(carried, used);
}
