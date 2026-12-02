// Collation capabilities — which UCA parameters are honoured.
//
// GENERATED — DO NOT EDIT.
//
// Emitted from cl-xml-vocabularies by tools/emit-rust.lisp
//   engine revision : da90b0af
//   emitter version : 6
//
// Both commands are run FROM THE PROJECT ROOT — the
// load is a relative pathname.
// Regenerate:  sbcl --non-interactive --eval '(load "tools/emit-rust.lisp")' --eval '(cl-xml-vocabularies/rust-emit:emit-all)'
// Verify:      sbcl --non-interactive --eval '(load "tools/emit-rust.lisp")' --eval '(cl-xml-vocabularies/rust-emit:check-drift)'

/// UCA parameters applied exactly.
pub const UCA_HONOURED: &[&str] = &["alternate", "backwards", "caseFirst", "caseLevel", "fallback", "maxVariable", "normalization", "numeric", "strength"];

/// UCA parameters accepted and NOT applied; requesting one with fallback=no must raise FOCH0002.
pub const UCA_LAX: &[&str] = &["lang", "reorder"];
