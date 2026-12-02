//! cl plan-0517 (decision 849; cl plan-0491 R4): the Selvedge slice of the
//! XQuery Update Facility 3.0 in this port — `replace value of node L with
//! E' (XQUF 3.0 §5.3.2) evaluated into a pending update list (XQUF 3.0
//! §2.1) and applied after the evaluation (XQUF 3.0 §2.5), ALL OR NOTHING,
//! by the receiver ([`crate::pul`]). cl plan-0534 (decision 877) adds copy
//! modify and transform with (XQUF 3.0 §5.6, XQUF 3.0 §5.7): fresh
//! parentless copies, each modify clause's own list applied to them alone by
//! the same receiver ([`copy_modify`]). cl plan-0573 (decision 959) every
//! other form: [`insert`], [`delete`], [`replace_node`], [`rename`],
//! [`invoke_updating`] and the updating functions, [`put`] — the put's
//! storage the host's writer's (xdm::host), refused by name without one.
//!
//! THE BRIDGE (cl plan-0477 F3) between what XPath reads, an
//! [`xdm::Document`], and what the receiver edits, an [`XNode`]: each
//! target's ADDRESS is taken from its xdm node — its base the root of its
//! tree, the child path to it from there (every child kind counted), an
//! attribute's name, the node kind — so the list an evaluation builds is
//! the receiver's own form, version 2, as the CL engine's pul-wire writes
//! it (a base the host holds naming its index, any other carrying its
//! tree); and after the list has applied, a Document is built back from
//! each edited tree (its XML written and parsed at the document's URI) for
//! every later read. Before any edit the receiver checks each base against
//! the state the list was computed against (its digest: the LIVE-TARGET
//! check), each address, and upd:compatibilityCheck's XUDY0017 (XQUF 3.0
//! §8.2.1); the edits reach the host's trees only once every one has held.
//!
//! THE TWO CALLS (decision 795): [`XQueryUpdate`] is read with the external
//! variables its host declares and evaluated with their values — never
//! interpolated into its text — to a [`PendingUpdateList`], nothing edited;
//! [`PendingUpdateList::apply`] is the second call.
//!
//! THE DEVICE (decision 796) is UNTYPED ONLY: a document this port edits
//! carries no type annotations, so upd:removeType (XQUF 3.0 §8.2.5) and
//! upd:setToUntyped (XQUF 3.0 §8.2.6), which XQUF 3.0 §8.1.9 and XQUF 3.0
//! §8.1.10 ask after each edit, change nothing; and an attribute is an ID
//! by its NAME alone (xml:id, XDM 3.1 §6.3.1's `always true for attributes
//! named xml:id'), before an edit and after it.

use crate::ctx::Cx;
use xdm::builder::Builder;
use xdm::tree::QName;
use crate::json::Json;
use crate::plan::Expr;
use crate::pul::{canonical_text, Address, Base, Name, Primitive, Pul, PulError, XNode};
use std::rc::Rc;
use xdm::rt::{Item, Seq};
use xdm::{Document, NodeKind, NodeRef, XdmError, XdmResult};

/// XQUF 3.0 §8.1's twelve primitives (cl plan-0573: every one an
/// evaluation adds; until it replaceValue and replaceElementContent alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// upd:insertBefore (XQUF 3.0 §8.1.1).
    InsertBefore,
    /// upd:insertAfter (XQUF 3.0 §8.1.2).
    InsertAfter,
    /// upd:insertInto (XQUF 3.0 §8.1.3).
    InsertInto,
    /// upd:insertIntoAsFirst (XQUF 3.0 §8.1.4).
    InsertIntoAsFirst,
    /// upd:insertIntoAsLast (XQUF 3.0 §8.1.5).
    InsertIntoAsLast,
    /// upd:insertAttributes (XQUF 3.0 §8.1.6).
    InsertAttributes,
    /// upd:delete (XQUF 3.0 §8.1.7).
    Delete,
    /// upd:replaceNode (XQUF 3.0 §8.1.8).
    ReplaceNode,
    /// upd:replaceValue (XQUF 3.0 §8.1.9): an attribute's, text's,
    /// comment's or processing instruction's value.
    ReplaceValue,
    /// upd:replaceElementContent (XQUF 3.0 §8.1.10): an element's children
    /// replaced by one text node, or by none.
    ReplaceElementContent,
    /// upd:rename (XQUF 3.0 §8.1.11).
    Rename,
    /// upd:put (XQUF 3.0 §8.1.12).
    Put,
}

impl Kind {
    /// XQUF 3.0 §8.1's name, which the list's form writes.
    pub fn name(self) -> &'static str {
        match self {
            Kind::InsertBefore => "insertBefore",
            Kind::InsertAfter => "insertAfter",
            Kind::InsertInto => "insertInto",
            Kind::InsertIntoAsFirst => "insertIntoAsFirst",
            Kind::InsertIntoAsLast => "insertIntoAsLast",
            Kind::InsertAttributes => "insertAttributes",
            Kind::Delete => "delete",
            Kind::ReplaceNode => "replaceNode",
            Kind::ReplaceValue => "replaceValue",
            Kind::ReplaceElementContent => "replaceElementContent",
            Kind::Rename => "rename",
            Kind::Put => "put",
        }
    }

    /// An insert expression's POSITION (the reader's keyword: XQUF 3.0
    /// §5.1's InsertExprTargetChoice) as the primitive it adds.
    pub fn of_position(position: &str) -> Option<Kind> {
        Some(match position {
            "into" => Kind::InsertInto,
            "as-first" => Kind::InsertIntoAsFirst,
            "as-last" => Kind::InsertIntoAsLast,
            "before" => Kind::InsertBefore,
            "after" => Kind::InsertAfter,
            _ => return None,
        })
    }

    fn into(self) -> bool {
        matches!(self, Kind::InsertInto | Kind::InsertIntoAsFirst | Kind::InsertIntoAsLast)
    }
}

/// One primitive an evaluation added, its target still a node of the trees
/// it read.
#[derive(Clone, Debug)]
pub struct Pending<'d> {
    pub kind: Kind,
    pub target: NodeRef<'d>,
    /// replaceValue: the new string value. replaceElementContent: the text
    /// node's content, None for no text node. put: the resolved URI.
    pub string: Option<String>,
    /// The nodes an insert or replaceNode carries (XQUF 3.0 §5.1's $alist
    /// or $clist, children and attributes of the insertion's holder).
    pub content: Vec<NodeRef<'d>>,
    /// rename: the new name.
    pub name: Option<Name>,
    /// put: its $params' adaptive serialization (cl pul-wire PARAMS-JSON),
    /// None for none.
    pub params: Option<String>,
}

