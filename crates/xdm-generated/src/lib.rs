// The xdm-generated crate root.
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

//! Surfaces EMITTED from the cl-xml-vocabularies image's declared tables.
//!
//! Nothing here is written by hand: `tools/emit-rust.lisp` in the parent
//! checkout prints every module from the same declared data the Swift port
//! receives as `XDMGenerated`, and `check-drift` there compares this text
//! against a fresh rendering. Everything is `const`: no runtime, no
//! allocation, no dependency, one build for native and wasm32.
#![no_std]

pub mod cast_matrix;
pub mod arg_conventions;
pub mod spec_codes;
pub mod ir_vocabulary;
pub mod collation;
pub mod atomic_types;
pub mod function_table;
pub mod function_signatures_40;
pub mod function_parameters_40;
pub mod operator_table;
pub mod normalization;
pub mod case_mapping;

/// Bumped by the emitter when the emitted SHAPE changes (not when the data does).
pub const EMITTER_VERSION: u32 = 6;
