//! A tree walker's pending work (cl plan-0637, decision 1074; CL's
//! plan-0605 pattern): the frames a recursion would have kept on the
//! control stack, kept here instead, so a source nested a million deep
//! costs heap and never ends the process. The first [`INLINE`] frames are
//! held in place, uninitialized until pushed, and the heap is taken only
//! past them, so a walk over a tree no deeper than that allocates exactly
//! what its recursion did (XT-Speedo's deepest source, xsltmark's
//! depth.xml, is 199 elements deep) and costs nothing to set up.
//!
//! The frames in place are a few kilobytes on the stack (256 of a walker's
//! frame), so each walker that holds a `Pending` is `#[inline(never)]`, a
//! precaution: the frames stay in the walker's own frame, never in a
//! caller's on a recursion door's path, whose depth they would cut (cl
//! plan-0627's bound). Measured without it (cl plan-0637 S3) the doors'
//! depths were the same: the compiler had not inlined them there.

use std::mem::MaybeUninit;

/// The frames held in place before the heap is taken.
pub const INLINE: usize = 256;

/// A stack of frames, the first [`INLINE`] of them in place.
///
/// The technique: spec:doc-rust-deep-input#worklists (implements) “A tree walk keeps its own stack”.
pub struct Pending<T> {
    inline: [MaybeUninit<T>; INLINE],
    /// The frames pushed: `inline[..len.min(INLINE)]` initialized, the rest
    /// in `spill`.
    len: usize,
    spill: Vec<T>,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Pending<T> {
    pub fn new() -> Self {
        Pending { inline: [const { MaybeUninit::uninit() }; INLINE], len: 0, spill: Vec::new() }
    }

    pub fn push(&mut self, frame: T) {
        if self.len < INLINE {
            self.inline[self.len].write(frame);
        } else {
            self.spill.push(frame);
        }
        self.len += 1;
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        if self.len < INLINE {
            // SAFETY: inline[len] was written by push and not yet read; len
            // now excludes it, so it is read once
            Some(unsafe { self.inline[self.len].assume_init_read() })
        } else {
            self.spill.pop()
        }
    }

    /// The frame on top, to change in place.
    pub fn top(&mut self) -> Option<&mut T> {
        match self.len {
            0 => None,
            // SAFETY: inline[..len] is initialized while len <= INLINE
            n if n <= INLINE => Some(unsafe { self.inline[n - 1].assume_init_mut() }),
            _ => self.spill.last_mut(),
        }
    }

    /// The frames, top first.
    pub fn iter_rev(&self) -> impl Iterator<Item = &T> {
        let held = &self.inline[..self.len.min(INLINE)];
        // SAFETY: inline[..len.min(INLINE)] is initialized
        self.spill.iter().rev().chain(held.iter().rev().map(|m| unsafe { m.assume_init_ref() }))
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        for m in &mut self.inline[..self.len.min(INLINE)] {
            // SAFETY: initialized, and dropped once: the stack is going
            unsafe { m.assume_init_drop() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn past_the_inline_frames_in_order() {
        let mut p = Pending::new();
        for i in 0..(INLINE as i32 + 100) {
            p.push(i);
        }
        assert_eq!(p.len(), INLINE + 100);
        *p.top().unwrap() += 1000;
        assert_eq!(p.iter_rev().take(2).copied().collect::<Vec<_>>(), [INLINE as i32 + 1099, INLINE as i32 + 98]);
        let out: Vec<i32> = std::iter::from_fn(|| p.pop()).collect();
        assert_eq!(out[0], INLINE as i32 + 1099);
        assert_eq!(out[1..], (0..INLINE as i32 + 99).rev().collect::<Vec<_>>()[..]);
        assert!(p.is_empty() && p.pop().is_none() && p.top().is_none());
    }

    #[test]
    fn frames_left_are_dropped_once() {
        let counted = Rc::new(());
        let mut p = Pending::new();
        for _ in 0..(INLINE + 10) {
            p.push(Rc::clone(&counted));
        }
        drop(p.pop());
        assert_eq!(Rc::strong_count(&counted), INLINE + 10);
        drop(p);
        assert_eq!(Rc::strong_count(&counted), 1);
    }
}
