//! The hand-written XDM kernel.
//!
//! What a stylesheet compiled by the Lisp engine runs over, and
//! deliberately no more: values, sequences, a document tree whose nodes
//! hold their document, a builder for result trees, the XML serializer,
//! and errors as codes. The parsers, the compiler and the analyses live
//! in the Lisp image; the large declared surfaces (signatures, casts,
//! codes, IR vocabularies) are emitted into the sibling `xdm-generated`
//! crate rather than written here.
//!
//! Memory: no GC, no runtime. A `Document` is one owned arena; a
//! [`tree::Node`] holds an `Rc<Document>`, so a node keeps its document
//! alive and identity and document order are stable for that lifetime.
//! Persistent values (maps, arrays, function items — not yet here) are
//! reference-counted; XDM values are immutable and acyclic, so `Rc`
//! suffices.

pub mod arena;
pub mod bigint;
pub mod blocks;
pub mod builder;
pub mod collation;
pub mod dtd;
pub mod duration;
pub mod gregorian;
pub mod grapheme_data;
pub mod graphemes;
pub mod host;
pub mod html5_references;
pub mod metered;
pub mod notice;
pub mod numbering;
pub mod pending;
pub mod reader;
pub mod regex;
pub mod error;
pub mod events;
pub mod rbnf;
pub mod rbnf_data;
pub mod rt;
pub mod sequence;
pub mod serialize;
pub mod tree;
pub mod ucatable;
pub mod ucd_norm;
pub mod unicode;
pub mod value;

pub use error::{XdmError, XdmResult};
pub use sequence::Sequence;
pub use tree::{Document, Node, NodeKind, NodeRef, QName, Visit};
pub use value::{AtomicValue, Decimal, Item};