impl<'d> Pending<'d> {
    fn new(kind: Kind, target: NodeRef<'d>) -> Pending<'d> {
        Pending { kind, target, string: None, content: Vec::new(), name: None, params: None }
    }
}

/// P added to the pending update list in force (upd:mergeUpdates, XQUF
/// 3.0 §8.2.2: `a single pending update list containing all the update
/// primitives from both lists'); outside an updating evaluation, refused.
fn add<'d>(p: Pending<'d>, cx: &Cx<'_, 'd>) -> XdmResult<()> {
    match cx.dynx().updates.borrow_mut().as_mut() {
        Some(list) => {
            list.push(p);
            Ok(())
        }
        None => Err(crate::plan::not_yet_error(crate::plan::XQUF_EVAL.0, format!("{} evaluated outside an updating evaluation (XQUF 3.0 §2.5)", p.kind.name()))),
    }
}

/// The one node of a target expression's VALUE: Ok(None) for the empty
/// sequence (the caller raises XUDY0027), Err(()) for more than one item
/// or one that is no node (CL's SINGLE-TARGET `:many').
fn single<'d>(value: &Seq<'d>) -> Result<Option<NodeRef<'d>>, ()> {
    match value.as_slice() {
        [] => Ok(None),
        [Item::Node(n)] => Ok(Some(*n)),
        _ => Err(()),
    }
}

/// XQUF 3.0 §5.1's insertion sequence (CL's INSERTION-SEQUENCE): `SourceExpr
/// is evaluated as though it were an enclosed expression in an element
/// constructor … If the insertion sequence contains a document node, the
/// document node is replaced in the insertion sequence by its children. If
/// the insertion sequence contains an attribute node following a node that
/// is not an attribute node, a type error is raised [err:XUTY0004].' The
/// order is checked on VALUE as evaluated (XUTY0004, not the constructor's
/// XQTY0024), and two attributes of one name are XUDY0021 (XQUF 3.0 §8.2.3's
/// constraint, not the constructor's XQDY0025); the content is then an
/// element constructor's under the module's copy-namespaces and
/// construction modes (COPY_NS, TYPED: preserve), the holder's attributes
/// and children $alist and $clist. Answers (ALIST, CLIST, WRITTEN), WRITTEN
/// the attributes as evaluated, whose names the conflict checks read.
fn insertion_sequence<'d>(value: Seq<'d>, copy_ns: (bool, bool), typed: bool, cx: &Cx<'_, 'd>) -> XdmResult<(Vec<NodeRef<'d>>, Vec<NodeRef<'d>>, Vec<NodeRef<'d>>)> {
    let mut seen_other = false;
    let mut written = Vec::new();
    for item in &value {
        match item {
            Item::Node(n) if n.kind() == NodeKind::Attribute => {
                if seen_other {
                    return Err(XdmError::new("XUTY0004", "the insertion sequence holds an attribute after a node that is not one"));
                }
                let q = n.name().expect("a named attribute");
                if written.iter().any(|w: &NodeRef<'d>| w.name().is_some_and(|x| x.same_expanded(q))) {
                    return Err(XdmError::new("XUDY0021", format!("the insertion sequence holds two attributes named {}", q.local)));
                }
                written.push(*n);
            }
            _ => seen_other = true,
        }
    }
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.start_element(QName::new(None, None, "insertion"));
    let (mut started, mut attrs) = (false, Vec::new());
    crate::xqeval::add_content_typed(&mut b, value, true, &mut started, &mut attrs, copy_ns, "", typed)?;
    b.end_element();
    let holder = match crate::xqeval::finish(b, cx)?.into_iter().next() {
        Some(Item::Node(h)) => h,
        _ => return Err(XdmError::new("XDMK0001", "an insertion sequence built to no holder")),
    };
    Ok((holder.attributes().collect(), holder.children().collect(), written))
}

/// The binding PREFIX has in HOLDER's in-scope namespaces (xml's always),
/// None when it has none.
fn bound<'a>(holder: NodeRef<'a>, prefix: &str) -> Option<String> {
    if prefix == "xml" {
        return Some(crate::plan::XML_NS.to_string());
    }
    crate::pul::in_scope_of(holder).into_iter().find(|(p, _)| p == prefix).map(|(_, u)| u)
}

/// XQUF 3.0 §5.1 (and XQUF 3.0 §5.3.1 for a replaced attribute; CL's
/// REFUSE-CONFLICTING-BINDINGS): `No attribute node in $alist may have a
/// QName whose implied namespace binding conflicts with a namespace binding
/// in the "namespaces" property of [HOLDER] [err:XUDY0023]. Multiple
/// attribute nodes in $alist may not have QNames whose implied namespace
/// bindings conflict with each other [err:XUDY0024].' An unprefixed
/// attribute name implies no binding.
fn refuse_conflicting_bindings(attributes: &[NodeRef<'_>], holder: Option<NodeRef<'_>>) -> XdmResult<()> {
    let mut implied: Vec<(String, String)> = Vec::new();
    for a in attributes {
        let q = a.name().expect("a named attribute");
        let prefix = q.prefix.as_deref().unwrap_or("");
        let uri = q.namespace.as_deref().unwrap_or("");
        if prefix.is_empty() {
            continue;
        }
        if let Some(b) = holder.and_then(|h| bound(h, prefix)) {
            if b != uri {
                return Err(XdmError::new("XUDY0023", format!("attribute prefix {prefix} binds {uri} where the element binds {b}")));
            }
        }
        if let Some((_, other)) = implied.iter().find(|(p, _)| p == prefix) {
            if other != uri {
                return Err(XdmError::new("XUDY0024", format!("two attributes bind prefix {prefix} to {other} and {uri}")));
            }
        }
        implied.push((prefix.to_string(), uri.to_string()));
    }
    Ok(())
}

/// XQUF 3.0 §5.1 Insert (CL's EVAL-XQUF-INSERT): the insertion sequence,
/// then the target — XUDY0027 for none; into, `a single element or
/// document node' (XUTY0005); before or after, `a single element, text,
/// comment, or processing instruction node' (XUTY0006) with a parent
/// (XUDY0029) — then $alist's: into an element (XUTY0022), before or after
/// a child of an element (XUDY0030), its bindings checked, an
/// insertAttributes added before the insert's own primitive over $clist.
pub fn insert<'d>(kind: Kind, source: &Expr, target: &Expr, copy_ns: (bool, bool), typed: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let (alist, clist, written) = insertion_sequence(source.eval(cx)?, copy_ns, typed, cx)?;
    let target = match single(&target.eval(cx)?) {
        Ok(None) => return Err(XdmError::new("XUDY0027", "the target of an insert expression is the empty sequence")),
        Ok(Some(n)) => Some(n),
        Err(()) => None,
    };
    let kind_of = target.map(|t| t.kind());
    if kind.into() {
        if !matches!(kind_of, Some(NodeKind::Element | NodeKind::Document)) {
            return Err(XdmError::new("XUTY0005", "the target of insert … into is not a single element or document node"));
        }
    } else {
        if !matches!(kind_of, Some(NodeKind::Element | NodeKind::Text | NodeKind::Comment | NodeKind::ProcessingInstruction)) {
            return Err(XdmError::new("XUTY0006", "the target of insert … before or after is not a single element, text, comment or processing-instruction node"));
        }
        if target.and_then(|t| t.parent()).is_none() {
            return Err(XdmError::new("XUDY0029", "the target of insert … before or after has no parent"));
        }
    }
    let t = target.expect("judged above");
    if !alist.is_empty() {
        if kind.into() {
            if t.kind() != NodeKind::Element {
                return Err(XdmError::new("XUTY0022", "attributes are inserted into a document node"));
            }
        } else if t.parent().map(|p| p.kind()) != Some(NodeKind::Element) {
            return Err(XdmError::new("XUDY0030", "attributes are inserted before or after a child of a document node"));
        }
        let holder = if kind.into() { t } else { t.parent().expect("a parent") };
        refuse_conflicting_bindings(&written, Some(holder))?;
        add(Pending { content: alist, ..Pending::new(Kind::InsertAttributes, holder) }, cx)?;
    }
    if !clist.is_empty() {
        add(Pending { content: clist, ..Pending::new(kind, t) }, cx)?;
    }
    Ok(Vec::new())
}

