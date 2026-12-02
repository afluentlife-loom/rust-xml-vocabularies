//! plan-0213: the descent's stack. A LALR parser keeps its own stack; this
//! one is the caller's, so its depth is bounded (grammar::MAX_DEPTH) and
//! what that bound costs is measured here: the deepest nesting read on a
//! thread of a given stack, and the refusal past the bound.

use weft_xpath_parse::grammar::{max_depth, MAX_DEPTH};

fn nested(n: usize, open: &str, close: &str) -> String {
    format!("{}1{}", open.repeat(n), close.repeat(n))
}

fn on_stack<T: Send>(bytes: usize, f: impl FnOnce() -> T + Send) -> Option<T> {
    xquery_parser::on_stack(bytes, f).ok()
}

#[test]
fn nesting_to_the_bound_reads_and_past_it_is_refused() {
    for (open, close) in [("(", ")"), ("[", "]"), ("-", ""), ("f(", ")"), ("if (1) then ", " else 2"), ("$a[", "]")] {
        // the limit in force: MAX_DEPTH, or on a page PAGE_MAX_DEPTH (cl plan-0559)
        let at = nested(max_depth() - 2, open, close);
        let past = nested(max_depth() + 1, open, close);
        let (a, p) = on_stack(64 << 20, || (weft_xpath_parse::parse(&at), weft_xpath_parse::parse(&past))).unwrap();
        assert!(a.is_ok(), "{open}: {a:?}");
        assert_eq!(p.unwrap_err().code, "XPST0003", "{open}");
    }
}

/// The stack MAX_DEPTH needs, measured in a child process per size (an
/// overflow aborts the process): printed by `cargo test -p weft-xpath-parse
/// --test depth -- --nocapture`, debug or --release.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "a child process per stack size: WASI preview 1 has none (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a child process per stack size: a page has none (cl plan-0559, tools/green.sh js)")]
fn the_stack_the_bound_needs() {
    if let Ok(kb) = std::env::var("XPP_DEPTH_KB") {
        let kb: usize = kb.parse().unwrap();
        let n: usize = std::env::var("XPP_DEPTH_N").unwrap().parse().unwrap();
        let ok = on_stack(kb << 10, move || weft_xpath_parse::parse(&nested(n, "(", ")")).is_ok()).unwrap_or(false);
        std::process::exit(if ok { 0 } else { 3 });
    }
    let exe = std::env::current_exe().unwrap();
    for kb in [128usize, 256, 512, 1024, 2048, 4096, 8192] {
        let deepest = [10usize, 50, 100, 200, 400, 600, 800, MAX_DEPTH - 2]
            .into_iter()
            .take_while(|&n| {
                std::process::Command::new(&exe)
                    .args(["the_stack_the_bound_needs", "--exact", "--nocapture"])
                    .env("XPP_DEPTH_KB", kb.to_string())
                    .env("XPP_DEPTH_N", n.to_string())
                    .stderr(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .status()
                    .unwrap()
                    .success()
            })
            .last()
            .unwrap_or(0);
        println!("stack {kb:>6} KB: nesting {deepest} of {MAX_DEPTH} read");
    }
}
