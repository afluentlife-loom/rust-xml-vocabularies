//! cl plan-0536 (decisions 933, 946 and 971; cl plan-0548 R3, cl plan-0563
//! R2, cl plan-0568 R2): the export versions this reader knows and the two
//! additive marks the CL exports carry. E1: an xquf-cases version-4 header
//! (decision 946: `scraped'); E2: an xquf-cases version this reader does not
//! know; E3: a qt3-xquery-cases version-5 header (decision 971: `fallback');
//! E4: a pul-format xquf-pul version this reader does not know; E6: the
//! parity of a row whose IR is a static error the CL reader wrote naming no
//! code (`"fallback":true', its `a' the tool's fallback) where this reader
//! refuses the text by another code; E7: the parity of a row one of whose
//! library modules CL's reader refused naming no code (module-URIs-4's
//! shape, with a file) where this reader refuses it too. Each with its
//! unmarked control. The XQuery runner reads every row's text with this
//! port's own reader, so CL's IR, and the mark on it, reach the parity
//! alone.
//! EXPORTS_0536_CELLS set prints them (the record's measurements).

use weft_xpath_ir::export::Export;
use weft_xpath_ir::json::Json;

/// An update export whose header says VERSION and pul-format PUL.
fn xquf(version: u32, pul: u32) -> String {
    format!("{{\"format\":\"xquf-cases\",\n\"version\":{version},\n\"subset\":\"xquf\",\n\"pul-format\":{{\"format\":\"xquf-pul\",\"version\":{pul}}},\n\"corpus\":\"qt4tests-pin\",\n\"virtual-root\":\"file:///qt4tests/\",\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{{\"name\":\"a\",\"set\":\"upd/X\",\"expr\":\"1 eq 1\",\"xqueryx\":{{\"refused\":\"none\"}},\"expect\":{{\"kind\":\"true\"}}}}\n],\n\"pin-cells\":[\n]}}\n")
}

/// An XQuery export at VERSION of one row whose IR is IR and whose
/// expectation is EXPECT, as EXPORT-XQUERY-CASES writes one.
fn xquery(version: u32, ir: Json, expect: Json) -> String {
    let row = Json::Obj(vec![
        ("name".into(), Json::Str("plan-0536-row".into())),
        ("set".into(), Json::Str("plan-0536".into())),
        ("expr".into(), Json::Str("(".into())),
        ("env".into(), Json::Null),
        ("base".into(), Json::Str("file:///qt3tests/plan-0536.xml".into())),
        ("xpath10".into(), Json::Bool(false)),
        ("default-collation".into(), Json::Null),
        ("ir".into(), ir),
        ("expect".into(), expect),
    ]);
    let mut text = String::new();
    row.write(&mut text);
    format!("{{\"format\":\"qt3-xquery-cases\",\n\"version\":{version},\n\"subset\":\"xquery\",\n\"corpus\":\"qt3tests-pin\",\n\"virtual-root\":\"file:///qt3tests/\",\n\"grammars\":[\"xquery-grammar-31.json\",\"xquery-grammar-40.json\"],\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{text}\n]}}\n")
}

fn read(text: &str) -> String {
    match Export::parse(text) {
        Ok(e) => format!("read as version {}", e.version),
        Err(e) => format!("refused {e:?}"),
    }
}

/// A static error the CL reader wrote, FALLBACK marking its code as the
/// tool's fallback.
fn static_error(code: &str, fallback: bool) -> Json {
    let mut m = vec![("h".into(), Json::Str("static-error".into())), ("a".into(), Json::Arr(vec![Json::Str(code.into())]))];
    if fallback {
        m.push(("fallback".into(), Json::Bool(true)));
    }
    Json::Obj(m)
}

