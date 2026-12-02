//! The host side of a compiled stylesheet.
//!
//! A generated stylesheet crate exposes
//! `pub fn transform<'d>(doc: &'d Document, out: &mut Builder) -> XdmResult<()>`
//! and its `OUTPUT` parameters; its generated `examples/run.rs` hands
//! both to [`main_for`], which reads the source file named on the
//! command line, runs the transform, and prints the serialized result.
//! The transform's signature is the memory contract: the source
//! document is borrowed for the transform's extent and no node handle
//! leaves it; the result is a separate owned document.
//!
//! The source is read through the kernel's resolver (xdm::host; cl
//! plan-0559); the command line and the exit code are this crate's own, a
//! command-line host's, and no kernel code reads them.

use std::env;
use std::process::ExitCode;

use xdm::builder::Builder;
use xdm::serialize::{serialize_xml, SerializationParams};
use xdm::{Document, XdmError, XdmResult};

/// The signature every compiled stylesheet has.
///
/// The third argument is an IN-OUT: the transform starts from the
/// stylesheet's `OUTPUT` and may change it, because XSLT 3.0 §25.1 lets
/// an `xsl:result-document` on the PRINCIPAL result carry its own
/// serialization attributes — the instruction's output definition is the
/// stylesheet's, overridden. So the caller serializes with the
/// parameters the transform LEAVES, not the ones it passed.
pub type Transform = for<'d> fn(&'d Document, &mut Builder, &mut SerializationParams) -> XdmResult<()>;

/// Parse XML, run TRANSFORM over it, serialize with the parameters it
/// leaves (PARAMS is the starting point).
pub fn run_text(transform: Transform, params: &SerializationParams, xml: &str) -> XdmResult<String> {
    run_document(transform, params, &*Document::parse(xml)?)
}

fn run_document(transform: Transform, params: &SerializationParams, doc: &Document) -> XdmResult<String> {
    let mut out = Builder::new();
    let mut effective = params.clone();
    transform(doc, &mut out, &mut effective)?;
    let result = out.finish();
    Ok(serialize_xml(&result.root(), &effective))
}

/// [`run_text`] over the file at PATH; an unreadable file is FODC0002.
/// PATH `-` is NO source: TRANSFORM gets an empty stand-in document,
/// which a call-template entry point with an absent focus ignores.
pub fn run_file(transform: Transform, params: &SerializationParams, path: &str) -> XdmResult<String> {
    run_file_with(transform, params, path, true)
}

/// [`run_file`], saying whether the file's location is the document's BASE
/// URI. A harness that wrote inline content to a scratch file passes false:
/// the document then has no base URI, as if it had been parsed from the
/// string (the engine's xslt30 driver's reading of a catalogue <content>).
pub fn run_file_with(transform: Transform, params: &SerializationParams, path: &str, located: bool) -> XdmResult<String> {
    if path == "-" {
        let doc = Document::empty();
        let mut out = Builder::new();
        let mut effective = params.clone();
        transform(&doc, &mut out, &mut effective)?;
        let result = out.finish();
        return Ok(serialize_xml(&result.root(), &effective));
    }
    // the source through the kernel's resolver (cl plan-0559)
    let bytes = xdm::host::read(path).map_err(|e| XdmError::new("FODC0002", format!("cannot read {path}: {e}")))?;
    let xml = decode(&bytes, path)?;
    // The source's own location is its base URI (a URI found in one of its
    // nodes resolves against it, XSLT 3.0 §20.1), absolute so it does not
    // depend on where the runner was started.
    if !located {
        return run_document(transform, params, &*Document::parse(&xml)?);
    }
    let base = xdm::host::canonical(path).unwrap_or_else(|| path.to_string());
    run_document(transform, params, &*Document::parse_at(&xml, &base)?)
}

/// BYTES as the document's own XML declaration says to read them.
///
/// XML 1.0 §4.3.3 lets a document name its encoding, and the suite's
/// sources use it: 357 declare us-ascii, 45 ISO-8859-1, 8 ASCII (one
/// declares utf-16, which needs a byte-order mark and is not read here).
/// Reading every file as UTF-8 made attribute-0301 — an ISO-8859-1
/// document with `père` in it — the tier's first ERR-DIFF: the engine
/// honoured the declaration and the crate answered FODC0002
/// (2026-09-23).
///
/// The declaration is ASCII whatever the encoding, which is what makes
/// sniffing it from the first bytes safe.
fn decode(bytes: &[u8], path: &str) -> XdmResult<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).to_ascii_lowercase();
    let declared = head
        .find("encoding=")
        .map(|i| &head[i + 9..])
        .and_then(|rest| {
            let quote = rest.chars().next()?;
            let end = rest[1..].find(quote)? + 1;
            Some(rest[1..end].to_string())
        })
        .unwrap_or_default();
    match declared.as_str() {
        // Latin-1 is code point == byte, which is the whole decoder.
        "iso-8859-1" | "latin1" => Ok(bytes.iter().map(|b| *b as char).collect()),
        // us-ascii and ASCII are UTF-8 as far as a reader is concerned;
        // so is an absent declaration.
        _ => String::from_utf8(bytes.to_vec())
            .map_err(|e| XdmError::new("FODC0002", format!("cannot read {path}: {e}"))),
    }
}

/// Run TRANSFORM over the file named by the first argument; print the
/// result with PARAMS. Exit 0 on success, 1 on a dynamic error (the code
/// and message on stderr), 2 on usage.
pub fn main_for(transform: Transform, params: SerializationParams) -> ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: run SOURCE.xml");
        return ExitCode::from(2);
    };
    report(run_file(transform, &params, &path))
}

/// A registry of compiled cases, as a generated multi-case crate
/// exposes it: name, transform, output parameters.
pub type Case = (&'static str, Transform, SerializationParams);

/// `run CASE SOURCE.xml` over a registry: the case's transform over the
/// file. Exit 0 on success, 1 on a dynamic error (code and message on
/// stderr), 2 on usage or an unknown case.
pub fn main_for_cases(cases: &[Case]) -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let (name, path, located) = match args.as_slice() {
        [name, path] => (name, path, true),
        [name, path, flag] if flag == "--no-base-uri" => (name, path, false),
        _ => {
            eprintln!("usage: run CASE SOURCE.xml [--no-base-uri] ({} cases)", cases.len());
            return ExitCode::from(2);
        }
    };
    let Some((_, transform, params)) = cases.iter().find(|(n, _, _)| n == name) else {
        eprintln!("run: no such case {name}");
        return ExitCode::from(2);
    };
    report(run_file_with(*transform, params, path, located))
}

fn report(result: XdmResult<String>) -> ExitCode {
    match result {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