/// XQUF 3.0 §5.2 Delete (CL's EVAL-XQUF-DELETE): `The result must be a
/// sequence of zero or more nodes; otherwise a type error is raised
/// [err:XUTY0007]. … If any node in $tlist has no parent, it is removed
/// from $tlist'.
pub fn delete<'d>(target: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let items = target.eval(cx)?;
    if !items.iter().all(|i| matches!(i, Item::Node(_))) {
        return Err(XdmError::new("XUTY0007", "the target of a delete expression is not a sequence of nodes"));
    }
    for i in items {
        if let Item::Node(n) = i {
            if n.parent().is_some() {
                add(Pending::new(Kind::Delete, n), cx)?;
            }
        }
    }
    Ok(Vec::new())
}

/// The target of a replace expression (XQUF 3.0 §5.3.1, XQUF 3.0 §5.3.2;
/// CL's REPLACE-TARGET): XUDY0027 for the empty sequence, XUTY0008 unless a
/// single element, attribute, text, comment or processing instruction node.
fn replace_target<'d>(value: &Seq<'d>) -> XdmResult<NodeRef<'d>> {
    match single(value) {
        Ok(None) => Err(XdmError::new("XUDY0027", "the target of a replace expression is the empty sequence")),
        Ok(Some(n)) if matches!(n.kind(), NodeKind::Element | NodeKind::Attribute | NodeKind::Text | NodeKind::Comment | NodeKind::ProcessingInstruction) => Ok(n),
        _ => Err(XdmError::new("XUTY0008", "the target of a replace expression is not a single element, attribute, text, comment or processing-instruction node")),
    }
}

/// XQUF 3.0 §5.3.1 Replacing a Node (CL's EVAL-XQUF-REPLACE-NODE): the
/// replacement as an insertion sequence, then the target (XUDY0009 without
/// a parent); an attribute by attributes alone (XUTY0011, its bindings
/// checked against its parent's), any other node by no attribute
/// (XUTY0010).
pub fn replace_node<'d>(target: &Expr, with: &Expr, copy_ns: (bool, bool), typed: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let (alist, clist, written) = insertion_sequence(with.eval(cx)?, copy_ns, typed, cx)?;
    let t = replace_target(&target.eval(cx)?)?;
    let Some(parent) = t.parent() else { return Err(XdmError::new("XUDY0009", "the target of a replace expression has no parent")) };
    if t.kind() == NodeKind::Attribute {
        if !clist.is_empty() {
            return Err(XdmError::new("XUTY0011", "an attribute is replaced by nodes that are not attributes"));
        }
        refuse_conflicting_bindings(&written, Some(parent))?;
    } else if !alist.is_empty() {
        return Err(XdmError::new("XUTY0010", "a node that is not an attribute is replaced by attributes"));
    }
    add(Pending { content: if alist.is_empty() { clist } else { alist }, ..Pending::new(Kind::ReplaceNode, t) }, cx)?;
    Ok(Vec::new())
}

/// The refusal of a list whose target is in no document the host holds
/// live ([`XQueryUpdate::evaluate`]): a node the query constructed, or a
/// tree the host did not hand.
pub const TARGET_NOT_LIVE: &str = "xquf-target-not-live";

/// XQUF 3.0 §5.3.2 Replacing the Value of a Node: `The expression following
/// the keyword with is evaluated as though it were the content expression
/// of a text node constructor' (TEXT, that constructor) — then the target,
/// as the CL engine's EVAL-XQUF-REPLACE-VALUE orders them; the primitive
/// added to the evaluation's list, the empty sequence returned.
pub fn replace_value<'d>(target: &Expr, text: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    if cx.dynx().updates.borrow().is_none() {
        return Err(crate::plan::not_yet_error(crate::plan::XQUF_EVAL.0, "replace value of node evaluated outside an updating evaluation (XQUF 3.0 §2.5)"));
    }
    let text = match text.eval(cx)?.first() {
        Some(Item::Node(n)) => Some(n.string_value()),
        _ => None,
    };
    let node = replace_target(&target.eval(cx)?)?;
    let (kind, string) = if node.kind() == NodeKind::Element {
        (Kind::ReplaceElementContent, text)
    } else {
        let string = text.unwrap_or_default();
        // `If $target is a comment node, and $string contains two adjacent
        // hyphens or ends with a hyphen, a dynamic error is raised
        // [err:XQDY0072]. If $target is a processing instruction node, and
        // $string contains the substring "?>", a dynamic error is raised
        // [err:XQDY0026].'
        if node.kind() == NodeKind::Comment && (string.contains("--") || string.ends_with('-')) {
            return Err(XdmError::new("XQDY0072", "a comment's new value holds `--' or ends with `-'"));
        }
        if node.kind() == NodeKind::ProcessingInstruction && string.contains("?>") {
            return Err(XdmError::new("XQDY0026", "a processing instruction's new value holds `?>'"));
        }
        (Kind::ReplaceValue, Some(string))
    };
    add(Pending { string, ..Pending::new(kind, node) }, cx)?;
    Ok(Vec::new())
}