/// The parity of ROW (the only row of an XQuery export at version 5) with
/// DOCUMENTS (path, text).
fn parity(row: Json, documents: &[(&str, &str)]) -> String {
    let docs = Json::Obj(documents.iter().map(|(p, t)| (p.to_string(), Json::Obj(vec![("base64".into(), Json::Str(base64(t.as_bytes())))]))).collect());
    let doc = Json::Obj(vec![
        ("format".into(), Json::Str("qt3-xquery-cases".into())),
        ("version".into(), Json::Num("5".into())),
        ("documents".into(), docs),
        ("environments".into(), Json::Obj(Vec::new())),
        ("cases".into(), Json::Arr(vec![row])),
    ]);
    let rows = weft_xpath_ir::parse::parity::xquery_rows(&doc);
    format!("{:?}", rows[0].outcome)
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            out.push(if k <= c.len() { A[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn row(members: Vec<(&str, Json)>) -> Json {
    Json::Obj(members.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// E6: the text `(' (this reader's static error XPST0003) against CL's
/// static error naming CODE, FALLBACK marking it.
fn e6(fallback: bool) -> String {
    parity(
        row(vec![("name", Json::Str("e6".into())), ("set", Json::Str("plan-0536".into())), ("expr", Json::Str("(".into())), ("ir", static_error("file-does-not-exist", fallback))]),
        &[],
    )
}

/// E7: a main module importing a library this reader refuses (its text
/// unterminated), CL's `modules' entry refused naming CODE, FALLBACK
/// marking it; the row's other members this reader's own, so the modules
/// alone are compared.
fn e7(fallback: bool) -> String {
    let expr = "import module namespace m = 'urn:plan-0536' at 'lib.xq'; 1";
    let base = row(vec![("name", Json::Str("e7".into())), ("set", Json::Str("plan-0536".into())), ("expr", Json::Str(expr.into()))]);
    let doc = Json::Obj(vec![("documents".into(), Json::Obj(Vec::new())), ("environments".into(), Json::Obj(Vec::new()))]);
    let ours = weft_xpath_ir::parse::parity::xquery_members_in(&doc, &base, false).expect("the main module reads");
    let mut members: Vec<(String, Json)> = vec![("name".into(), Json::Str("e7".into())), ("set".into(), Json::Str("plan-0536".into())), ("expr".into(), Json::Str(expr.into()))];
    members.extend(ours.into_iter().filter(|(k, _)| k != "modules"));
    let mut entry = vec![
        ("uri".to_string(), Json::Str("urn:plan-0536".into())),
        ("file".to_string(), Json::Str("lib.xq".into())),
        ("module".to_string(), Json::Null),
        ("refused".to_string(), Json::Str("end-of-file".into())),
    ];
    if fallback {
        entry.push(("fallback".into(), Json::Bool(true)));
    }
    members.push(("modules".into(), Json::Arr(vec![Json::Obj(entry)])));
    parity(Json::Obj(members), &[("lib.xq", "module namespace m = 'urn:plan-0536'; declare function m:f() { (")])
}

#[test]
fn cells() {
    if std::env::var("EXPORTS_0536_CELLS").is_err() {
        eprintln!("skipped: EXPORTS_0536_CELLS prints the cells (cl plan-0536's measurements)");
        return;
    }
    println!();
    println!("E0 xquf-cases 3, pul-format 2 (control)\t{}", read(&xquf(3, 2)));
    println!("E1 xquf-cases 4, pul-format 3\t{}", read(&xquf(4, 3)));
    println!("E2 xquf-cases 9\t{}", read(&xquf(9, 2)));
    println!("E3 qt3-xquery-cases 5\t{}", read(&xquery(5, Json::Null, Json::Null)));
    println!("E3b qt3-xquery-cases 4 (control)\t{}", read(&xquery(4, Json::Null, Json::Null)));
    println!("E3c qt3-xquery-cases 6\t{}", read(&xquery(6, Json::Null, Json::Null)));
    println!("E4 pul-format xquf-pul 7\t{}", read(&xquf(4, 7)));
    println!("E6 the parity of a fallback static error against this reader's XPST0003\t{}", e6(true));
    println!("E6b the same unmarked (control)\t{}", e6(false));
    println!("E7 the parity of a fallback module refusal against this reader's refusal\t{}", e7(true));
    println!("E7b the same unmarked (control)\t{}", e7(false));
}

/// THE PINS (decisions 933, 946, 971).
#[test]
fn the_versions_are_read_or_refused_by_name() {
    assert_eq!(read(&xquf(3, 2)), "read as version 4");
    assert_eq!(read(&xquf(4, 3)), "read as version 4", "E1: xquf-cases 4 with xquf-pul 3 (decision 946)");
    assert!(read(&xquf(9, 2)).contains("xquf-cases version 9"), "E2: refused by name");
    assert_eq!(read(&xquery(5, Json::Null, Json::Null)), "read as version 4", "E3: qt3-xquery-cases 5 (decision 971)");
    assert_eq!(read(&xquery(4, Json::Null, Json::Null)), "read as version 4");
    assert!(read(&xquery(6, Json::Null, Json::Null)).contains("qt3-xquery-cases version 6"), "E3c: refused by name");
    assert!(read(&xquf(4, 7)).contains("pul-format") && read(&xquf(4, 7)).contains("7}: a list form this reader does not know"), "E4: refused by name");
}

#[test]
fn a_fallback_code_is_never_compared_as_a_code() {
    assert_eq!(e6(true), "Same", "E6: a refusal of ours meets CL's codeless one");
    assert!(e6(false).starts_with("Differs"), "E6b: an unmarked code is compared");
    assert_eq!(e7(true), "Same", "E7: a module refusal of ours meets CL's codeless one");
    assert!(e7(false).starts_with("Differs"), "E7b: an unmarked code is compared");
}
