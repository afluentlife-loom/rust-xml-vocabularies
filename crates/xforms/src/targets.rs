//! What the targets read of the running model (form-targets.lisp): a
//! control's state, the feed keys (KEY@1.2) and the controller's verbs.

use crate::dom::NodeId;
use crate::model::{FormModel, Rctx, Validity, R};

/// OBJECT-STATE's parts the scene reads.
#[derive(Clone, Debug)]
pub struct ObjectState {
    pub node: NodeId,
    pub validity: Validity,
    pub relevant: bool,
    pub required: bool,
    pub readonly: bool,
    pub value: String,
}

/// A controller verb (FORM-CONTROLLER-ACTION's).
pub enum Verb<'a> {
    SetValue(&'a str),
    Activate,
    SetIndex(i64),
}

impl FormModel {
    /// OBJECT-STATE: a bound control's or group's state, else None.
    pub fn object_state(&self, e: usize, rctx: &Rctx) -> R<Option<ObjectState>> {
        if !matches!(self.ir_name(e).as_str(), "control" | "group") || !self.bound_element_p(e) {
            return Ok(None);
        }
        let Some(node) = self.ui_binding_nodes(e, rctx, None)?.first().copied() else { return Ok(None) };
        Ok(Some(ObjectState { node, validity: self.validity(node)?, relevant: self.relevant_p(node), required: self.required_p(node), readonly: self.readonly_p(node), value: self.store.string_value(node) }))
    }

    /// ITEM-POSITIONS: outermost first.
    pub fn item_positions(&self, e: usize, rctx: &Rctx) -> R<Vec<usize>> {
        let mut out = Vec::new();
        for (k, (rkey, node)) in rctx.iter().enumerate() {
            let repeat = self.ir.ancestors(e).into_iter().find(|a| self.attr(*a, "key").as_deref() == Some(rkey.as_str()));
            let tail: Rctx = rctx[k + 1..].to_vec();
            let pos = match repeat {
                Some(r) => self.repeat_items(r, &tail)?.iter().position(|n| n == node).map(|p| p + 1).unwrap_or(0),
                None => 0,
            };
            out.push(pos);
        }
        out.reverse();
        Ok(out)
    }

    /// OBJECT-FEED-KEY.
    pub fn object_feed_key(&self, e: usize, rctx: &Rctx) -> R<String> {
        Ok(item_key(&self.attr(e, "key").unwrap_or_default(), &self.item_positions(e, rctx)?))
    }

    pub fn feed_key_object(&self, key: &str) -> R<Option<(usize, Rctx)>> {
        for (e, rctx) in self.ui_objects()? {
            if self.object_feed_key(e, &rctx)? == key {
                return Ok(Some((e, rctx)));
            }
        }
        Ok(None)
    }

    /// FORM-CONTROLLER-ACTION: false when KEY names nothing the verb applies to.
    pub fn controller_action(&self, verb: Verb<'_>, key: &str) -> R<bool> {
        let Some((e, rctx)) = self.feed_key_object(key)? else { return Ok(false) };
        match verb {
            Verb::SetValue(v) => match self.ui_binding_nodes(e, &rctx, None)?.first().copied() {
                Some(n) => {
                    self.form_model_input(n, v)?;
                    Ok(true)
                }
                None => Ok(false),
            },
            Verb::Activate => {
                self.run_operation(|fm| fm.dispatch("DOMActivate", e, rctx.clone()).map(|_| ()))?;
                Ok(true)
            }
            Verb::SetIndex(i) => {
                if self.ir_name(e) != "repeat" {
                    return Ok(false);
                }
                self.set_index_of(e, &rctx, i)?;
                Ok(true)
            }
        }
    }
}

/// ITEM-KEY: KEY@1.2, KEY at top level.
pub fn item_key(key: &str, positions: &[usize]) -> String {
    if positions.is_empty() {
        key.to_string()
    } else {
        format!("{key}@{}", positions.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("."))
    }
}
