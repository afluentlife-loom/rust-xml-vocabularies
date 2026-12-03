//! The xpointer() scheme (the 2002 XPointer xpointer() Scheme Working
//! Draft; the CL module's scheme-xpointer.lisp), its body read as XPath 3.1
//! — a superset of the XPath 1.0 the draft assumed — by route A's reader
//! (xpath-parse) and evaluated by xpath-ir, with the document node as the
//! context item. The prefixes the pointer's xmlns() parts bound come first
//! in the static context, so a prefix a pointer declares wins over one
//! XPath predeclares (the XPointer Framework's §3.4 makes the namespace
//! binding context the pointer's). The draft's ranges and here() / origin()
//! are not here, as the CL module defers them.
//!
//! Any failure of the body — a static error such as XPST0081 for an
//! unbound prefix, or a dynamic one — is the pointer's syntax error, as
//! the CL module reports it.

use crate::{syntax, Located, XPointerError};
use xdm::Document;
use xpath_ir::ir::Ir;
use xpath_ir::plan::{compile, CompileError, StaticContext};

/// BODY evaluated over DOC with BINDINGS (prefix, URI) in scope: its value,
/// empty when it identifies nothing.
pub fn resolve<'d>(body: &str, doc: &'d Document, bindings: &[(String, String)]) -> Result<Located<'d>, XPointerError> {
    let failed = |why: String| syntax(format!("xpointer() expression {body:?} failed: {why}"));
    let ir = match xpath_parse::parse_in(body, xpath_parse::Generation::Xpath31) {
        Ok(ir) => ir,
        Err(e) => return failed(format!("{}: {}", e.code, e.message)),
    };
    let json = match xpath_parse::statics(bindings, "").ir(&ir) {
        Ok(j) => j,
        Err(u) => return failed(format!("an expression this reader does not carry: {}", u.0)),
    };
    let ir = match Ir::decode(&json) {
        Ok(ir) => ir,
        Err(e) => return failed(format!("{e:?}")),
    };
    let statics = StaticContext { namespaces: bindings.to_vec(), ..StaticContext::default() };
    let plan = match compile(&ir, &statics) {
        Ok(p) => p,
        Err(CompileError::Static(e)) => return failed(format!("{}: {}", e.code, e.message)),
        Err(CompileError::NotYet { bucket, key }) => return failed(format!("not implemented here: {bucket}: {key}")),
    };
    match plan.evaluate_on(doc) {
        Ok(v) => Ok(v),
        Err(e) => failed(format!("{}: {}", e.code, e.message)),
    }
}
