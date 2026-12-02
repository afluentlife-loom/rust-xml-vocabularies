//! cl plan-0491 (cl plan-0496, decision 808): the update export at version
//! 2 — every row with `xqueryx', a row with steps with `steps-xqueryx' —
//! is read as the XQuery form's version 4, as version 1 is (cl plan-0490).
//! Until then Export::parse admitted it as version 2, the XPath form's
//! number, though its rows are XQuery rows; the runner, which reads no
//! version, judged them all the same (cl plan-0491 S1 K1).

use weft_xpath_ir::export::Export;

fn file(version: u32) -> String {
    format!("{{\"format\":\"xquf-cases\",\n\"version\":{version},\n\"subset\":\"xquf\",\n\"pul-format\":{{\"format\":\"xquf-pul\",\"version\":2}},\n\"corpus\":\"qt4tests-pin\",\n\"virtual-root\":\"file:///qt4tests/\",\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{{\"name\":\"a\",\"set\":\"upd/X\",\"expr\":\"1 eq 1\",\"xqueryx\":{{\"refused\":\"none\"}},\"expect\":{{\"kind\":\"true\"}}}}\n],\n\"pin-cells\":[\n]}}\n")
}

#[test]
fn version_two_is_read_as_the_xquery_form() {
    for v in [1, 2] {
        let export = Export::parse(&file(v)).unwrap_or_else(|e| panic!("version {v}: {e:?}"));
        assert_eq!(export.version, 4, "version {v}");
    }
    // another format at version 2 is the XPath form's version 2, as before
    let other = Export::parse(&file(2).replacen("xquf-cases", "qt3-ir-cases", 1)).expect("a version-2 XPath export");
    assert_eq!(other.version, 2);
}
