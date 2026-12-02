//! cl plan-0548 (decisions 906, 907): the update export at version 3 — a
//! row's `settings' carrying the revalidation mode its main module declares
//! none of (the default, skip, XQUF 3.0 §5.6), and each library module its
//! own `settings' (the stamps on its declarations) — read as the XQuery
//! form's version 4, as versions 1 and 2 are; the parity run states the
//! default where the export does, and compares a library's own settings
//! when its module carries them.

use weft_xpath_ir::export::Export;
use weft_xpath_ir::json::{self, Json};
use weft_xpath_ir::parse::parity::{module_defaults, xquery_members, xquery_rows, Outcome};

fn header(format: &str, version: u32) -> String {
    format!("{{\"format\":\"{format}\",\n\"version\":{version},\n\"subset\":\"xquf\",\n\"pul-format\":{{\"format\":\"xquf-pul\",\"version\":2}},\n\"corpus\":\"qt4tests-pin\",\n\"virtual-root\":\"file:///qt4tests/\",\n")
}

fn file(version: u32) -> String {
    format!("{}\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{{\"name\":\"a\",\"set\":\"upd/X\",\"expr\":\"1 eq 1\",\"xqueryx\":{{\"refused\":\"none\"}},\"expect\":{{\"kind\":\"true\"}}}}\n],\n\"pin-cells\":[\n]}}\n", header("xquf-cases", version))
}

#[test]
fn version_three_is_read_as_the_xquery_form() {
    for v in [1, 2, 3] {
        let export = Export::parse(&file(v)).unwrap_or_else(|e| panic!("version {v}: {e:?}"));
        assert_eq!(export.version, 4, "version {v}");
    }
}

fn doc(format: &str, version: u32) -> Json {
    json::parse(&format!("{{\"format\":\"{format}\",\"version\":{version},\"environments\":{{}}}}")).unwrap()
}

fn case(expr: &str) -> Json {
    Json::Obj(vec![("name".into(), Json::Str("a".into())), ("set".into(), Json::Str("upd/X".into())), ("expr".into(), Json::Str(expr.into()))])
}

fn settings(members: &[(String, Json)]) -> Option<String> {
    members.iter().find(|(k, _)| k == "settings").map(|(_, v)| v.to_text())
}

#[test]
fn the_default_is_stated_where_the_update_export_states_it() {
    assert_eq!(module_defaults(&doc("xquf-cases", 3)), &[("revalidation", "skip")]);
    assert!(module_defaults(&doc("xquf-cases", 2)).is_empty());
    assert!(module_defaults(&doc("qt3-xquery-cases", 4)).is_empty());
    let v3 = xquery_members(&doc("xquf-cases", 3), &case("1")).unwrap();
    assert_eq!(settings(&v3).as_deref(), Some(r#"{"revalidation":"skip"}"#));
    let v2 = xquery_members(&doc("xquf-cases", 2), &case("1")).unwrap();
    assert_eq!(settings(&v2), None);
    // a setting the module declares stays, the default after it
    let collation = "declare default collation 'http://www.w3.org/2005/xpath-functions/collation/codepoint'; 1";
    let s = settings(&xquery_members(&doc("xquf-cases", 3), &case(collation)).unwrap()).unwrap();
    assert!(s.starts_with(r#"{"default-collation":"#) && s.ends_with(r#","revalidation":"skip"}"#), "{s}");
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() { A[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// A row importing one library module, its `modules' member CL's as this
/// port writes it, the library's `settings' as SETTINGS says: kept, dropped
/// (an export from before cl plan-0548), or changed.
fn library_row(settings: &str) -> Outcome {
    let lib = "module namespace m = 'urn:m'; declare default collation 'http://www.w3.org/2005/xpath-functions/collation/codepoint'; declare function m:f() { 1 };";
    let expr = "import module namespace m = 'urn:m' at 'lib.xq'; m:f()";
    let ours = weft_xpath_ir::parse::parity::library_module_members_with_settings(lib, false, false);
    let Json::Obj(mut module) = ours.into_iter().find(|(k, _)| k == "module").unwrap().1 else { panic!("a module") };
    assert!(module.iter().any(|(k, _)| k == "settings"), "the library's own settings: {module:?}");
    match settings {
        "dropped" => module.retain(|(k, _)| k != "settings"),
        "changed" => {
            for (k, v) in module.iter_mut() {
                if k == "settings" {
                    *v = json::parse(r#"{"default-collation":"urn:other"}"#).unwrap();
                }
            }
        }
        _ => {}
    }
    let d = doc("qt3-xquery-cases", 4);
    let mut row = case(expr);
    let members = xquery_members(&d, &row).unwrap();
    if let Json::Obj(r) = &mut row {
        for (k, v) in members {
            if k != "xquf-category" {
                r.push((k, v));
            }
        }
        r.push((
            "modules".into(),
            Json::Arr(vec![Json::Obj(vec![
                ("uri".into(), Json::Str("urn:m".into())),
                ("file".into(), Json::Str("lib.xq".into())),
                ("module".into(), Json::Obj(module)),
            ])]),
        ));
    }
    let text = format!(
        "{{\"format\":\"qt3-xquery-cases\",\"version\":4,\"environments\":{{}},\"documents\":{{\"lib.xq\":{{\"base64\":\"{}\"}}}},\"cases\":[{}]}}",
        base64(lib.as_bytes()),
        row.to_text()
    );
    xquery_rows(&json::parse(&text).unwrap()).remove(0).outcome
}

#[test]
fn a_librarys_own_settings_are_compared_when_the_export_writes_them() {
    assert!(matches!(library_row("kept"), Outcome::Same), "{:?}", library_row("kept"));
    assert!(matches!(library_row("dropped"), Outcome::Same), "{:?}", library_row("dropped"));
    match library_row("changed") {
        Outcome::Differs(d) => assert!(d.contains("settings"), "{d}"),
        o => panic!("a changed library setting is a difference: {o:?}"),
    }
}
