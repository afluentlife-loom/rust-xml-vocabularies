//! The CL engine's IR as the actions build it, before the exporter writes
//! it: an s-expression. Only what the reader's IR holds is modelled.
//!
//! The one CL identity to keep in mind: the empty list IS NIL, so a list
//! built empty ([`Sx::List`] of nothing) is written as NIL is.

/// One s-expression of the IR.
#[derive(Clone, Debug, PartialEq)]
pub enum Sx {
    /// NIL, the empty list.
    Nil,
    /// T.
    T,
    /// A keyword, by its lower-case name (`:sequence` is `Kw("sequence")`).
    Kw(&'static str),
    /// The symbol CL:* (a wildcard).
    Star,
    Str(String),
    /// An integer, as its decimal digits (normalised: no leading zeros).
    Int(String),
    /// An xs:decimal (a ratio or an xpath-decimal), as the exporter's
    /// RATIONAL->DECIMAL-STRING writes it, and its SCALE, the digits after
    /// the point as written (the engine's XPATH-DECIMAL keeps it, and its
    /// XQueryX writes it: cl plan-0573, `5.00' — EMIT-DECIMAL-LEXICAL).
    Dec(String, usize),
    /// A double-float.
    Dbl(f64),
    /// A variable's name: a symbol in the namespace URI ("" for none).
    Var(String, String),
    List(Vec<Sx>),
    /// A dotted pair.
    Pair(Box<Sx>, Box<Sx>),
}

impl Sx {
    pub fn str(s: impl Into<String>) -> Sx {
        Sx::Str(s.into())
    }

    /// (KW . ARGS)
    pub fn form(kw: &'static str, args: Vec<Sx>) -> Sx {
        let mut v = Vec::with_capacity(args.len() + 1);
        v.push(Sx::Kw(kw));
        v.extend(args);
        Sx::List(v)
    }

    pub fn pair(a: Sx, b: Sx) -> Sx {
        Sx::Pair(Box::new(a), Box::new(b))
    }

    /// A list, NIL when empty.
    pub fn list(v: Vec<Sx>) -> Sx {
        if v.is_empty() {
            Sx::Nil
        } else {
            Sx::List(v)
        }
    }

    /// cl plan-0649 (the engine's ENCLOSED-CONTENT-ITEM, cl plan-0631):
    /// SELF, the whole of an enclosed expression in an element
    /// constructor's content, as the content item it is — an element
    /// constructor as the one-member (:sequence SELF), anything else as
    /// itself. The mark keeps an element an enclosed expression BUILDS apart
    /// from a nested direct constructor's, which reads to the same :element:
    /// XQuery 3.1 §3.9.1.3 Content places the nested one (Step 1d) and
    /// copies the enclosed one under the copy-namespaces mode (Step 1e), and
    /// a computed element constructor's content `is processed in exactly the
    /// same way as an enclosed expression' (XQuery 3.1 §3.9.3.1).
    pub fn enclosed_content_item(self) -> Sx {
        if self.is_form("element") {
            Sx::form("sequence", vec![self])
        } else {
            self
        }
    }

    /// The element constructor a content item marked by
    /// [`Sx::enclosed_content_item`] encloses, or None (the engine's
    /// ENCLOSED-ELEMENT-FORM).
    pub fn enclosed_element(&self) -> Option<&Sx> {
        match self {
            Sx::List(v) if v.len() == 2 && v[0] == Sx::Kw("sequence") && v[1].is_form("element") => Some(&v[1]),
            _ => None,
        }
    }

    /// The nesting of lists and pairs (an atom 1), counted without
    /// recursing.
    pub fn depth(&self) -> usize {
        let mut open = vec![(self, 1)];
        let mut deepest = 0;
        while let Some((x, d)) = open.pop() {
            deepest = deepest.max(d);
            match x {
                Sx::List(v) => open.extend(v.iter().map(|c| (c, d + 1))),
                Sx::Pair(a, b) => open.extend([(&**a, d + 1), (&**b, d + 1)]),
                _ => {}
            }
        }
        deepest
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Sx::Nil) || matches!(self, Sx::List(v) if v.is_empty())
    }

    /// The items of a proper list (NIL's none).
    pub fn items(&self) -> &[Sx] {
        match self {
            Sx::List(v) => v,
            _ => &[],
        }
    }

    /// The keyword this list is headed by.
    pub fn head(&self) -> Option<&'static str> {
        match self {
            Sx::List(v) => match v.first() {
                Some(Sx::Kw(k)) => Some(k),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn is_form(&self, kw: &str) -> bool {
        self.head() == Some(kw)
    }

    /// GETF over the list's items after the first SKIP.
    pub fn getf(&self, skip: usize, key: &str) -> Option<&Sx> {
        let items = self.items();
        let mut i = skip;
        while i + 1 < items.len() {
            if matches!(items[i], Sx::Kw(k) if k == key) {
                return Some(&items[i + 1]);
            }
            i += 2;
        }
        None
    }
}

/// A keyword's name as a &'static str: the IR's keywords are a small,
/// fixed vocabulary, interned once each.
pub fn leak(s: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::Mutex;
    static SET: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut g = SET.lock().unwrap();
    let set = g.get_or_insert_with(HashSet::new);
    if let Some(k) = set.get(s) {
        return k;
    }
    let k: &'static str = Box::leak(s.to_string().into_boxed_str());
    set.insert(k);
    k
}
