//! The front end, crates/xquery-parser (plan-0030; its own crate since
//! plan-0032 S1), re-exported at its old path, and [`parity`]: the parse
//! held against the export's IR, which only this crate reads.

pub use xquery_parser::*;

pub mod parity;
