//! Route A's XSLT 3.0 §19 Streamability analysis over a list (cl plan-0699),
//! for comparison with the CL engine's row by row:
//!
//!     streamability --stylesheets LIST OUT   LIST's second column a path: an
//!         S row a stylesheet (PATH, yes or its error, -), then D rows (what it
//!         declares streamable, each construct alone) and A rows (each template
//!         rule as if every mode were streamable): MODE, MATCH, VERDICT, REASON
//!     streamability --expressions LIST OUT   LIST's first column an XPath
//!         expression: its posture and sweep in a striding context of any
//!         node, the suite's posture-and-sweep setting
//!
//! Columns are separated by tabs.

use std::io::{BufRead, Write};
use weft_xpath_ir::parse::{on_stack, peg::Mode, read_here, ReadOptions, STACK};
use weft_xpath_ir::xslt::streamability::{Ctx, Env};
use weft_xpath_ir::xslt::{compile::decode, streamability_report, Resources};

struct Files;

impl Resources for Files {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        std::fs::read(uri.strip_prefix("file://")?).ok()
    }
}

fn line(s: &str) -> String {
    s.replace(['\n', '\t'], " ")
}

fn stylesheet(path: &str, out: &mut impl Write) -> std::io::Result<()> {
    let text = std::fs::read(path).ok().and_then(|b| decode(&b)).unwrap_or_default();
    match streamability_report(&text, &format!("file://{path}"), &Files) {
        Err(e) => writeln!(out, "S\t{path}\t{}\t-", line(&format!("{} {}", e.code, e.message))),
        Ok(rows) => {
            writeln!(out, "S\t{path}\tyes\t-")?;
            for r in rows {
                writeln!(out, "{}\t{path}\t{}\t{}\t{}\t{}", if r.declared { "D" } else { "A" }, r.mode, r.pattern.as_deref().map_or("-".to_string(), line), if r.refusal.is_some() { "REFUSED" } else { "STREAMABLE" }, r.refusal.as_deref().map_or("-".to_string(), line))?;
            }
            Ok(())
        }
    }
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, what, list, out] = args.as_slice() else {
        eprintln!("usage: streamability --stylesheets|--expressions LIST OUT");
        std::process::exit(2);
    };
    let mut out = std::io::BufWriter::new(std::fs::File::create(out)?);
    let lines: Vec<String> = std::io::BufReader::new(std::fs::File::open(list)?).lines().collect::<Result<_, _>>()?;
    if what == "--stylesheets" {
        for l in lines {
            stylesheet(l.split('\t').nth(1).unwrap_or(&l), &mut out)?;
        }
        return out.flush();
    }
    let rows = on_stack(STACK, || {
        let env = Env::default();
        let mut cx = Ctx::new(&env);
        cx.namespaces = std::rc::Rc::new(vec![("ex".into(), "http://example.com".into())]);
        lines.iter().map(|l| {
            let x = l.split('\t').next().unwrap_or("");
            match read_here(x, ReadOptions { mode: Mode::XPath, xml11: false, v40: false, update: false }) {
                Ok((sx, _)) => {
                    let v = cx.of(&sx);
                    format!("{x}\t{}\t{}", v.posture.name(), v.sweep.name())
                }
                Err(_) => format!("{x}\tunparseable\tunparseable"),
            }
        }).collect::<Vec<_>>()
    }).expect("the analysis");
    for r in rows {
        writeln!(out, "{r}")?;
    }
    out.flush()
}