/// XQUF 3.0 §5.4 Rename (CL's EVAL-XQUF-RENAME): the target, then the new
/// name — XUDY0027 for no target, XUTY0012 unless a single element,
/// attribute or processing instruction — `the result of evaluating
/// NewNameExpr as though it were the name expression of a computed element
/// constructor' (an attribute's, a processing instruction's target), read
/// in SCOPE with DEFAULT_NS the default element namespace. `If the
/// namespace binding of $QName conflicts with any namespace binding in the
/// namespaces property of $target' (an attribute's parent's), XUDY0023: an
/// unprefixed attribute name binds nothing; an element name's implied
/// binding is its prefix, `or absence thereof', with its URI.
pub fn rename<'d>(target: &Expr, name: &Expr, scope: &[(String, String)], default_ns: &str, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let target = single(&target.eval(cx)?);
    let value = name.eval(cx)?;
    let t = match target {
        Ok(None) => return Err(XdmError::new("XUDY0027", "the target of a rename expression is the empty sequence")),
        Ok(Some(n)) if matches!(n.kind(), NodeKind::Element | NodeKind::Attribute | NodeKind::ProcessingInstruction) => n,
        _ => return Err(XdmError::new("XUTY0012", "the target of a rename expression is not a single element, attribute or processing-instruction node")),
    };
    let new = match t.kind() {
        NodeKind::Element => {
            let q = crate::xqeval::element_name_of(value, scope, default_ns)?;
            Name { prefix: q.prefix.as_deref().unwrap_or("").to_string(), local: q.local.to_string(), uri: q.namespace.as_deref().unwrap_or("").to_string() }
        }
        NodeKind::Attribute => {
            let q = crate::xqeval::attribute_name_of(value, scope)?;
            Name { prefix: q.prefix.as_deref().unwrap_or("").to_string(), local: q.local.to_string(), uri: q.namespace.as_deref().unwrap_or("").to_string() }
        }
        _ => Name { prefix: String::new(), local: crate::xqeval::pi_target_of(value)?, uri: String::new() },
    };
    let holder = if t.kind() == NodeKind::Attribute { t.parent() } else { Some(t) };
    if let Some(h) = holder.filter(|_| t.kind() != NodeKind::ProcessingInstruction && (!new.prefix.is_empty() || t.kind() == NodeKind::Element)) {
        if let Some(b) = bound(h, &new.prefix).filter(|b| !b.is_empty() && *b != new.uri) {
            return Err(XdmError::new("XUDY0023", format!("renaming binds prefix {} to {} where {b} is bound", new.prefix, new.uri)));
        }
    }
    add(Pending { name: Some(new), ..Pending::new(Kind::Rename, t) }, cx)?;
    Ok(Vec::new())
}

/// XQUF 3.0 §5.5 Dynamic Updating Function Invocation (CL's
/// EVAL-XQUF-INVOKE-UPDATING): `evaluated like a dynamic function
/// invocation' (XQuery 3.1 §3.1.5.1: `If this yields a sequence consisting
/// of a single function with the same arity as the arity of the
/// ArgumentList, let F denote that function. Otherwise, a type error is
/// raised [err:XPTY0004]') — the function's body adds to the list in force,
/// and an updating function is called past XUDY0038, which `invoke
/// updating' exists to avoid.
pub fn invoke_updating<'d>(function: &Expr, arguments: &[Expr], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let items = function.eval(cx)?;
    let [f] = items.as_slice() else {
        return Err(XdmError::new("XPTY0004", format!("invoke updating's PrimaryExpr is {} items, not a single function", items.len())));
    };
    let mut values = Vec::with_capacity(arguments.len());
    for a in arguments {
        values.push(a.eval(cx)?);
    }
    crate::ctx::call_item(f, values, cx)
}

/// fn:put($node, $uri[, $params]) (XQUF 3.0 §6.1; CL's FN-PUT-NODE and
/// FN-PUT-URI): `If $node is not a document node or an element node, and
/// the implementation does not support fn:put on the given node kind, a
/// dynamic error is raised [err:FOUP0001]' (this port, as CL, puts
/// documents and elements); `If $uri is not a valid lexical representation
/// of the xs:anyURI type, a dynamic error is raised [err:FOUP0002]. If $uri
/// is a relative URI reference, it is resolved relative to the value of
/// the base URI property in the static context' — the node judged before
/// the URI is evaluated, $params last. The result is `an empty XDM instance
/// and a pending update list containing … upd:put($node,$uri,$params)'.
/// What the put STORES is the host's to do (xdm::host's writer): the
/// receiver serializes it once the list has applied.
pub fn put<'d>(node: &Expr, uri: &Expr, params: Option<&Expr>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let n = match single(&node.eval(cx)?) {
        Ok(Some(n)) if matches!(n.kind(), NodeKind::Document | NodeKind::Element) => n,
        _ => return Err(XdmError::new("FOUP0001", "fn:put stores a document or an element node")),
    };
    let value = uri.eval(cx)?;
    let string = match value.as_slice() {
        [Item::Atomic(a @ (xdm::AtomicValue::String(..) | xdm::AtomicValue::AnyUri(_)))] => Some(a.string_value()),
        _ => None,
    };
    let base = cx.dynx().base.borrow().clone();
    // fn:resolve-uri's (CL's FN-PUT-URI calls it): a failure is FOUP0002
    let resolved = string.as_deref().and_then(|s| crate::docs::resolve_uri(s, None, base.as_deref()).ok());
    let Some(resolved) = resolved else {
        return Err(XdmError::new("FOUP0002", format!("{string:?} is not a valid xs:anyURI")));
    };
    let params = match params {
        Some(p) => adaptive(p.eval(cx)?),
        None => None,
    };
    add(Pending { string: Some(resolved), params, ..Pending::new(Kind::Put, n) }, cx)?;
    Ok(Vec::new())
}

