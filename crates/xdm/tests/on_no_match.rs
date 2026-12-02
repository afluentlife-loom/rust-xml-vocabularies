//! `xsl:mode on-no-match` (XSLT 3.0 §6.6): what a mode does with an item
//! no template matched. Every expectation is the ENGINE's output for
//! `<xsl:mode name="m" on-no-match="…"/>` with `apply-templates select="r"
//! mode="m"` over `<r><a k="1">t<b>u</b></a></r>` and no template in that
//! mode, measured 2026-09-18:
//!
//! | on-no-match     | engine                        |
//! |-----------------|-------------------------------|
//! | deep-copy       | `<r><a k="1">t<b>u</b></a></r>`|
//! | shallow-copy    | `<r><a k="1">t<b>u</b></a></r>`|
//! | deep-skip       | (nothing)                     |
//! | shallow-skip    | (nothing)                     |
//! | text-only-copy  | `tu`                          |
//! | fail            | XTDE0555                      |
//!
//! No compiled suite case exercises a non-default policy — the ratchet's
//! falsification (every policy printed as Default) stayed green — so the
//! six are held here.

use weft_xdm::builder::Builder;
use weft_xdm::rt::{self, Focus, Item, OnNoMatch, Seq};
use weft_xdm::serialize::{Method, serialize_xml, SerializationParams};
use weft_xdm::Document;

/// Apply POLICY to `<r>`, recursing in the same policy as a mode does, and
/// serialize what reaches the builder.
fn run(policy: OnNoMatch) -> Result<String, String> {
    let doc = Document::parse("<r><a k=\"1\">t<b>u</b></a></r>").unwrap();
    let r = doc.root_ref().children().next().expect("the document element");
    let mut out = Builder::new();
    fn apply<'d>(seq: &[Item<'d>], out: &mut Builder, policy: OnNoMatch) -> weft_xdm::XdmResult<()> {
        let size = seq.len();
        for (i, item) in seq.iter().enumerate() {
            let focus = Focus { item: Some(item.clone()), position: i + 1, size };
            rt::builtin_rule(&focus, out, policy, |s: &[Item<'d>], o: &mut Builder| apply(s, o, policy))?;
        }
        Ok(())
    }
    let seq: Seq<'_> = vec![Item::Node(r)];
    match apply(&seq, &mut out, policy) {
        Ok(()) => {
            let result = out.finish();
            let params = SerializationParams { omit_xml_declaration: true, indent: false, method: Method::Xml, ..SerializationParams::default() };
            Ok(serialize_xml(&result.root(), &params))
        }
        Err(e) => Err(e.code),
    }
}

#[test]
fn each_policy_answers_as_the_engine_does() {
    assert_eq!(run(OnNoMatch::DeepCopy).unwrap(), "<r><a k=\"1\">t<b>u</b></a></r>");
    assert_eq!(run(OnNoMatch::ShallowCopy).unwrap(), "<r><a k=\"1\">t<b>u</b></a></r>");
    assert_eq!(run(OnNoMatch::DeepSkip).unwrap(), "");
    assert_eq!(run(OnNoMatch::ShallowSkip).unwrap(), "");
    assert_eq!(run(OnNoMatch::TextOnlyCopy).unwrap(), "tu");
    assert_eq!(run(OnNoMatch::Fail).unwrap_err(), "XTDE0555");
    // The XSLT 2.0 built-ins, which is what an undeclared mode does: the
    // same text-only walk.
    assert_eq!(run(OnNoMatch::Default).unwrap(), "tu");
}
