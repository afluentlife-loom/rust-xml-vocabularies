//! cl plan-0472 (decisions 756 and 757): the unbased refusal's follow-ups.
//!
//! 756: a DOCTYPE whose public identifier HTML Standard §14.2 lists has
//! HTML's named character references as its external subset's entity
//! declarations, and its system literal is never read — so a relative
//! literal with no base is no refusal: the subset is left unread and the
//! table supplies what the document does not declare, whatever the host
//! supplied ([`xdm::dtd::with_supplied_files`]) or opened
//! ([`xdm::dtd::with_file_system`]). An unlisted public identifier, or none,
//! keeps cl plan-0460's FODC0002. The CL engine's DOM:PARSE-XML of the same
//! strings answers the same text (its UNDECLARED-ENTITIES-RESOLVED warning
//! aside, which the port does not raise).
//!
//! 757: fn:parse-xml keeps a named refusal's own code — FODC0016 for an
//! external identifier its host did not supply, FODC0002 for a relative one
//! with no base — as the CL engine's fn:parse-xml does; every other parse
//! error stays FODC0006 (spec:fn-40#func-parse-xml “fn:parse-xml”). This
//! harness's static base is file:///pins/query.xq, so a relative identifier
//! here is LOCATED (/pins/…) and unsupplied: FODC0016, and the H1a text's
//! subset a trust question as the CL engine's located literal is (its H1g);
//! the unbased cells are xpath-ffi's (tests/unbased_refusal_0472.rs), whose
//! host gives no base. Each cell prints its row (`cargo test -- --nocapture').

use std::collections::HashMap;
use std::path::PathBuf;
use xdm::Document;
use weft_xpath_ir::xquery::evaluate_text_message;

/// The cell's row through Document::parse, no location: the document's
/// string value, or the error's code and message.
fn cell(label: &str, xml: &str) -> Result<String, (String, String)> {
    let r = Document::parse(xml).map(|d| d.root_ref().string_value()).map_err(|e| (e.code.clone(), e.message.clone()));
    println!("0472 {label}\t{:.240}", format!("{r:?}"));
    r
}

const STRICT: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "xhtml1-strict.dtd">"#;
const H1A_BODY: &str = "<html><p>[&nbsp;][&eacute;]</p></html>";
const H1B: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "xhtml11.dtd"><html>[&copy;][&mdash;]</html>"#;
const H1D: &str = r#"<!DOCTYPE html PUBLIC "-//EXAMPLE//DTD Not Listed//EN" "xhtml1-strict.dtd"><html>[&nbsp;]</html>"#;
const H1D2: &str = r#"<!DOCTYPE html PUBLIC "-//EXAMPLE//DTD Not Listed//EN" "xhtml1-strict.dtd"><html>t</html>"#;
const H1E: &str = r#"<!DOCTYPE html SYSTEM "xhtml1-strict.dtd"><html>[&nbsp;]</html>"#;
const H1F: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd"><html>[&nbsp;][&eacute;]</html>"#;
const H1H: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "xhtml1-strict.dtd" [<!ENTITY nbsp "OWN">]><html>[&nbsp;][&eacute;]</html>"#;
const H1J: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "xhtml1-strict.dtd" [<!ENTITY % p SYSTEM "secret.dtd">%p;]><html>[&s;]</html>"#;
const H1K: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "xhtml1-strict.dtd" [<!ENTITY x SYSTEM "secret.ent">]><html>[&x;]</html>"#;
const H1L: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "xhtml1-strict.dtd"><html>[&lt;][&amp;][&nvlt;]</html>"#;

fn h1a() -> String {
    format!("{STRICT}{H1A_BODY}")
}

fn h1c() -> String {
    format!("{STRICT}<html>t</html>")
}

