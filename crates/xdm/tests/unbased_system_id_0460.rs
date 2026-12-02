//! cl plan-0460 (decision 737): a relative SYSTEM identifier read where
//! there is no base URI to resolve it against is refused by name, FODC0002
//! naming the identifier and saying there is no base — whatever the host
//! supplied ([`weft_xdm::dtd::with_supplied_files`]) or opened
//! ([`weft_xdm::dtd::with_file_system`]): there is nothing to look either up
//! by. Read where the unsupplied refusal is (cl plan-0442): the external
//! subset when it is read, an external parameter entity or parsed general
//! entity when it is referenced; one declared and never referenced is
//! harmless. The CL engine's DOM:PARSE-XML of a string with no LOCATION
//! refuses the same identifier by the same code. Each cell prints its row
//! (`cargo test -- --nocapture'); the controls are plan-0442's outcomes.

use std::collections::HashMap;
use std::path::PathBuf;
use weft_xdm::Document;

/// A path no cell reads: the base of the located control, and the
/// absolute identifier's directory (a refusal opens nothing, so the cells
/// run where there is no directory to write in, on wasm32-wasip1).
fn fixture() -> PathBuf {
    PathBuf::from("/xdm-0460")
}

/// The cell's row: the document element's string value, or the error's
/// code and message. LOCATION, when given, is what the DTD resolves
/// against (Document::parse_at).
fn cell(label: &str, xml: &str, location: Option<&str>) -> Result<String, (String, String)> {
    let r = match location {
        Some(l) => Document::parse_at(xml, l),
        None => Document::parse(xml),
    };
    let r = r.map(|d| d.root_ref().string_value()).map_err(|e| (e.code.clone(), e.message.clone()));
    println!("0460 {label}\t{:.200}", format!("{r:?}"));
    r
}

fn unbased(r: &Result<String, (String, String)>, id: &str) -> bool {
    matches!(r, Err((c, m)) if c == "FODC0002" && m.contains(&format!("{id:?}")) && m.contains("no base URI"))
}

const P1: &str = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "secret.ent">]><a>&x;</a>"#;
const P2: &str = r#"<!DOCTYPE a SYSTEM "secret.dtd"><a>&s;</a>"#;
const P3: &str = r#"<!DOCTYPE a SYSTEM "secret.dtd"><a>t</a>"#;
const P4: &str = r#"<!DOCTYPE a [<!ENTITY % p SYSTEM "secret.dtd"> %p;]><a>&s;</a>"#;
const P5: &str = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "secret.ent">]><a>t</a>"#;
const P6: &str = r#"<!DOCTYPE a [<!ENTITY % p SYSTEM "secret.dtd">]><a>t</a>"#;

/// Under each of the host's three postures — nothing granted, the host's
/// supply at the identifier as written, the file system opened — the same
/// rows: P1-P4 refused by name, P5 and P6 (declared, never referenced)
/// parsed.
fn rows(posture: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for (k, xml, id) in [("P1 entity", P1, "secret.ent"), ("P2 subset, referenced", P2, "secret.dtd"),
                         ("P3 subset, unreferenced", P3, "secret.dtd"), ("P4 parameter entity", P4, "secret.dtd")] {
        let r = cell(&format!("{k} {posture}"), xml, None);
        if !unbased(&r, id) {
            wrong.push(format!("{k} {posture}: {r:?}"));
        }
    }
    let r = cell(&format!("P5 declared, unreferenced {posture}"), P5, None);
    if r != Ok("t".to_string()) {
        wrong.push(format!("P5 {posture}: {r:?}"));
    }
    let r = cell(&format!("P6 parameter entity declared, unreferenced {posture}"), P6, None);
    if r != Ok("t".to_string()) {
        wrong.push(format!("P6 {posture}: {r:?}"));
    }
    wrong
}

#[test]
fn a_relative_system_identifier_with_no_base_is_refused_by_name() {
    let mut wrong = rows("default");
    let files = HashMap::from([
        (PathBuf::from("secret.ent"), "SUPPLIED-ENT".to_string()),
        (PathBuf::from("secret.dtd"), "<!ENTITY s \"SUPPLIED-DTD\">".to_string()),
    ]);
    wrong.extend(weft_xdm::dtd::with_supplied_files(files, || rows("with_supplied_files")));
    wrong.extend(weft_xdm::dtd::with_file_system(|| rows("with_file_system")));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_controls_are_plan_0442s() {
    let dir = fixture();
    let ent = dir.join("secret.ent");
    // an absolute identifier with no base: the trust question, FODC0016
    let r = cell("C1 absolute, no base", &format!(r#"<!DOCTYPE a [<!ENTITY x SYSTEM "{}">]><a>&x;</a>"#, ent.display()), None);
    assert!(matches!(&r, Err((c, m)) if c == "FODC0016" && m.contains("\"secret.ent\"")), "{r:?}");
    // the relative identifier with a base: resolved, then the trust question
    let located = dir.join("located.xml");
    let r = cell("C2 relative, located", P1, Some(located.to_str().unwrap()));
    assert!(matches!(&r, Err((c, m)) if c == "FODC0016" && m.contains("\"secret.ent\"")), "{r:?}");
    // and the host's supply at the resolved path reads it
    let files = HashMap::from([(ent, "SUPPLIED".to_string())]);
    let r = weft_xdm::dtd::with_supplied_files(files, || cell("C3 relative, located, supplied", P1, Some(located.to_str().unwrap())));
    assert_eq!(r, Ok("SUPPLIED".to_string()));
    // a non-local identifier is never fetched: the fallback, at every posture
    let r = cell("C4 http: entity declared", r#"<!DOCTYPE a [<!ENTITY x SYSTEM "http://example.invalid/e">]><a>t</a>"#, None);
    assert_eq!(r, Ok("t".to_string()));
}
