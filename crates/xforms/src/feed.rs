//! The change feed (form-feed.lisp): every batch built by CLOSE-BATCH, one
//! per host operation, the values in write order, the six MIP events and
//! the validity of three as data, inserts with their repeat and the item
//! before them, deletes, rebuilt. A value is one written, or one a control
//! reads now in place of another with another value (decision 458); a state
//! one measured against the baseline, or one a control's new node differs
//! in from its old one (decision 494) — both recorded by refresh.

use crate::dom::NodeId;
use crate::model::{Batch, Change, FormModel, NodeState, StateValue, Validity, R};

impl FormModel {
    /// BOUND-NODES: (bind key, node), document order.
    pub fn bound_nodes(&self) -> Vec<(String, NodeId)> {
        let mut out = Vec::new();
        for (m, model) in self.models.iter().enumerate() {
            for b in &model.binds {
                for n in self.bind_node_list(m, &b.key) {
                    out.push((b.key.clone(), n));
                }
            }
        }
        out
    }

    pub fn reset_state_baseline(&self) -> R<()> {
        let mut base = Vec::new();
        for (k, n) in self.bound_nodes() {
            let s = self.node_state(n)?;
            base.push((k, n, s));
        }
        self.st.borrow_mut().state_baseline = base;
        Ok(())
    }

    /// STATE-CHANGES.
    fn state_changes(&self) -> R<Vec<(Option<String>, NodeId, &'static str, StateValue)>> {
        let old = self.st.borrow().state_baseline.clone();
        let mut out = Vec::new();
        for (key, node) in self.bound_nodes() {
            let was: Option<&NodeState> = old.iter().find(|(k, n, _)| *k == key && *n == node).map(|(_, _, s)| s);
            let now = self.node_state(node)?;
            for (mip, w, v) in [("relevant", was.map(|s| s.relevant), now.relevant), ("readonly", was.map(|s| s.readonly), now.readonly), ("required", was.map(|s| s.required), now.required), ("valid", was.map(|s| s.valid), now.valid)] {
                if w != Some(v) {
                    out.push((Some(key.clone()), node, mip, StateValue::Bool(v)));
                }
            }
            let wv = was.map(|s| s.validity).unwrap_or(Validity::Valid);
            if wv != now.validity && (wv == Validity::Pending || now.validity == Validity::Pending) {
                out.push((Some(key.clone()), node, "validity", StateValue::Validity(now.validity)));
            }
        }
        Ok(out)
    }

    fn node_bind_key(&self, node: NodeId) -> Option<String> {
        self.bound_nodes().into_iter().find(|(_, n)| *n == node).map(|(k, _)| k)
    }

    fn inserted_entry(&self, node: NodeId) -> R<(Option<String>, NodeId, Option<NodeId>)> {
        for (repeat, _, items, _) in self.runtime_repeats_pub()? {
            if let Some(p) = items.iter().position(|n| *n == node) {
                return Ok((self.attr(repeat, "key"), node, if p > 0 { Some(items[p - 1]) } else { None }));
            }
        }
        Ok((None, node, None))
    }

    /// REBOUND-STATES: MEASURED and, after it, each (node, mip) refresh
    /// recorded for a control rebound to another node (decision 494) that
    /// MEASURED does not hold, its value read now: the node's own state may
    /// not have moved, so the baseline cannot see it.
    fn rebound_states(&self, raw: &[Change], mut measured: Vec<(Option<String>, NodeId, &'static str, StateValue)>) -> R<Vec<(Option<String>, NodeId, &'static str, StateValue)>> {
        for c in raw {
            if let Change::State(n, mip) = c {
                if !measured.iter().any(|(_, m, p, _)| m == n && p == mip) {
                    let s = self.node_state(*n)?;
                    let v = match *mip {
                        "relevant" => s.relevant,
                        "readonly" => s.readonly,
                        "required" => s.required,
                        _ => s.valid,
                    };
                    measured.push((self.node_bind_key(*n), *n, mip, StateValue::Bool(v)));
                }
            }
        }
        Ok(measured)
    }

    /// CLOSE-BATCH: the open batch, if anything changed, as the next
    /// revision's ChangeBatch.
    pub fn close_batch(&self) -> R<()> {
        let raw: Vec<Change> = {
            let mut st = self.st.borrow_mut();
            let mut r = std::mem::take(&mut st.batch);
            r.reverse();
            r
        };
        let states = self.rebound_states(&raw, self.state_changes()?)?;
        if raw.is_empty() && states.is_empty() {
            return Ok(());
        }
        let mut seen: Vec<NodeId> = Vec::new();
        let mut values = Vec::new();
        for c in &raw {
            if let Change::Value(n) = c {
                if !seen.contains(n) {
                    seen.push(*n);
                    values.push((self.node_bind_key(*n), *n));
                }
            }
        }
        let mut inserted = Vec::new();
        for c in &raw {
            if let Change::Inserted(n) = c {
                inserted.push(self.inserted_entry(*n)?);
            }
        }
        let deleted = raw.iter().filter_map(|c| if let Change::Deleted(n) = c { Some(*n) } else { None }).collect();
        let rebuilt = raw.iter().any(|c| matches!(c, Change::Rebuilt));
        let revision = {
            let mut st = self.st.borrow_mut();
            st.revision += 1;
            st.revision
        };
        let batch = Batch { revision, values, states, inserted, deleted, rebuilt };
        self.st.borrow_mut().batches.push(batch);
        self.reset_state_baseline()
    }

    /// changes(): every batch so far.
    pub fn changes(&self) -> Vec<Batch> {
        self.st.borrow().batches.clone()
    }
}