/// A put's $params as their adaptive serialization, with no XML
/// declaration (cl pul-wire PARAMS-JSON): what the list carries; None for
/// none.
fn adaptive(params: Seq<'_>) -> Option<String> {
    let item = params.into_iter().next()?;
    let pairs = [("method".to_string(), "adaptive".to_string()), ("omit-xml-declaration".to_string(), "yes".to_string())];
    crate::serfn::serialize_declared(&[item], &pairs).ok()
}

/// The namespace bindings primitive P creates, (element, prefix, URI) —
/// XQUF 3.0 §8.2.1: `upd:insertAttributes creates one namespace binding on
/// the $target element corresponding to the implied namespace binding of
/// the name of each attribute node in $content. upd:replaceNode creates one
/// … of each attribute node in $replacement. upd:rename creates a namespace
/// binding on $target, or on the parent (if any) of $target if $target is
/// an attribute node' (CL's PRIMITIVE-IMPLIED-BINDINGS).
fn implied_bindings<'d>(p: &Pending<'d>) -> Vec<(NodeRef<'d>, String, String)> {
    let of_attributes = |e: NodeRef<'d>| -> Vec<(NodeRef<'d>, String, String)> {
        p.content
            .iter()
            .filter_map(|a| a.name().filter(|q| q.prefix.as_deref().is_some_and(|x| !x.is_empty())).map(|q| (e, q.prefix.as_deref().unwrap_or("").to_string(), q.namespace.as_deref().unwrap_or("").to_string())))
            .collect()
    };
    match (p.kind, p.target.kind()) {
        (Kind::InsertAttributes, _) => of_attributes(p.target),
        (Kind::ReplaceNode, NodeKind::Attribute) => p.target.parent().map(of_attributes).unwrap_or_default(),
        (Kind::Rename, NodeKind::Element) => p.name.iter().map(|n| (p.target, n.prefix.clone(), n.uri.clone())).collect(),
        (Kind::Rename, NodeKind::Attribute) => match (&p.name, p.target.parent()) {
            (Some(n), Some(e)) if !n.prefix.is_empty() => vec![(e, n.prefix.clone(), n.uri.clone())],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// upd:compatibilityCheck (XQUF 3.0 §8.2.1; CL's COMPATIBILITY-CHECK) over
/// PENDING: `Two or more upd:rename primitives in $pul have the same target
/// node [err:XUDY0015]. Two or more upd:replaceNode primitives in $pul have
/// the same target node [err:XUDY0016]. Two or more upd:replaceValue
/// primitives in $pul have the same target node [err:XUDY0017]. Two or more
/// upd:replaceElementContent primitives in $pul have the same target node
/// [err:XUDY0017]. Two or more upd:put primitives in $pul have the same
/// $uri operand [err:XUDY0031]. Two or more primitives in $pul create
/// conflicting namespace bindings for the same element node
/// [err:XUDY0024].' What a try clause checks its own primitives by before it
/// returns them (XQUF 3.0 §7.5, cl plan-0534: XUDY0017 alone until cl
/// plan-0573); the receiver checks the whole list again before any edit.
pub fn compatibility_check(pending: &[Pending<'_>]) -> XdmResult<()> {
    for (kind, code, what) in [
        (Kind::Rename, "XUDY0015", "a node is the target of more than one rename expression"),
        (Kind::ReplaceNode, "XUDY0016", "a node is the target of more than one replace expression"),
        (Kind::ReplaceValue, "XUDY0017", "a node is the target of more than one replace value of expression"),
        (Kind::ReplaceElementContent, "XUDY0017", "an element is the target of more than one replace value of expression"),
    ] {
        let of: Vec<&Pending<'_>> = pending.iter().filter(|p| p.kind == kind).collect();
        if of.iter().enumerate().any(|(i, p)| of[..i].iter().any(|q| q.target.is_same(&p.target))) {
            return Err(XdmError::new(code, what));
        }
    }
    let puts: Vec<&Option<String>> = pending.iter().filter(|p| p.kind == Kind::Put).map(|p| &p.string).collect();
    if puts.iter().enumerate().any(|(i, u)| puts[..i].contains(u)) {
        return Err(XdmError::new("XUDY0031", "fn:put is called twice with one URI"));
    }
    let mut seen: Vec<(NodeRef<'_>, String, String)> = Vec::new();
    for p in pending {
        for (e, prefix, uri) in implied_bindings(p) {
            if uri.is_empty() {
                continue;
            }
            if let Some((_, _, other)) = seen.iter().find(|(f, q, _)| f.is_same(&e) && *q == prefix) {
                if *other != uri {
                    return Err(XdmError::new("XUDY0024", format!("two updates bind prefix {prefix} of one element to {other} and {uri}")));
                }
            }
            seen.push((e, prefix, uri));
        }
    }
    Ok(())
}

/// XQUF 3.0 §5.6 Step 1, a copy clause's copy (cl plan-0534; the CL
/// engine's EVAL-XQUF-COPY and COPY-FOR-MODIFY): `The result of evaluating
/// the source expression must be a single node [err:XUTY0013]. Let $node be
/// this single node. A new copy is made of $node and all nodes that have
/// $node as an ancestor' — built in the evaluation's arena, PARENTLESS and
/// of new identity: a document or element as a constructor copies content
/// (XQuery 3.1 §3.9.1.3), its namespaces as the module's copy-namespaces
/// mode says (PRESERVE), the static base URI its own; an attribute, text,
/// comment or processing instruction as itself; a namespace node as the
/// namespace constructor makes one. Nothing typed survives: the arena's
/// trees carry no type annotations (the untyped device, decision 796).
pub fn copy<'d>(source: &Expr, preserve: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let node = match source.eval(cx)?.as_slice() {
        [Item::Node(n)] => *n,
        _ => return Err(XdmError::new("XUTY0013", "a copy clause's source is not a single node")),
    };
    let mut b = Builder::new();
    match node.kind() {
        NodeKind::Namespace => {
            let prefix = node.name().map(|q| q.local.to_string()).unwrap_or_default();
            return crate::xqeval::namespace_node(&prefix, &node.string_value(), cx);
        }
        NodeKind::Document => {
            crate::xqeval::copy_into(&mut b, node, preserve, "", &[]);
            if let Some(base) = cx.dynx().base.borrow().as_deref() {
                b.set_base_uri(base);
            }
            b.refusal()?;
            let arena = cx.dynx().arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena to construct a node in"))?;
            return Ok(vec![Item::Node(arena.alloc(b.finish()).root_ref())]);
        }
        NodeKind::Element => {
            b.set_sequence_mode(true);
            crate::xqeval::copy_into(&mut b, node, preserve, "", &[]);
            crate::xqeval::finish_element(b, cx)
        }
        _ => {
            b.set_sequence_mode(true);
            xdm::rt::copy_node(&mut b, node);
            crate::xqeval::finish(b, cx)
        }
    }
}

/// XQUF 3.0 §5.6 Steps 2 and 3, a copy modify's modify and return clauses
/// (cl plan-0534; the CL engine's EVAL-XQUF-MODIFY), the copies the values
/// of the frame's SLOTS: `The expression in the modify clause is evaluated,
/// resulting in a pending update list … If the target node of any update
/// primitive in $pul is a node that was not newly created in Step 1, a
/// dynamic error is raised [err:XUDY0014]' — the list the modify clause's
/// OWN (the enclosing evaluation's set aside meanwhile, so a copy modify in
/// a simple query may hold replace value); then it is written over the
/// bridge (each base a copy's carried tree, [`list_of`]) and applied by the
/// receiver all or nothing — digests, addresses, XUDY0017 before any edit,
/// in the module's modes (INHERIT its copy-namespaces inherit, revalidation
/// skip: the reader refuses `declare revalidation' by name) — and each
/// edited copy is built back into the arena from its tree and its variable
/// rebound to it, since `During evaluation of the return clause, changes
/// applied to copied nodes by the preceding step are visible.' XUDY0037 for
/// a upd:put in the list (cl plan-0573: fn:put read since).
pub fn copy_modify<'d>(slots: &[usize], modify: &Expr, ret: &Expr, inherit: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let copies: Vec<NodeRef<'d>> = slots.iter().flat_map(|&i| cx.local(i)).filter_map(|i| if let Item::Node(n) = i { Some(n) } else { None }).collect();
    let d = cx.dynx();
    let outer = d.updates.replace(Some(Vec::new()));
    let evaluated = modify.eval(cx);
    let pending = d.updates.replace(outer).unwrap_or_default();
    evaluated?;
    for p in &pending {
        // `If $pul contains a upd:put update primitive, a dynamic error is
        // raised [err:XUDY0037]' (cl plan-0573: fn:put read since)
        if p.kind == Kind::Put {
            return Err(XdmError::new("XUDY0037", "the modify clause calls fn:put"));
        }
        let root = root_of(p.target);
        if !copies.iter().any(|c| c.is_same(&root)) {
            return Err(XdmError::new("XUDY0014", "the modify clause updates a node the copy clause did not create"));
        }
    }
    if !pending.is_empty() {
        let (list, before) = list_of(&pending, &[], &[], inherit, "skip", &text_digest);
        let mut after = before.clone();
        let applied = crate::pul::apply(&list, &mut after, &text_digest);
        if let Some((digest, traces)) = d.copy_lists.borrow_mut().as_mut() {
            // the list as the host names its bases (cl pul-wire's SHA-256
            // in the oracle), each a carried tree
            let mut named = list.clone();
            for b in &mut named.bases {
                b.sha256 = digest(canonical_text(b.tree.as_ref().expect("a copy's carried tree")).as_bytes());
            }
            let (error, trees) = match &applied {
                Ok(()) => (None, after.clone()),
                Err(PulError::Code(code, _)) => (Some(code.to_string()), before.clone()),
                Err(_) => (None, before.clone()),
            };
            traces.push(ListTrace { list: named.encode(), error, trees });
        }
        match applied {
            Ok(()) => {}
            Err(PulError::Code(code, message)) => return Err(XdmError::new(code, message)),
            Err(e) => return Err(crate::plan::not_yet_error("xquf-apply", format!("{e:?}"))),
        }
        // the bases in list_of's order: the targets' roots, first-target order
        let mut roots: Vec<NodeRef<'d>> = Vec::new();
        for p in &pending {
            let r = root_of(p.target);
            if !roots.iter().any(|x| x.is_same(&r)) {
                roots.push(r);
            }
        }
        let mut rebuilt: Vec<(NodeRef<'d>, Item<'d>)> = Vec::new();
        for (old, tree) in roots.into_iter().zip(&after) {
            rebuilt.push((old, Item::Node(node_of(tree, cx)?)));
        }
        let mut locals = cx.frame.locals.borrow_mut();
        for &i in slots {
            for item in locals[i].iter_mut() {
                if let Item::Node(n) = item {
                    if let Some((_, new)) = rebuilt.iter().find(|(old, _)| old.is_same(n)) {
                        *item = new.clone();
                    }
                }
            }
        }
    }
    ret.eval(cx)
}

/// TREE, an edited copy's, built back into the evaluation's arena as a
/// parentless node (a document node for a document), every later read
/// reading it (cl plan-0534): the bridge's other half for a copy.
fn node_of<'d>(tree: &XNode, cx: &Cx<'_, 'd>) -> XdmResult<NodeRef<'d>> {
    fn qname(n: &Name) -> QName {
        QName::new(Some(n.uri.as_str()).filter(|u| !u.is_empty()), Some(n.prefix.as_str()).filter(|p| !p.is_empty()), &n.local)
    }
    fn build(b: &mut Builder, x: &XNode, scope: &[(String, String)]) {
        match x {
            XNode::Document { children } => children.iter().for_each(|c| build(b, c, scope)),
            XNode::Element { name, ty, namespaces, attributes, children, .. } => {
                b.start_element(qname(name));
                // the annotation a constructed element carries (cl plan-0573)
                if ty.ends_with("}anyType") {
                    b.mark_any_type();
                }
                for (p, u) in namespaces {
                    if !scope.iter().any(|(q, v)| q == p && v == u) {
                        b.namespace(p, u);
                    }
                }
                // a binding the parent holds and this one does not (cl
                // plan-0573: a prefix's too, as copy-namespaces no-inherit
                // leaves an inserted element — XQUF 3.0 §8.2.3; until it the
                // default namespace's alone) undeclared
                for (q, v) in scope {
                    if !v.is_empty() && !namespaces.iter().any(|(p, _)| p == q) {
                        b.namespace(q, "");
                    }
                }
                for a in attributes {
                    build(b, a, namespaces);
                }
                for c in children {
                    build(b, c, namespaces);
                }
                b.end_element();
            }
            XNode::Attribute { name, value, .. } => {
                b.attribute(qname(name), value);
            }
            XNode::Text(t) => {
                b.text(t);
            }
            XNode::Comment(t) => {
                b.comment(t);
            }
            XNode::Pi { target, value } => {
                b.processing_instruction(target, value);
            }
        }
    }
    let mut b = Builder::new();
    if let Some(base) = cx.dynx().base.borrow().as_deref() {
        b.set_base_uri(base);
    }
    if let XNode::Document { .. } = tree {
        build(&mut b, tree, &[]);
        b.refusal()?;
        let arena = cx.dynx().arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena to construct a node in"))?;
        return Ok(arena.alloc(b.finish()).root_ref());
    }
    b.set_sequence_mode(true);
    build(&mut b, tree, &[]);
    match crate::xqeval::finish(b, cx)?.into_iter().next() {
        Some(Item::Node(n)) => Ok(n),
        _ => Err(XdmError::new("XDMK0001", "an edited copy built back to no node")),
    }
}

/// A node kind as the list's form names it (DOM:NODE-TYPE, down-cased).
fn kind_name(k: NodeKind) -> &'static str {
    match k {
        NodeKind::Document => "document",
        NodeKind::Element => "element",
        NodeKind::Attribute => "attribute",
        NodeKind::Text => "text",
        NodeKind::Comment => "comment",
        NodeKind::ProcessingInstruction => "processing-instruction",
        NodeKind::Namespace => "namespace",
    }
}

