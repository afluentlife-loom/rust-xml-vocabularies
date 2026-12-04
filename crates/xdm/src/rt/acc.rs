//! xsl:accumulator (XSLT 3.0 §18.2), the non-streaming form — the Rust
//! tier's step 45. A child module of `rt`.
//!
//! An accumulator is a value threaded through a document in document
//! order: at each node its start-phase rule (the LAST declared rule whose
//! pattern matches) moves the value, which is then `accumulator-before` at
//! that node; after the node's children, its end-phase rule moves it again,
//! giving `accumulator-after`. Attribute and namespace nodes are not
//! visited (§18.2.3). The engine's accumulators.lisp is the model, case for
//! case: one walk per accumulator and document, lazily on the first read,
//! its tables cached for the transformation.
//!
//! A rule's or the initial value's error is HELD BACK (§18.2.5): the running
//! value becomes that error, which a later rule does not replace, and a read
//! that lands on it raises it — except XTDE3400, a rule reading its own
//! accumulator at a node the walk has not reached, which is raised at once.

use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// Which phase a rule fires in, and which value a read asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccPhase {
    Start,
    End,
}

/// One accumulator as the compiled stylesheet declares it: its initial
/// value (the document node as the focus) and its rules in declaration
/// order, each a matcher and a value function of ($value, focus).
pub struct AccDef<'a, 'd> {
    pub initial: &'a dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
    pub rules: &'a [AccRule<'a, 'd>],
}

pub struct AccRule<'a, 'd> {
    pub phase: AccPhase,
    pub matches: &'a dyn Fn(NodeRef<'d>) -> XdmResult<bool>,
    pub value: &'a dyn Fn(&Focus<'d>, Seq<'d>) -> XdmResult<Seq<'d>>,
}

/// A value, or the error it became (held back).
type AccVal<'d> = Result<Seq<'d>, XdmError>;

#[derive(Default)]
struct Tables<'d> {
    before: HashMap<usize, AccVal<'d>>,
    after: HashMap<usize, AccVal<'d>>,
    running: bool,
}

/// The accumulators' tables for one transformation: (accumulator id,
/// document) → the node-indexed before and after values.
#[derive(Default)]
pub struct AccCache<'d> {
    tables: RefCell<HashMap<(usize, usize), Tables<'d>>>,
    /// The copies that keep their originals' values (XSLT 3.0 §18.4), by
    /// their document: the copy's top node and the node it is a copy of.
    copies: RefCell<HashMap<usize, Vec<(NodeRef<'d>, NodeRef<'d>)>>>,
}

impl<'d> AccCache<'d> {
    /// COPY is a deep copy of ORIGINAL, and has its accumulators' values.
    pub fn copied(&self, copy: NodeRef<'d>, original: NodeRef<'d>) {
        self.copies.borrow_mut().entry(doc_key(copy)).or_default().push((copy, original));
    }

    /// The node whose values N has: N, or the node N is a copy of.
    fn original(&self, mut n: NodeRef<'d>) -> NodeRef<'d> {
        let copies = self.copies.borrow();
        'copy: while let Some(made) = copies.get(&doc_key(n)) {
            // below a copy's top: the same way down from the original
            let mut way = Vec::new();
            let mut at = n;
            loop {
                if let Some((_, o)) = made.iter().find(|(c, _)| c.is_same(&at)) {
                    let mut to = *o;
                    for k in way.iter().rev() {
                        match to.children().nth(*k) {
                            Some(c) => to = c,
                            None => return n,
                        }
                    }
                    n = to;
                    continue 'copy;
                }
                let Some(p) = at.parent() else { break };
                way.push(p.children().position(|c| c.is_same(&at)).unwrap_or(0));
                at = p;
            }
            // above a snapshot's: as far above the original
            for (c, o) in made {
                let (mut c, mut o) = (*c, *o);
                while let (Some(cp), Some(op)) = (c.parent(), o.parent()) {
                    (c, o) = (cp, op);
                    if c.is_same(&n) {
                        n = o;
                        continue 'copy;
                    }
                }
            }
            return n;
        }
        n
    }
}

