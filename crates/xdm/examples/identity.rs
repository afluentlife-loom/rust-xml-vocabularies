//! `cargo run --example identity -- file.xml [--declaration]`
//!
//! Parse the file and write it back with the XML output method — the
//! command the differential against the Lisp serializer calls. Host I/O
//! lives here, in an example, so the library stays Wasm-clean.

use std::env;
use std::fs;
use std::process::ExitCode;

use weft_xdm::serialize::{serialize_xml, Method, SerializationParams};
use weft_xdm::Document;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(path) = args.iter().find(|a| !a.starts_with("--")) else {
        eprintln!("usage: identity FILE.xml [--declaration]");
        return ExitCode::from(2);
    };
    let declaration = args.iter().any(|a| a == "--declaration");
    let xml = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("identity: cannot read {path}: {e}");
            return ExitCode::from(2);
        }
    };
    match Document::parse(&xml) {
        Ok(doc) => {
            let out = serialize_xml(
                &doc.root(),
                &SerializationParams {
                    omit_xml_declaration: !declaration,
                    indent: false,
                    method: Method::Xml,
                    ..SerializationParams::default()
                },
            );
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("identity: {e}");
            ExitCode::from(1)
        }
    }
}