fn root_of(n: NodeRef<'_>) -> NodeRef<'_> {
    let mut r = n;
    while let Some(p) = r.parent() {
        r = p;
    }
    r
}

/// The child positions from N's root down to N (0-based, every child kind
/// counted; pul-wire's CHILD-PATH).
fn child_path(n: NodeRef<'_>) -> Vec<usize> {
    let mut path = Vec::new();
    let mut at = n;
    while let Some(p) = at.parent() {
        path.push(p.children().position(|c| c.is_same(&at)).unwrap_or(0));
        at = p;
    }
    path.reverse();
    path
}

fn node_name(n: NodeRef<'_>) -> Name {
    let q = n.name().expect("an attribute's name");
    Name { prefix: q.prefix.as_deref().unwrap_or("").to_string(), local: q.local.to_string(), uri: q.namespace.as_deref().unwrap_or("").to_string() }
}

/// The identity of a base where one process holds both the list and the
/// trees: its canonical text itself (the export's lists are SHA-256 of it,
/// the host's hash: [`crate::pul`]'s digest is the host's to supply).
pub fn text_digest(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// PENDING as the receiver's list (pul-wire's PUL-JSON, version 2), with its
/// bases' trees in the list's base order: the bases are the targets' roots
/// in first-target order; a root that is the document node of SOURCES[i]
/// (the documents the host holds live, as this evaluation read them) names
/// i and its tree is TREES[i] — the host's live tree — any other carries
/// its own tree. INHERIT the copy-namespaces mode's inherit, MODE the
/// revalidation mode the list is made in, DIGEST the host's.
pub fn list_of(pending: &[Pending<'_>], sources: &[Option<&Document>], trees: &[Option<XNode>], inherit: bool, mode: &str, digest: &dyn Fn(&[u8]) -> String) -> (Pul, Vec<XNode>) {
    let mut roots: Vec<NodeRef<'_>> = Vec::new();
    let mut base_trees: Vec<XNode> = Vec::new();
    let mut bases: Vec<Base> = Vec::new();
    let mut primitives = Vec::new();
    for (order, p) in pending.iter().enumerate() {
        let root = root_of(p.target);
        let base = match roots.iter().position(|r| r.is_same(&root)) {
            Some(b) => b,
            None => {
                let source = (root.kind() == NodeKind::Document).then(|| sources.iter().position(|s| s.is_some_and(|d| std::ptr::eq(d, root.document())))).flatten();
                let tree = match source.and_then(|i| trees.get(i).cloned().flatten()) {
                    Some(t) => t,
                    None => XNode::of_node_ref(root, true),
                };
                bases.push(Base { id: bases.len(), kind: kind_name(root.kind()).to_string(), sha256: digest(canonical_text(&tree).as_bytes()), source, tree: source.is_none().then(|| tree.clone()) });
                roots.push(root);
                base_trees.push(tree);
                roots.len() - 1
            }
        };
        let attribute = p.target.kind() == NodeKind::Attribute && p.target.parent().is_some();
        let holder = if attribute { p.target.parent().expect("an owner element") } else { p.target };
        primitives.push(Primitive {
            order,
            kind: p.kind.name().to_string(),
            target: Address { base, path: child_path(holder), attribute: attribute.then(|| node_name(p.target)), node_kind: kind_name(p.target.kind()).to_string() },
            // the content in the canonical form, each node with the
            // namespaces in scope where it is (cl pul-wire NODE-JSON); a
            // put's none (its params beside it)
            content: match (p.kind, &p.string) {
                (Kind::ReplaceElementContent, Some(s)) => vec![XNode::Text(s.clone())],
                (Kind::Put, _) => Vec::new(),
                _ => p.content.iter().map(|n| XNode::of_node_ref_in_scope(*n, true)).collect(),
            },
            value: match (p.kind, &p.string, &p.name) {
                (Kind::ReplaceValue | Kind::Put, Some(s), _) => Json::Str(s.clone()),
                (Kind::Rename, _, Some(n)) => n.encode(),
                _ => Json::Null,
            },
            params: Some(match (p.kind, &p.params) {
                (Kind::Put, Some(t)) => Json::Str(t.clone()),
                _ => Json::Null,
            }),
        });
    }
    let pul = Pul { version: 2, inherit_namespaces: inherit, revalidation: mode.to_string(), insert_into: Some("last".into()), bases, primitives };
    (pul, base_trees)
}

/// A Document built back from TREE at URI, for every later read: its XML
/// written ([`crate::pul::xml_text`]) and parsed.
pub fn document_of(tree: &XNode, uri: &str) -> XdmResult<Rc<Document>> {
    Document::parse_at(&crate::pul::xml_text(tree), uri)
}

/// What an applied list left, for a host or a harness to compare: the list
/// as written, the error its apply raised (its code), and its bases' trees
/// after it — as they were when it raised.
#[derive(Clone, Debug)]
pub struct ListTrace {
    pub list: Json,
    pub error: Option<String>,
    pub trees: Vec<XNode>,
}

// ---------------------------------------------------------------------
// the two-call API (decision 795)

/// A document the host holds LIVE: its URI and its tree, which an update
/// edits. An evaluation reads it as a Document built from the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveDocument {
    pub uri: String,
    pub tree: XNode,
}

impl LiveDocument {
    /// The document TEXT at URI made live: parsed, its tree taken typed (an
    /// attribute an ID as its DTD or its name says).
    pub fn parse(text: &str, uri: &str) -> XdmResult<LiveDocument> {
        let doc = Document::parse_at(text, uri)?;
        Ok(LiveDocument { uri: uri.to_string(), tree: XNode::of_node_ref(doc.root_ref(), true) })
    }
}

/// A pending update list an [`XQueryUpdate`] evaluated to: the list in the
/// receiver's form, its sources the indices of the live documents the
/// evaluation was handed. Nothing is edited until [`apply`](Self::apply).
#[derive(Clone, Debug, PartialEq)]
pub struct PendingUpdateList {
    pub list: Pul,
}

impl PendingUpdateList {
    pub fn is_empty(&self) -> bool {
        self.list.primitives.is_empty()
    }

    /// Apply the list to DOCUMENTS, the live documents it was evaluated
    /// over, ALL OR NOTHING (XQUF 3.0 §8.2.3 upd:applyUpdates): every base
    /// is checked against the state the list was computed against, every
    /// address, and XUDY0017 (XQUF 3.0 §8.2.1), before any edit; the edits
    /// reach DOCUMENTS only once every one has held. On an error DOCUMENTS
    /// are as they were.
    pub fn apply(&self, documents: &mut [LiveDocument]) -> Result<(), PulError> {
        let mut roots = Vec::new();
        for b in &self.list.bases {
            let i = b.source.ok_or_else(|| PulError::NotYet(format!("{TARGET_NOT_LIVE}: base {} is in no live document", b.id)))?;
            roots.push(documents.get(i).ok_or(PulError::Base(b.id))?.tree.clone());
        }
        // a put goes to the host's writer (cl plan-0573): refused by name
        // where the host has none, FODC0016 where it does not admit it
        let admits = |u: &str| xdm::host::admits(u).unwrap_or(false);
        let grant: Option<&dyn Fn(&str) -> bool> = if xdm::host::has_writer() { Some(&admits) } else { None };
        let puts = crate::pul::apply_granted(&self.list, &mut roots, &text_digest, grant)?;
        for p in &puts {
            if let Some(Err(e)) = xdm::host::write(&p.uri, &p.text) {
                return Err(PulError::Code("FODC0002", format!("fn:put: the host could not store {}: {e}", p.uri)));
            }
        }
        for (b, root) in self.list.bases.iter().zip(roots) {
            if let Some(i) = b.source {
                documents[i].tree = root;
            }
        }
        Ok(())
    }
}

/// An updating query read once, with the EXTERNAL VARIABLES its host
/// declares (decision 795): its values bound by the host at each
/// evaluation, never interpolated into its text.
///
/// Compiled, not run, as a doc test: its wasm32-wasip1 binary is linked
/// without the workspace's parser-sized stack (.cargo/config.toml), and
/// the same two calls run in tests/xquf_replace_value_0517.rs, every tier.
///
/// ```no_run
/// use weft_xpath_ir::update::{LiveDocument, XQueryUpdate};
/// let mut docs = vec![LiveDocument::parse("<item price='1'/>", "file:///shop.xml").unwrap()];
/// let update = XQueryUpdate::replacing_value("item/@price").unwrap();
/// let list = update.replace_value(&docs, 0, "2").unwrap(); // nothing edited yet
/// list.apply(&mut docs).unwrap();
/// ```
#[derive(Clone, Debug)]
pub struct XQueryUpdate {
    text: String,
    externals: Vec<String>,
}

impl XQueryUpdate {
    /// TEXT read with EXTERNALS declared by the host (a variable the text
    /// reads and neither declares nor finds here is XPST0008): its syntax
    /// and static errors, and XQUF 3.0's category rules (XUST0001), raised
    /// here (every updating form read since cl plan-0573).
    pub fn new(text: &str, externals: &[&str]) -> XdmResult<XQueryUpdate> {
        let update = XQueryUpdate { text: text.to_string(), externals: externals.iter().map(|s| s.to_string()).collect() };
        update.run(&[], None, &[], true).map(|_| update)
    }

    /// `replace value of node (LOCATION) with $value' read once: LOCATION is
    /// the host's own path expression (a binding's location, never data),
    /// and the value is ALWAYS the external variable $value (decision 795;
    /// cl plan-0477 F5's caution).
    pub fn replacing_value(location: &str) -> XdmResult<XQueryUpdate> {
        XQueryUpdate::new(&format!("replace value of node ({location}) with $value"), &["value"])
    }

    /// The query evaluated over DOCUMENTS (the host's live documents),
    /// CONTEXT the index of the one that is its context item, VARIABLES
    /// the external variables' values (each one the host declared, an
    /// xs:string; another is refused): its pending update list, nothing
    /// edited. A target in no live document is refused by name
    /// ([`TARGET_NOT_LIVE`]).
    pub fn evaluate(&self, documents: &[LiveDocument], context: Option<usize>, variables: &[(&str, &str)]) -> XdmResult<PendingUpdateList> {
        for (name, _) in variables {
            if !self.externals.iter().any(|e| e == name) {
                return Err(crate::plan::not_yet_error("xquf-api", format!("the variable ${name} is not one of the query's external variables")));
            }
        }
        let variables: Vec<(String, String)> = variables.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        self.run(documents, context, &variables, false).map(|list| PendingUpdateList { list: list.expect("an evaluation's list") })
    }

    /// For [`replacing_value`](Self::replacing_value): the list that
    /// replaces the value at the location, read from DOCUMENTS[CONTEXT],
    /// with VALUE.
    pub fn replace_value(&self, documents: &[LiveDocument], context: usize, value: &str) -> XdmResult<PendingUpdateList> {
        self.evaluate(documents, Some(context), &[("value", value)])
    }

    /// Read, check and compile the text; unless CHECK_ONLY, evaluate it over
    /// DOCUMENTS and answer its list — on the parser's stack, each document
    /// built from its tree there.
    fn run(&self, documents: &[LiveDocument], context: Option<usize>, variables: &[(String, String)], check_only: bool) -> XdmResult<Option<Pul>> {
        let (text, externals) = (self.text.clone(), self.externals.clone());
        let documents = documents.to_vec();
        let variables = variables.to_vec();
        // an error crosses back from the parser's thread as its code and
        // message (an XdmError's name is not Send)
        crate::parse::on_stack(crate::parse::STACK, move || crate::xquery::run_update(&text, &externals, &documents, context, &variables, check_only).map_err(|e| (e.code.to_string(), e.message.to_string())))
            .unwrap_or_else(|_| Err(("FOER0000".into(), "the evaluation panicked".into())))
            .map_err(|(code, message)| XdmError::new(&code, message))
    }
}
