//! Temporary trees: where the documents a stylesheet BUILDS live.
//!
//! An `xsl:variable` (global, local, a parameter default, a with-param)
//! given by a sequence constructor is a temporary tree (XSLT 3.0 §9.3): a
//! new document node, not part of the source. A compiled stylesheet's
//! values are `Seq<'d>` — every node a `NodeRef<'d>` borrowing a document
//! for `'d` — so a temporary tree must be a document that lives for `'d`
//! as well. The transform owns one [`TreeArena`] and lends it for the
//! transform's extent; a tree allocated in it is borrowed exactly like the
//! source, and the borrow checker's proof is unchanged: no node handle
//! outlives the arena, and the arena outlives every handle given out.
//! Trees are freed together when the transform returns.

use std::cell::RefCell;
use std::rc::Rc;

use crate::tree::Document;

/// Documents built during one transform, alive until it returns.
///
/// A tree lent by the arena is a `NodeRef` like the source's, usable for as
/// long as the arena lives:
///
/// ```
/// use weft_xdm::arena::TreeArena;
/// use weft_xdm::builder::Builder;
/// use weft_xdm::tree::QName;
/// let arena = TreeArena::new();
/// let mut b = Builder::new();
/// b.start_element(QName::new(None, None, "x"));
/// b.end_element();
/// let tree = arena.alloc(b.finish()).root_ref();
/// assert_eq!(tree.children().count(), 1);
/// ```
///
/// and not one moment longer — a temporary tree's node cannot escape the
/// transform that built it, which is the memory proof extended to trees:
///
/// ```compile_fail,E0597
/// use weft_xdm::arena::TreeArena;
/// use weft_xdm::builder::Builder;
/// use weft_xdm::NodeRef;
/// let escaped: NodeRef;
/// {
///     let arena = TreeArena::new();
///     escaped = arena.alloc(Builder::new().finish()).root_ref(); // borrows `arena`
/// }                                                               // `arena` dropped here
/// let _ = escaped.kind(); // error[E0597]: `arena` does not live long enough
/// ```
///
/// The technique: spec:doc-rust-document-tree#one-owner (implements) “The document is the unit of ownership”.
#[derive(Default)]
pub struct TreeArena {
    docs: RefCell<Vec<Rc<Document>>>,
}

impl TreeArena {
    pub fn new() -> Self {
        Self::default()
    }

    /// Keep DOC for the arena's lifetime and lend it for that long.
    pub fn alloc(&self, doc: Rc<Document>) -> &Document {
        let ptr: *const Document = Rc::as_ptr(&doc);
        self.docs.borrow_mut().push(doc);
        // SAFETY: the Rc just pushed keeps the Document at `ptr` alive and
        // unmoved (an Rc's contents never move) until the arena is dropped:
        // nothing removes from `docs`, and no `&mut` to a pushed Document
        // is ever made. The returned borrow is tied to `&self`, so it
        // cannot outlive the arena.
        unsafe { &*ptr }
    }

    /// The document at PTR, if the arena holds it, lent for the arena's
    /// lifetime — how a sequence-mode builder's reference to an EXISTING
    /// node becomes a `NodeRef` again (`Builder::finish_items`). The
    /// pointer is only compared, never dereferenced: the borrow returned
    /// is the one `alloc` lent for the same Rc.
    pub fn find(&self, ptr: *const Document) -> Option<&Document> {
        let docs = self.docs.borrow();
        let found = docs.iter().find(|d| std::ptr::eq(Rc::as_ptr(d), ptr))?;
        let ptr: *const Document = Rc::as_ptr(found);
        // SAFETY: as for `alloc` — the Rc in `docs` keeps the Document at
        // `ptr` alive and unmoved until the arena is dropped, and the
        // borrow is tied to `&self`.
        Some(unsafe { &*ptr })
    }

    /// The document at PTR, kept alive for another holder: how a tree outlives
    /// the arena it was made in (cl plan-0699), allocated in another.
    pub fn rc(&self, ptr: *const Document) -> Option<Rc<Document>> {
        self.docs.borrow().iter().rev().find(|d| std::ptr::eq(Rc::as_ptr(d), ptr)).cloned()
    }

    /// How many trees the arena holds.
    pub fn len(&self) -> usize {
        self.docs.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
