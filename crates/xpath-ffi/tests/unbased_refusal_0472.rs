//! cl plan-0472 (decisions 756 and 757) at the host's door: a host that
//! compiles XPath through this API gives no static base unless it sets one,
//! so fn:parse-xml's text is parsed UNBASED, as the CL engine's
//! fn:parse-xml under an absent static base is. 757: a named refusal keeps
//! its own code — FODC0002 for a relative identifier with no base, FODC0016
//! for an external identifier the host did not supply — and every other
//! parse error stays FODC0006 (spec:fn-40#func-parse-xml “fn:parse-xml”).
//! 756: a DOCTYPE whose public identifier HTML Standard §14.2 lists resolves
//! its entities from HTML's table, its relative literal unread; an unlisted
//! one keeps FODC0002. Each cell prints its row (`cargo test -- --nocapture').

use std::sync::Arc;
use xpath_ffi::{Item, LanguageVersion, StaticContext, XPath};

/// `= value' or `! CODE message'.
fn outcome(label: &str, text: &str, version: LanguageVersion) -> String {
    let c = StaticContext::new();
    c.set_language_version(version);
    let r = match XPath::compile(text.into(), Arc::clone(&c)).and_then(|x| x.evaluate(None, Vec::new())) {
        Ok(v) => format!(
            "= {}",
            v.iter()
                .map(|i| match i {
                    Item::String { value, .. } => value.clone(),
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>()
                .join(" ; ")
        ),
        Err(e) => format!("! {} {e}", e.code()),
    };
    println!("0472 {label}\t{r:.240}");
    r
}

/// An XPath string literal: no entity references there, unlike XQuery's.
fn lit(xml: &str) -> String {
    format!("'{}'", xml.replace('\'', "''"))
}

const STRICT: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "xhtml1-strict.dtd">"#;

#[test]
fn unbased_parse_xml_cells_756_757() {
    let mut wrong = Vec::new();
    let h1a = format!("{STRICT}<html><p>[&nbsp;][&eacute;]</p></html>");
    for (version, v) in [(LanguageVersion::Xpath31, "3.1"), (LanguageVersion::Xpath40, "4.0")] {
        for (k, xml, want) in [
            ("U-Q1 a relative entity, no base", r#"<!DOCTYPE a [<!ENTITY x SYSTEM "secret.ent">]><a>&x;</a>"#, "! FODC0002"),
            ("U-Q2 an absolute entity, unsupplied", r#"<!DOCTYPE a [<!ENTITY x SYSTEM "/xdm-0472/secret.ent">]><a>&x;</a>"#, "! FODC0016"),
            ("U-Q3 a relative subset, no base", r#"<!DOCTYPE a SYSTEM "secret.dtd"><a>&s;</a>"#, "! FODC0002"),
            ("U-Q4 malformed", "<a><b></a>", "! FODC0006"),
            ("U-Q5 an undeclared entity", "<a>&u;</a>", "! FODC0006"),
            ("U-H1a listed, relative literal, &nbsp; &eacute;", h1a.as_str(), "= [\u{a0}][\u{e9}]"),
            ("U-H1d unlisted, relative literal", r#"<!DOCTYPE html PUBLIC "-//EXAMPLE//DTD Not Listed//EN" "xhtml1-strict.dtd"><html>t</html>"#, "! FODC0002"),
        ] {
            let r = outcome(&format!("{k} {v}"), &format!("string(parse-xml({}))", lit(xml)), version);
            if !(r == want || r.starts_with(&format!("{want} "))) {
                wrong.push(format!("{k} {v}: {r}"));
            }
        }
    }
    let r = outcome("U-Q1 words", &format!("string(parse-xml({}))", lit(r#"<!DOCTYPE a [<!ENTITY x SYSTEM "secret.ent">]><a>&x;</a>"#)), LanguageVersion::Xpath31);
    if !(r.contains("fn:parse-xml") && r.contains("\"secret.ent\"") && r.contains("no base URI")) {
        wrong.push(format!("U-Q1 words: {r}"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
