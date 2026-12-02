//! cl plan-0559: the hand-written descent under a host that bounds it (a
//! page's): nesting past grammar::PAGE_MAX_DEPTH and an IR nested past
//! xdm::host::PAGE_NESTING refused XPST0003 by name, on every tier; under
//! the target's own host the limit in force is max_depth().

use std::sync::Arc;
use weft_xpath_parse::grammar::{max_depth, MAX_DEPTH, PAGE_MAX_DEPTH};
use xquery_parser::host::{self, with_host, Host, Moment, Now, PAGE_DESCENT, PAGE_NESTING};

/// The target's own host, but bounded as a page's is.
struct Page;

impl Host for Page {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        host::target_host().read(location)
    }
    fn canonical(&self, location: &str) -> Option<String> {
        host::target_host().canonical(location)
    }
    fn now(&self) -> Now {
        host::target_host().now()
    }
    fn elapsed(&self) -> Moment {
        host::target_host().elapsed()
    }
    fn var(&self, name: &str) -> Option<String> {
        host::target_host().var(name)
    }
    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        host::target_host().deep(name, bytes, body)
    }
    fn descent_bound(&self) -> Option<usize> {
        Some(PAGE_DESCENT)
    }
}

fn nested(n: usize, open: &str, close: &str) -> String {
    format!("{}1{}", open.repeat(n), close.repeat(n))
}

#[test]
fn a_page_bounds_the_hand_written_descent_by_name() {
    // on the recursion strategy's stack (natively a thread of 64 MiB, as
    // tests/depth.rs reads; on a page the caller's), the host carried in
    with_host(Arc::new(Page), || xquery_parser::on_stack(64 << 20, || {
        assert_eq!(max_depth(), PAGE_MAX_DEPTH);
        assert!(weft_xpath_parse::parse(&nested(PAGE_MAX_DEPTH - 2, "(", ")")).is_ok());
        let past = weft_xpath_parse::parse(&nested(PAGE_MAX_DEPTH + 1, "(", ")")).unwrap_err();
        assert_eq!(past.code, "XPST0003");
        assert!(past.message.contains(&format!("nests deeper than {PAGE_MAX_DEPTH}")), "{}", past.message);
        let chain = weft_xpath_parse::parse(&format!("1{}", " + 1".repeat(PAGE_NESTING + 1))).unwrap_err();
        assert!(chain.message.contains(&format!("past {PAGE_NESTING}")), "{}", chain.message);
        assert!(weft_xpath_parse::parse(&format!("1{}", " + 1".repeat(PAGE_NESTING - 10))).is_ok());
    }))
    .unwrap();
    // the target's own: MAX_DEPTH where the descent has a thread's stack
    if host::target_host().descent_bound().is_none() {
        assert_eq!(max_depth(), MAX_DEPTH);
    } else {
        assert_eq!(max_depth(), PAGE_MAX_DEPTH);
    }
}
