//! cl plan-0536 (decision 946; cl plan-0563 R2): an AFTER's `error' marked
//! `"scraped":true' is pul-wire's scrape of a condition that carries no
//! code — a MESSAGE, never compared with a port's code. E5: a row whose one
//! list is the port's own byte for byte and whose AFTER's error text is the
//! code the port raised, marked scraped (and its control, unmarked), read by
//! the oracle runs' shared reading (tests/xquf_oracle lists_outcome).
//! EXPORTS_0536_CELLS set prints them (the record's measurements).

#[allow(dead_code)]
mod xquf_oracle;

use xpath_ir::json::{self, Json};
use xpath_ir::update::ListTrace;

const LIST: &str = r#"{"format":"xquf-pul","version":2,"inherit-namespaces":true,"revalidation":"skip","insert-into":"last","bases":[],"primitives":[]}"#;

/// The row, its AFTER's error XUDY0024, SCRAPED marking it.
fn row(scraped: bool) -> Json {
    let after = if scraped { r#"{"error":"XUDY0024","trees":[],"puts":[],"scraped":true}"# } else { r#"{"error":"XUDY0024","trees":[],"puts":[]}"# };
    json::parse(&format!(r#"{{"name":"plan-0536-scraped","set":"upd/X","updates":[{LIST}],"after":[{after}]}}"#)).unwrap()
}

/// The port's trace of the row: the list, the code it raised.
fn trace() -> Vec<ListTrace> {
    vec![ListTrace { list: json::parse(LIST).unwrap(), error: Some("XUDY0024".into()), trees: Vec::new() }]
}

#[test]
fn cells() {
    if std::env::var("EXPORTS_0536_CELLS").is_err() {
        eprintln!("skipped: EXPORTS_0536_CELLS prints the cells (cl plan-0536's measurements)");
        return;
    }
    println!();
    println!("E5 a scraped error against the port's code\t{}", xquf_oracle::lists_outcome(&row(true), &trace()));
    println!("E5b the same unmarked (control)\t{}", xquf_oracle::lists_outcome(&row(false), &trace()));
}

/// THE PIN (decision 946): a scraped error is a message, never a port's code.
#[test]
fn a_scraped_error_is_never_a_code() {
    assert_ne!(xquf_oracle::lists_outcome(&row(true), &trace()), "same", "E5");
    assert_eq!(xquf_oracle::lists_outcome(&row(false), &trace()), "same", "E5b");
    let after = json::parse(r#"{"error":"m","trees":[],"puts":[],"scraped":true}"#).unwrap();
    assert_eq!(xpath_ir::pul::after_error(&after), xpath_ir::pul::AfterError::Message("m"));
    assert!(!xpath_ir::pul::after_error(&after).matches(Some("m")));
}
