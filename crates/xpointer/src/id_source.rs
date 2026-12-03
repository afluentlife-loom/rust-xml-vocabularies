//! What counts as an ID (the CL module's id-source.lisp). The XPointer
//! Framework leaves it to the host language: xml:id always (xml:id
//! Version 1.0), and for an element in a namespace with a host-language
//! rule, that language's ID attribute — XHTML's `id', in no namespace or in
//! the element's own. A processor that honours xml:id alone misses every
//! XHTML page's ids.

use xdm::{NodeKind, NodeRef, Visit};

pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
pub const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

/// The host languages' ID attributes: (namespace, local name).
pub const HOST_LANGUAGE_ID_RULE: &[(&str, &str)] = &[(XHTML_NS, "id")];

/// The IDs ELEMENT contributes: its xml:id, and its host language's ID
/// attribute when its namespace has a rule.
pub fn element_ids<'d>(element: NodeRef<'d>) -> Vec<&'d str> {
    let ns = element.name().and_then(|n| n.namespace.as_deref()).unwrap_or("");
    let rule = HOST_LANGUAGE_ID_RULE.iter().find(|(u, _)| *u == ns).map(|(_, l)| *l);
    let mut ids = Vec::new();
    for a in element.attributes() {
        let Some(name) = a.name() else { continue };
        let a_ns = name.namespace.as_deref().unwrap_or("");
        let value = a.value().unwrap_or("");
        if &*name.local == "id" && a_ns == XML_NS {
            ids.push(value);
        }
        if rule == Some(&*name.local) && (a_ns.is_empty() || a_ns == ns) {
            ids.push(value);
        }
    }
    ids
}

/// The first element at or under ROOT, in document order, contributing ID.
pub fn find_element_by_id<'d>(root: NodeRef<'d>, id: &str) -> Option<NodeRef<'d>> {
    let mut found = None;
    let _ = root.walk(|v| -> Result<bool, ()> {
        match v {
            Visit::Enter(n) if n.kind() == NodeKind::Element => {
                if element_ids(n).contains(&id) {
                    found = Some(n);
                    return Err(());
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    });
    found
}