/// Which accumulators apply to the tree the initial match selection came
/// from (§18.2.2): every one, or the ids the initial mode's xsl:mode names
/// in use-accumulators — none when there is no xsl:mode declaration.
#[derive(Clone, Copy, Debug)]
pub enum AccApplicable {
    All,
    Only(&'static [usize]),
}

fn doc_key(node: NodeRef<'_>) -> usize {
    node.document() as *const Document as usize
}

/// fn:accumulator-before / fn:accumulator-after (XSLT 3.0 §18.2.6): the
/// value of accumulator ID at the context node. XTDE3350 with no context
/// item; XTTE3360 for a non-node, an attribute or a namespace node;
/// XTDE3362 when RESTRICT names the node's tree — the initial match
/// selection's, or one xsl:source-document read — and the accumulator is
/// not among those applicable to it.
pub fn accumulator_value<'d>(
    cache: &AccCache<'d>,
    id: usize,
    def: &AccDef<'_, 'd>,
    focus: &Focus<'d>,
    phase: AccPhase,
    restrict: &[(usize, AccApplicable)],
    what: &str,
) -> XdmResult<Seq<'d>> {
    let item = focus
        .item
        .as_ref()
        .ok_or_else(|| XdmError::new("XTDE3350", format!("{what}: there is no context item")))?;
    let node = match item {
        Item::Node(n) if n.kind() != NodeKind::Attribute => cache.original(*n), // the kernel has no namespace nodes
        _ => {
            return Err(XdmError::new(
                "XTTE3360",
                format!("{what}: the context item is not a node (or is an attribute/namespace node)"),
            ))
        }
    };
    // the innermost restriction on this node's tree, if any: the initial
    // match selection's (the initial mode's use-accumulators) or an
    // xsl:source-document's own use-accumulators — none by default there
    if let Some((_, applicable)) = restrict.iter().rev().find(|(doc, _)| *doc == doc_key(node)) {
        if let AccApplicable::Only(ids) = applicable {
            if !ids.contains(&id) {
                return Err(XdmError::new(
                    "XTDE3362",
                    format!("{what}: the accumulator is not applicable to the tree containing the context item"),
                ));
            }
        }
    }
    let key = (id, doc_key(node));
    let present = cache.tables.borrow().contains_key(&key);
    if !present {
        walk(cache, key, def, node)?;
    }
    let tables = cache.tables.borrow();
    let t = tables.get(&key).expect("walked");
    let table = if phase == AccPhase::Start { &t.before } else { &t.after };
    match table.get(&node.document_order()) {
        Some(Ok(v)) => Ok(v.clone()),
        Some(Err(e)) => Err(e.clone()),
        None if t.running => Err(XdmError::new("XTDE3400", format!("{what}: the accumulator depends on its own value"))),
        None => Err(XdmError::new("XTDE3350", format!("{what}: the accumulator has no value at this node"))),
    }
}

/// The value SOURCE produces from VALUE, or the error it raised held back.
/// A value already poisoned stays so; XTDE3400 is not held back.
fn step<'d>(value: AccVal<'d>, source: impl FnOnce(Seq<'d>) -> XdmResult<Seq<'d>>) -> XdmResult<AccVal<'d>> {
    match value {
        Err(e) => Ok(Err(e)),
        Ok(v) => match source(v) {
            Ok(n) => Ok(Ok(n)),
            Err(e) if e.code == "XTDE3400" => Err(e),
            Err(e) => Ok(Err(e)),
        },
    }
}

fn walk<'d>(cache: &AccCache<'d>, key: (usize, usize), def: &AccDef<'_, 'd>, any: NodeRef<'d>) -> XdmResult<()> {
    cache.tables.borrow_mut().insert(key, Tables { running: true, ..Default::default() });
    let root = any.document().root_ref();
    let result = (|| -> XdmResult<()> {
        let mut value: AccVal<'d> = step(Ok(Vec::new()), |_| (def.initial)(&Focus::of_node(root)))?;
        visit(cache, key, def, root, &mut value)
    })();
    match result {
        Ok(()) => {
            if let Some(t) = cache.tables.borrow_mut().get_mut(&key) {
                t.running = false;
            }
            Ok(())
        }
        Err(e) => {
            // an error that escaped the walk forgets it, so the next read
            // recomputes and raises it again (the engine's reading)
            cache.tables.borrow_mut().remove(&key);
            Err(e)
        }
    }
}

fn fire<'d>(def: &AccDef<'_, 'd>, node: NodeRef<'d>, phase: AccPhase, value: &mut AccVal<'d>) -> XdmResult<()> {
    let mut winner = None;
    for rule in def.rules {
        if rule.phase == phase && (rule.matches)(node)? {
            winner = Some(rule);
        }
    }
    if let Some(rule) = winner {
        let current = std::mem::replace(value, Ok(Vec::new()));
        *value = step(current, |v| (rule.value)(&Focus::of_node(node), v))?;
    }
    Ok(())
}

/// The accumulator's rules fired over NODE and its descendants in document
/// order — each node's start phase before its children, its end phase
/// after — the walk's pending children on the kernel's worklist, not the
/// stack (cl plan-0637: the recursion died at 37,161 nested elements
/// natively).
fn visit<'d>(cache: &AccCache<'d>, key: (usize, usize), def: &AccDef<'_, 'd>, node: NodeRef<'d>, value: &mut AccVal<'d>) -> XdmResult<()> {
    node.walk(|v| {
        let (node, phase) = match v {
            Visit::Enter(n) => (n, AccPhase::Start),
            Visit::Leave(n) => (n, AccPhase::End),
        };
        fire(def, node, phase, value)?;
        if let Some(t) = cache.tables.borrow_mut().get_mut(&key) {
            let table = if phase == AccPhase::Start { &mut t.before } else { &mut t.after };
            table.insert(node.document_order(), value.clone());
        }
        Ok(true)
    })
}
