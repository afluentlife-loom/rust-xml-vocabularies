//! The CL engine's XPath IR in Rust (plan-0012).
//!
//! No parser: the Lisp image is the front end, and its IR crosses as the
//! JSON tools/emit-qt3-cases.lisp exports — the same wire form the Swift
//! port's QT3ConformanceTests decodes. This crate reads that form
//! ([`ir`]), writes it back unchanged ([`json`]), and — in the steps that
//! follow — resolves it into a plan and evaluates the plan over the xdm
//! kernel.

pub mod bench_doc;
pub mod binary;
pub mod ctx;
pub mod docs;
pub mod eval;
pub mod expath_binary_40;
pub mod export;
pub mod fmtdate;
pub mod fmtnum;
pub mod funcs;
pub mod hof;
pub mod ietf;
pub mod jsonfn;
pub mod ir;
pub mod judge;
pub use xquery_parser::json;
pub mod nodes;
pub mod options;
pub mod parse;
pub mod plan;
pub mod pul;
pub mod raw;
pub mod serfn;
pub mod types;
pub mod update;
pub mod xmlfn;
pub mod xqeval;
pub mod xquery;
#[cfg(feature = "xslt")]
pub mod xslt;