fn h1i() -> String {
    format!(r#"<?xml version="1.0" standalone="yes"?>{STRICT}<html>[&nbsp;]</html>"#)
}

fn unbased(r: &Result<String, (String, String)>, id: &str) -> bool {
    matches!(r, Err((c, m)) if c == "FODC0002" && m.contains(&format!("{id:?}")) && m.contains("no base URI"))
}

/// The H1 rows under one host posture; what is wrong, as rows.
fn rows(posture: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut want = |k: &str, r: Result<String, (String, String)>, ok: bool| {
        if !ok {
            wrong.push(format!("{k} {posture}: {r:?}"));
        }
    };
    let r = cell(&format!("H1a {posture}"), &h1a());
    want("H1a listed, relative, &nbsp; &eacute;", r.clone(), r == Ok("[\u{a0}][\u{e9}]".into()));
    let r = cell(&format!("H1b {posture}"), H1B);
    want("H1b XHTML 1.1, &copy; &mdash;", r.clone(), r == Ok("[\u{a9}][\u{2014}]".into()));
    let r = cell(&format!("H1c {posture}"), &h1c());
    want("H1c listed, nothing referenced", r.clone(), r == Ok("t".into()));
    let r = cell(&format!("H1d {posture}"), H1D);
    want("H1d unlisted, referenced", r.clone(), unbased(&r, "xhtml1-strict.dtd"));
    let r = cell(&format!("H1d2 {posture}"), H1D2);
    want("H1d2 unlisted, unreferenced", r.clone(), unbased(&r, "xhtml1-strict.dtd"));
    let r = cell(&format!("H1e {posture}"), H1E);
    want("H1e SYSTEM only", r.clone(), unbased(&r, "xhtml1-strict.dtd"));
    let r = cell(&format!("H1f {posture}"), H1F);
    want("H1f listed, http:", r.clone(), r == Ok("[\u{a0}][\u{e9}]".into()));
    // an entity declared beside HTML's unread DTD: the old reading (the
    // rewrite falls back), refused at the reference — the CL engine's
    // scanner refuses the declaration (`not modelled'); nothing read
    let r = cell(&format!("H1h {posture}"), H1H);
    want("H1h an internal nbsp beside the unread subset", r.clone(), matches!(&r, Err((_, m)) if m.contains("nbsp")));
    let r = cell(&format!("H1i {posture}"), &h1i());
    want("H1i standalone=yes: no table", r.clone(), matches!(&r, Err((_, m)) if m.contains("nbsp")));
    let r = cell(&format!("H1j {posture}"), H1J);
    want("H1j a relative parameter entity", r.clone(), unbased(&r, "secret.dtd"));
    let r = cell(&format!("H1k {posture}"), H1K);
    want("H1k a relative general entity beside the unread subset", r.clone(), matches!(&r, Err((_, m)) if m.contains("entity `x`")));
    let r = cell(&format!("H1l {posture}"), H1L);
    want("H1l the predefined five, and nvlt's `<' as data", r.clone(), r == Ok("[<][&][<\u{20d2}]".into()));
    wrong
}

#[test]
fn a_listed_public_identifier_resolves_from_the_table_756() {
    let mut wrong = rows("default");
    let supplied = HashMap::from([
        (PathBuf::from("xhtml1-strict.dtd"), "<!ENTITY nbsp 'SUPPLIED'>".to_string()),
        (PathBuf::from("xhtml11.dtd"), "<!ENTITY copy 'SUPPLIED'>".to_string()),
    ]);
    wrong.extend(xdm::dtd::with_supplied_files(supplied, || rows("supplied")));
    wrong.extend(xdm::dtd::with_file_system(|| rows("file-system")));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// fn:parse-xml through XQuery: the code and the start of the message, or
/// the value.
fn xq(label: &str, query: &str, v40: bool) -> String {
    let r = match evaluate_text_message(query, v40) {
        Ok(v) => v,
        Err(e) => format!("!{e}"),
    };
    println!("0472 {label}\t{r:.240}");
    r
}

fn lit(xml: &str) -> String {
    format!("'{}'", xml.replace('&', "&amp;").replace('\'', "''"))
}

const Q1: &str = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "secret.ent">]><a>&x;</a>"#;
const Q2: &str = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "/xdm-0472/secret.ent">]><a>&x;</a>"#;
const Q3: &str = r#"<!DOCTYPE a SYSTEM "secret.dtd"><a>&s;</a>"#;
const Q4: &str = "<a><b></a>";
const Q5: &str = "<a>&u;</a>";
const LAUGHS: &str = concat!(
    r#"<!DOCTYPE a [<!ENTITY e0 "xxxxxxxxxx"><!ENTITY e1 "&e0;&e0;&e0;&e0;&e0;&e0;&e0;&e0;&e0;&e0;">"#,
    r#"<!ENTITY e2 "&e1;&e1;&e1;&e1;&e1;&e1;&e1;&e1;&e1;&e1;"><!ENTITY e3 "&e2;&e2;&e2;&e2;&e2;&e2;&e2;&e2;&e2;&e2;">"#,
    r#"<!ENTITY e4 "&e3;&e3;&e3;&e3;&e3;&e3;&e3;&e3;&e3;&e3;"><!ENTITY e5 "&e4;&e4;&e4;&e4;&e4;&e4;&e4;&e4;&e4;&e4;">"#,
    r#"<!ENTITY e6 "&e5;&e5;&e5;&e5;&e5;&e5;&e5;&e5;&e5;&e5;">]><a>&e6;</a>"#
);

#[test]
fn fn_parse_xml_keeps_a_named_refusals_code_757() {
    let mut wrong = Vec::new();
    for v40 in [false, true] {
        let v = if v40 { "4.0" } else { "3.1" };
        for (k, xml, code) in [
            ("Q1 a relative entity (located by the harness's base)", Q1, "FODC0016"),
            ("Q2 an absolute entity, unsupplied", Q2, "FODC0016"),
            ("Q3 a relative subset (located by the harness's base)", Q3, "FODC0016"),
            ("Q4 malformed", Q4, "FODC0006"),
            ("Q5 an undeclared entity", Q5, "FODC0006"),
            ("Q6 the expansion budget", LAUGHS, "FODC0006"),
        ] {
            let r = xq(&format!("{k} {v}"), &format!("string(parse-xml({}))", lit(xml)), v40);
            if !r.starts_with(&format!("!{code} ")) {
                wrong.push(format!("{k} {v}: {r}"));
            }
            let r = xq(&format!("{k} {v} try/catch"), &format!("try {{ string(parse-xml({})) }} catch * {{ 'caught ' || $err:code }}", lit(xml)), v40);
            if r != format!("caught err:{code}") {
                wrong.push(format!("{k} {v} try/catch: {r}"));
            }
        }
        // 756 through the engine door, LOCATED by the harness's base: the
        // subset a trust question, as before (the CL engine's H1g)
        let r = xq(&format!("E1 the H1a text, located {v}"), &format!("string(parse-xml({}))", lit(&h1a())), v40);
        if !r.starts_with("!FODC0016 ") {
            wrong.push(format!("E1 {v}: {r}"));
        }
    }
    // the refusal's own words, under its own code
    let r = xq("Q1 words", &format!("string(parse-xml({}))", lit(Q1)), false);
    if !(r.contains("fn:parse-xml") && r.contains("\"secret.ent\"") && r.contains("did not supply")) {
        wrong.push(format!("Q1 words: {r}"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
