//! The kernel raises W3C codes; the code space is the engine's declared
//! table, emitted into `xdm-generated`. A code the kernel spells that the
//! engine does not declare is a disagreement between the two
//! implementations, and this is where it shows.

use weft_xdm::{AtomicValue, Document, Item, Sequence};
use xdm_generated::spec_codes::{codes, spec_code, SPEC_CODES};

#[test]
fn every_code_the_kernel_raises_is_declared() {
    // FORG0006: effective boolean value of a two-atomic sequence.
    let two = Sequence::from_items(vec![
        Item::Atomic(AtomicValue::Integer(1.into())),
        Item::Atomic(AtomicValue::Integer(2.into())),
    ]);
    let e = two.effective_boolean_value().unwrap_err();
    assert!(spec_code(&e.code).is_some(), "{} is not a declared code", e.code);
    assert_eq!(e.code, codes::FORG0006);

    // FODC0002: a document that does not parse.
    let e = Document::parse("<a><b></a>").unwrap_err();
    assert!(spec_code(&e.code).is_some(), "{} is not a declared code", e.code);
    assert_eq!(e.code, codes::FODC0002);
}

#[test]
fn the_emitted_tables_are_well_formed() {
    use xdm_generated::function_table::{FUNCTION_TABLE, SIGNATURE_INDEX_BY_ID, VARIADIC_INDEX_BY_ID, CONVENTIONS_BY_ID};
    use xdm_generated::ir_vocabulary::{XPATH_IR_HEADS, XSLT_IR_HEADS, IrHead};
    assert!(SPEC_CODES.windows(2).all(|w| w[0].code < w[1].code), "codes sorted");
    assert_eq!(FUNCTION_TABLE.len(), SIGNATURE_INDEX_BY_ID.len());
    assert_eq!(FUNCTION_TABLE.len(), VARIADIC_INDEX_BY_ID.len());
    assert_eq!(FUNCTION_TABLE.len(), CONVENTIONS_BY_ID.len());
    assert!(IrHead::find(XPATH_IR_HEADS, "call").is_some());
    assert!(IrHead::find(XSLT_IR_HEADS, "tvt").is_some());
    for h in XPATH_IR_HEADS.iter().chain(XSLT_IR_HEADS) {
        if let Some(max) = h.max_operands {
            assert!(h.min_operands <= max, "{}", h.name);
        }
    }
}
