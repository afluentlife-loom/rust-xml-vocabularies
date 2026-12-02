//! The XForms actions (XForms 1.1 §10) run from the IR's <action> data,
//! and the write surface — form-actions.lisp's, step for step.

use crate::dom::{Kind, NodeId};
use crate::eval::{OnError, Opts};
use crate::events::{EvVal, Event};
use crate::model::{Change, Flag, FormModel, Halt, Rctx, DEFERRED, R};
use std::rc::Rc;

const RRR: [Flag; 3] = [Flag::Recalculate, Flag::Revalidate, Flag::Refresh];

impl FormModel {
    fn action_expression(&self, action: usize, attribute: &str) -> Option<String> {
        self.ir.named_children(action, "expression").into_iter().find(|x| self.attr(*x, "attribute").as_deref() == Some(attribute)).and_then(|x| self.attr(x, "expr"))
    }

    /// ACTION-ARGUMENT: the child element NAME (its expression, else its
    /// text), else the attribute.
    fn action_argument(&self, action: usize, name: &str, attribute: Option<&str>, ctx: Option<NodeId>, ev: &Event) -> R<Option<String>> {
        let arg = self.ir.named_children(action, "argument").into_iter().find(|a| self.attr(*a, "name").as_deref() == Some(name));
        match arg {
            None => Ok(attribute.and_then(|a| self.attr(action, a))),
            Some(a) => match self.ir.named_children(a, "expression").first() {
                Some(x) => Ok(Some(self.fm_string(&self.attr(*x, "expr").unwrap_or_default(), ctx, Opts { event: Some(Rc::clone(&ev.context)), on_error: OnError::Value, ..Default::default() })?)),
                None => Ok(self.attr(a, "text")),
            },
        }
    }

    fn action_model(&self, action: usize, ctx: Option<NodeId>) -> usize {
        self.find_model(self.attr(action, "model").as_deref()).or_else(|| self.node_model(ctx)).unwrap_or(0)
    }

    fn ev_opts(&self, ev: &Event, target: usize) -> Opts {
        Opts { event: Some(Rc::clone(&ev.context)), target: Some(target), ..Default::default() }
    }

    /// ACTION-CONTEXT: (node, terminated).
    fn action_context(&self, action: usize, ev: &Event) -> R<(Option<NodeId>, bool)> {
        let ctx = self.in_scope_context(action, &ev.rctx)?;
        let amend = self.action_expression(action, "context");
        if let (Some(amend), true) = (amend, matches!(self.attr(action, "kind").as_deref(), Some("insert" | "delete"))) {
            let node = self.fm_nodes(&amend, ctx, self.ev_opts(ev, action))?.first().copied();
            return Ok((node, node.is_none()));
        }
        Ok((ctx, false))
    }

    fn action_guard(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<bool> {
        for attribute in ["if", "while"] {
            if let Some(x) = self.action_expression(action, attribute) {
                if !self.fm_boolean(&x, ctx, self.ev_opts(ev, action))? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// PERFORM-ACTION: once, or while its while holds.
    pub fn perform_action(&self, action: usize, ev: &Event) -> R<()> {
        loop {
            let (ctx, terminated) = self.action_context(action, ev)?;
            if terminated || !self.action_guard(action, ctx, ev)? {
                return Ok(());
            }
            self.execute_action(action, ctx, ev)?;
            if self.action_expression(action, "while").is_none() {
                return Ok(());
            }
        }
    }

    fn execute_action(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<()> {
        let kind = self.attr(action, "kind").unwrap_or_default();
        if self.ir.is(action, "update-first", "true") {
            self.deferred_update()?;
        }
        match kind.as_str() {
            "action" => {
                for a in self.ir.named_children(action, "action") {
                    self.perform_action(a, ev)?;
                }
                Ok(())
            }
            "setvalue" => self.action_setvalue(action, ctx, ev),
            "insert" => self.action_insert(action, ctx, ev),
            "delete" => self.action_delete(action, ctx, ev),
            "setindex" => self.action_setindex(action, ctx, ev),
            "toggle" => self.action_toggle(action, ctx, ev),
            "setfocus" => {
                let id = self.action_argument(action, "control", Some("control"), ctx, ev)?;
                if let Some((e, rctx)) = self.resolve_id(id.as_deref(), &ev.rctx)? {
                    self.dispatch("xforms-focus", e, rctx)?;
                }
                Ok(())
            }
            "dispatch" => self.action_dispatch(action, ctx, ev),
            "rebuild" => self.model_behavior(self.action_model(action, ctx), Flag::Rebuild),
            "recalculate" => self.model_behavior(self.action_model(action, ctx), Flag::Recalculate),
            "revalidate" => self.model_behavior(self.action_model(action, ctx), Flag::Revalidate),
            "refresh" => self.model_behavior(self.action_model(action, ctx), Flag::Refresh),
            "reset" => {
                self.dispatch("xforms-reset", self.models[self.action_model(action, ctx)].ir, Vec::new())?;
                Ok(())
            }
            "message" => self.action_message(action, ctx, ev),
            "load" => {
                self.st.borrow_mut().trace.push(("load".into(), self.attr(action, "resource").unwrap_or_default()));
                Ok(())
            }
            "send" => crate::model::unsupported("submission", format!("send {}", self.attr(action, "submission").unwrap_or_default())),
            _ => Ok(()),
        }
    }

    fn action_nodes(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<Vec<NodeId>> {
        if self.ir.has(action, "bind") {
            return self.ui_binding_nodes(action, &ev.rctx, None);
        }
        match self.attr(action, "ref") {
            Some(r) => self.fm_nodes(&r, ctx, Opts { on_error: OnError::Binding, ..self.ev_opts(ev, action) }),
            None => Ok(Vec::new()),
        }
    }

    /// setvalue (XForms 1.1 §10.2).
    fn action_setvalue(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<()> {
        let Some(node) = self.action_nodes(action, ctx, ev)?.first().copied() else { return Ok(()) };
        if self.readonly_p(node) {
            return Ok(());
        }
        let value = match self.action_expression(action, "value") {
            Some(x) => self.fm_string(&x, Some(node), Opts { in_scope: ctx, event: Some(Rc::clone(&ev.context)), on_error: OnError::Value, ..Default::default() })?,
            None => self.attr(action, "text").unwrap_or_default(),
        };
        self.write_node_value(node, &value)?;
        self.set_flags(self.node_model(Some(node)), &RRR);
        Ok(())
    }

    /// RUNTIME-REPEATS: (repeat, rctx, items, index).
    fn runtime_repeats(&self) -> R<Vec<(usize, Rctx, Vec<NodeId>, usize)>> {
        let mut out = Vec::new();
        for (e, rctx) in self.ui_objects()? {
            if self.ir_name(e) == "repeat" {
                let items = self.repeat_items(e, &rctx)?;
                let index = self.repeat_index(e, &rctx)?;
                out.push((e, rctx, items, index));
            }
        }
        Ok(out)
    }

    pub(crate) fn runtime_repeats_pub(&self) -> R<Vec<(usize, Rctx, Vec<NodeId>, usize)>> {
        self.runtime_repeats()
    }

    fn update_indexes_after_insert(&self, inserted: &[NodeId]) -> R<()> {
        for (repeat, rctx, items, _) in self.runtime_repeats()? {
            if let Some(p) = items.iter().rposition(|n| inserted.contains(n)) {
                self.set_repeat_index(repeat, &rctx, p + 1);
            }
        }
        Ok(())
    }

    fn update_indexes_after_delete(&self, before: Vec<(usize, Rctx, Vec<NodeId>, usize)>) -> R<()> {
        for (repeat, rctx, old, index) in before {
            let items = self.repeat_items(repeat, &rctx)?;
            if items != old {
                let kept = if index > 0 { old.get(index - 1).copied() } else { None };
                let i = if items.is_empty() {
                    0
                } else if let Some(p) = kept.and_then(|k| items.iter().position(|n| *n == k)) {
                    p + 1
                } else if items.len() >= index {
                    index
                } else {
                    items.len()
                };
                self.set_repeat_index(repeat, &rctx, i);
            }
        }
        Ok(())
    }

    /// LOCATION-INDEX (XForms 1.1 §10.3, §10.4).
    fn location_index(&self, expr: &str, nodes: &[NodeId], ev: &Event) -> R<usize> {
        let n = self.fm_number(expr, nodes.first().copied(), Opts { size: nodes.len(), position: 1, event: Some(Rc::clone(&ev.context)), ..Default::default() })?;
        let size = nodes.len();
        if !n.is_finite() {
            return Ok(size);
        }
        let r = (n + 0.5).floor();
        Ok(if r < 1.0 {
            1
        } else if r > size as f64 {
            size
        } else {
            r as usize
        })
    }

    fn instance_element_of(&self, node: NodeId) -> Option<usize> {
        let (m, i) = self.node_instance(node)?;
        self.models[m].instances.borrow()[i].ir.or(Some(self.models[m].ir))
    }

    fn insert_origin(&self, action: usize, ctx: Option<NodeId>, nodes: &[NodeId], ev: &Event) -> R<Vec<NodeId>> {
        let v = match self.action_expression(action, "origin") {
            Some(x) => self.fm_nodes(&x, ctx, Opts { event: Some(Rc::clone(&ev.context)), ..Default::default() })?,
            None => nodes.last().copied().into_iter().collect(),
        };
        Ok(v.into_iter().filter(|n| self.store.kind(*n) != Kind::Document).collect())
    }

    /// INSERT-ONE: a copy of ORIGIN at its target location.
    fn insert_one(&self, origin: NodeId, location: NodeId, sibling: bool, position: &str) -> Option<NodeId> {
        let lk = self.store.kind(location);
        let ok = self.store.kind(origin);
        let parent = self.store.parent(location);
        if sibling && matches!(lk, Kind::Attribute | Kind::Document) {
            return None;
        }
        if sibling && ok == Kind::Attribute {
            return None;
        }
        if sibling && parent.is_none() {
            return None;
        }
        if sibling && parent.is_some_and(|p| self.store.kind(p) == Kind::Document) {
            if ok != Kind::Element {
                return None;
            }
            let p = parent.unwrap();
            let clone = self.store.deep_copy(origin);
            let kids: Vec<NodeId> = self.store.children(p).into_iter().map(|c| if c == location { clone } else { c }).collect();
            self.store.replace_children(p, kids);
            return Some(clone);
        }
        if sibling {
            let (p, i) = self.store.position_in_parent(location)?;
            let clone = self.store.deep_copy(origin);
            self.store.insert_child(p, if position == "before" { i } else { i + 1 }, clone);
            return Some(clone);
        }
        if lk == Kind::Document {
            let clone = self.store.deep_copy(origin);
            if ok == Kind::Element {
                let root = self.store.document_element(location);
                let kids: Vec<NodeId> = self.store.children(location).into_iter().map(|c| if Some(c) == root { clone } else { c }).collect();
                self.store.replace_children(location, kids);
            } else {
                self.store.insert_child(location, 0, clone);
            }
            return Some(clone);
        }
        if lk != Kind::Element {
            return None;
        }
        if ok == Kind::Attribute {
            let q = self.store.name(origin).unwrap();
            return Some(self.store.set_attribute(location, &q.uri, &q.prefix, &q.local, &self.store.string_value(origin)));
        }
        let clone = self.store.deep_copy(origin);
        self.store.insert_child(location, 0, clone);
        Some(clone)
    }

    /// insert (XForms 1.1 §10.3).
    fn action_insert(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<()> {
        let nodes = self.action_nodes(action, ctx, ev)?;
        let context_given = self.action_expression(action, "context").is_some();
        if nodes.is_empty() && (!context_given || ctx.is_none_or(|c| self.store.kind(c) != Kind::Element)) {
            return Ok(());
        }
        let origin = self.insert_origin(action, ctx, &nodes, ev)?;
        if origin.is_empty() {
            return Ok(());
        }
        let location = if nodes.is_empty() {
            ctx.expect("an element context")
        } else if let Some(at) = self.action_expression(action, "at") {
            nodes[self.location_index(&at, &nodes, ev)? - 1]
        } else {
            *nodes.last().unwrap()
        };
        let parent = if nodes.is_empty() { Some(location) } else { self.store.parent(location) };
        if let Some(p) = parent {
            if matches!(self.store.kind(p), Kind::Element | Kind::Attribute) && self.readonly_p(p) {
                return Ok(());
            }
        }
        let position = self.attr(action, "position").unwrap_or_else(|| "after".into());
        let inserted: Vec<NodeId> = origin.iter().filter_map(|o| self.insert_one(*o, location, !nodes.is_empty(), &position)).collect();
        if let Some(first) = inserted.first().copied() {
            let model = self.node_model(Some(first));
            self.set_flags(model, &DEFERRED);
            if let Some(m) = model {
                self.models[m].st.borrow_mut().full_recalc = true;
            }
            for n in &inserted {
                self.record_change(Change::Inserted(*n));
            }
            self.update_indexes_after_insert(&inserted)?;
            let target = self.instance_element_of(first).expect("an inserted node's instance");
            let origin_nodes = if self.action_expression(action, "origin").is_some() { origin.clone() } else { Vec::new() };
            self.dispatch_event(
                "xforms-insert",
                target,
                Vec::new(),
                vec![("inserted-nodes".into(), EvVal::Nodes(inserted.clone())), ("origin-nodes".into(), EvVal::Nodes(origin_nodes)), ("insert-location-node".into(), EvVal::Nodes(vec![location])), ("position".into(), EvVal::Str(position))],
                None,
                None,
            )?;
        }
        Ok(())
    }

    fn deletable(&self, node: NodeId, with_location: bool) -> bool {
        let Some(parent) = self.store.parent(node) else { return false };
        if self.store.kind(node) == Kind::Document || self.store.kind(parent) == Kind::Document {
            return false;
        }
        if with_location {
            !(self.store.kind(parent) == Kind::Element && self.readonly_p(parent))
        } else {
            !self.readonly_p(node)
        }
    }

    /// delete (XForms 1.1 §10.4).
    fn action_delete(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<()> {
        let expressed = self.ir.has(action, "ref") || self.ir.has(action, "bind");
        let nodes = if expressed { self.action_nodes(action, ctx, ev)? } else { ctx.into_iter().collect() };
        if nodes.is_empty() {
            return Ok(());
        }
        let location = match self.action_expression(action, "at") {
            Some(at) => Some(self.location_index(&at, &nodes, ev)?),
            None => None,
        };
        let candidates = match location {
            Some(l) => vec![nodes[l - 1]],
            None => nodes,
        };
        let doomed: Vec<NodeId> = candidates.into_iter().filter(|n| self.deletable(*n, location.is_some())).collect();
        let Some(first) = doomed.first().copied() else { return Ok(()) };
        let target = self.instance_element_of(first).expect("a deleted node's instance");
        let model = self.node_model(Some(first));
        let before = self.runtime_repeats()?;
        for n in &doomed {
            self.store.detach(*n);
            self.record_change(Change::Deleted(*n));
        }
        self.set_flags(model, &DEFERRED);
        if let Some(m) = model {
            self.models[m].st.borrow_mut().full_recalc = true;
        }
        self.update_indexes_after_delete(before)?;
        let loc = match location {
            Some(l) => EvVal::Num(l as f64),
            None => EvVal::Num(f64::NAN),
        };
        self.dispatch_event("xforms-delete", target, Vec::new(), vec![("deleted-nodes".into(), EvVal::Nodes(doomed)), ("delete-location".into(), loc)], None, None)?;
        Ok(())
    }

    /// setindex (XForms 1.1 §10.5).
    fn action_setindex(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<()> {
        let Some((repeat, rctx)) = self.resolve_id(self.attr(action, "repeat").as_deref(), &ev.rctx)? else { return Ok(()) };
        if self.ir_name(repeat) != "repeat" {
            return Ok(());
        }
        let n = self.fm_number(&self.action_expression(action, "index").unwrap_or_default(), ctx, Opts { event: Some(Rc::clone(&ev.context)), ..Default::default() })?;
        if !n.is_finite() {
            return Ok(());
        }
        let mut i = (n + 0.5).floor() as i64;
        let size = self.repeat_items(repeat, &rctx)?.len() as i64;
        if i < 1 {
            self.dispatch("xforms-scroll-first", repeat, rctx.clone())?;
            i = 1.min(size);
        } else if i > size {
            self.dispatch("xforms-scroll-last", repeat, rctx.clone())?;
            i = size;
        }
        self.set_repeat_index(repeat, &rctx, i.max(0) as usize);
        let model = self.find_model(self.attr(repeat, "model").as_deref()).unwrap_or(0);
        self.set_flags(Some(model), &RRR);
        Ok(())
    }

    /// SELECTED-CASE.
    pub fn selected_case(&self, switch: usize, rctx: &Rctx) -> Option<usize> {
        let key = (self.attr(switch, "key").unwrap_or_default(), rctx.iter().map(|(_, n)| *n).collect::<Vec<_>>());
        if let Some(c) = self.st.borrow().selected_cases.get(&key) {
            return Some(*c);
        }
        self.ir.named_children(switch, "case").into_iter().find(|c| self.ir.is(*c, "selected", "true"))
    }

    /// toggle (XForms 1.1 §10.6).
    fn action_toggle(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<()> {
        let id = self.action_argument(action, "case", Some("case"), ctx, ev)?;
        let Some((case, rctx)) = self.resolve_id(id.as_deref(), &ev.rctx)? else { return Ok(()) };
        if self.ir_name(case) != "case" {
            return Ok(());
        }
        let switch = self.ir.parent(case).expect("a case's switch");
        if let Some(current) = self.selected_case(switch, &rctx) {
            self.dispatch("xforms-deselect", current, rctx.clone())?;
        }
        let key = (self.attr(switch, "key").unwrap_or_default(), rctx.iter().map(|(_, n)| *n).collect::<Vec<_>>());
        self.st.borrow_mut().selected_cases.insert(key, case);
        self.dispatch("xforms-select", case, rctx)?;
        Ok(())
    }

    /// dispatch (XForms 1.1 §10.8).
    fn action_dispatch(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<()> {
        let name = self.action_argument(action, "name", Some("name"), ctx, ev)?;
        let id = match self.action_argument(action, "targetid", Some("targetid"), ctx, ev)? {
            Some(i) => Some(i),
            None => self.attr(action, "target"),
        };
        let delay = self.action_argument(action, "delay", Some("delay"), ctx, ev)?;
        let Some(name) = name.filter(|n| !n.is_empty()) else { return Ok(()) };
        let Some((target, rctx)) = self.resolve_id(id.as_deref(), &ev.rctx)? else { return Ok(()) };
        let bubbles = xs_boolean_attr(self.attr(action, "bubbles"), true);
        let cancelable = xs_boolean_attr(self.attr(action, "cancelable"), true);
        if delay.as_deref().is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit())) {
            let dup = self.st.borrow().delayed.iter().any(|(n, t, ..)| *n == name && *t == target);
            if !dup {
                self.st.borrow_mut().delayed.push((name, target, rctx, bubbles, cancelable));
            }
            return Ok(());
        }
        self.dispatch_event(&name, target, rctx, Vec::new(), Some(bubbles), Some(cancelable))?;
        Ok(())
    }

    /// message (XForms 1.1 §10.16).
    fn action_message(&self, action: usize, ctx: Option<NodeId>, ev: &Event) -> R<()> {
        let text = if self.ir.has(action, "ref") || self.ir.has(action, "bind") {
            self.action_nodes(action, ctx, ev)?.first().map(|n| self.store.string_value(*n)).unwrap_or_default()
        } else {
            self.attr(action, "text").unwrap_or_default()
        };
        let level = self.attr(action, "level").unwrap_or_else(|| "modal".into());
        self.st.borrow_mut().messages.push((level, text));
        Ok(())
    }

    // ------------------------------------------------------------ operations

    fn process_delayed(&self) -> R<()> {
        loop {
            let next = {
                let mut st = self.st.borrow_mut();
                if st.delayed.is_empty() {
                    None
                } else {
                    Some(st.delayed.remove(0))
                }
            };
            let Some((name, target, rctx, b, c)) = next else { return Ok(()) };
            self.dispatch_event(&name, target, rctx, Vec::new(), Some(b), Some(c))?;
        }
    }

    /// RUN-OPERATION: THUNK, the delayed events, one change batch. A fatal
    /// XForms exception halts the model: it is marked halted on the
    /// exception's event, and every later operation is refused,
    /// [`Halt::Halted`], before anything runs or is published (decision
    /// 495). The halting operation still closes its batch, after the mark
    /// and before the host sees the error: what it wrote before the fatal
    /// error is published, so the feed announces what the next frame shows
    /// (cl decision 527). This tail is where CL's XFORMS-FATAL handler
    /// closes it, at the signal, before any host's handler runs (cl decision
    /// 546): a fatal reaches a host only as the Err returned from here, so
    /// every host meets it with the batch published, while code inside the
    /// operation (a with_perform body) meets it before, as a handler inside
    /// a CL operation does — and, swallowing it, keeps the model running.
    /// Every host write comes through here, initialization included.
    pub fn run_operation<T>(&self, thunk: impl FnOnce(&FormModel) -> R<T>) -> R<T> {
        let halted = self.st.borrow().halted_on.clone();
        if let Some(event) = halted {
            return Err(Halt::Halted { event });
        }
        let r = thunk(self).and_then(|v| {
            self.process_delayed()?;
            self.close_batch()?;
            Ok(v)
        });
        if let Err(Halt::Fatal { event, .. }) = &r {
            self.st.borrow_mut().halted_on = Some(event.clone());
            self.close_batch()?;
        }
        r
    }

    /// WITH-PERFORM: one action sequence, the deferred update once.
    pub fn with_perform<T>(&self, body: impl FnOnce(&FormModel) -> R<T>) -> R<T> {
        self.run_operation(|fm| {
            if fm.st.borrow().outermost {
                return body(fm);
            }
            fm.st.borrow_mut().outermost = true;
            let r = body(fm);
            fm.st.borrow_mut().outermost = false;
            let v = r?;
            fm.deferred_update()?;
            Ok(v)
        })
    }

    /// WRITE-VALUE: readonly is no effect, reported.
    pub fn write_value(&self, node: NodeId, value: &str) -> R<bool> {
        if self.readonly_p(node) {
            return Ok(false);
        }
        self.write_node_value(node, value)?;
        self.set_flags(self.node_model(Some(node)), &RRR);
        Ok(true)
    }

    /// FORM-MODEL-SET-VALUE: the revision, or None for ignored-readonly.
    pub fn form_model_set_value(&self, value: &str, key: &str) -> R<Option<u64>> {
        let Some(node) = self.bind_nodes_in(key, None)?.first().copied() else { return crate::model::unsupported("a bind that selects no node", key) };
        let w = self.with_perform(|fm| fm.write_value(node, value))?;
        Ok(if w { Some(self.st.borrow().revision) } else { None })
    }

    pub fn form_model_input(&self, node: NodeId, text: &str) -> R<bool> {
        self.with_perform(|fm| fm.write_value(node, text))
    }

    /// FIND-CONTROL by label; in a repeat, the item at its index.
    fn find_control_by_label(&self, label: &str) -> R<Option<(usize, Rctx)>> {
        for (e, rctx) in self.ui_objects()? {
            if self.ir_name(e) != "control" {
                continue;
            }
            let labelled = self.ir.named_children(e, "label").first().is_some_and(|l| self.attr(*l, "text").as_deref() == Some(label));
            if !labelled {
                continue;
            }
            let mut at_index = true;
            for (k, (key, item)) in rctx.iter().enumerate() {
                let repeat = self.ir.ancestors(e).into_iter().find(|a| self.attr(*a, "key").as_deref() == Some(key.as_str()));
                let outer: Rctx = rctx[k + 1..].to_vec();
                if let Some(r) = repeat {
                    if self.index_item(r, &outer)? != Some(*item) {
                        at_index = false;
                    }
                }
            }
            if at_index {
                return Ok(Some((e, rctx)));
            }
        }
        Ok(None)
    }

    /// FORM-MODEL-ACTIVATE :LABEL.
    pub fn activate_label(&self, label: &str) -> R<bool> {
        let Some((e, rctx)) = self.find_control_by_label(label)? else { return Ok(false) };
        self.run_operation(|fm| fm.dispatch("DOMActivate", e, rctx).map(|_| ()))?;
        Ok(true)
    }

    /// FORM-MODEL-DISPATCH.
    pub fn form_model_dispatch(&self, name: &str, id: Option<&str>) -> R<bool> {
        let t = match id {
            Some(i) => self.resolve_id(Some(i), &Vec::new())?,
            None => Some((self.models[0].ir, Vec::new())),
        };
        let Some((target, rctx)) = t else { return Ok(false) };
        self.run_operation(|fm| fm.dispatch(name, target, rctx).map(|_| ()))?;
        Ok(true)
    }

    /// SET-INDEX-OF.
    pub fn set_index_of(&self, repeat: usize, rctx: &Rctx, index: i64) -> R<()> {
        self.with_perform(|fm| {
            let n = fm.repeat_items(repeat, rctx)?.len() as i64;
            fm.set_repeat_index(repeat, rctx, index.min(n).max(0) as usize);
            let model = fm.find_model(fm.attr(repeat, "model").as_deref()).unwrap_or(0);
            fm.set_flags(Some(model), &RRR);
            Ok(())
        })
    }
}

fn xs_boolean_attr(value: Option<String>, default: bool) -> bool {
    match value {
        None => default,
        Some(v) => matches!(v.trim_matches(' '), "true" | "1"),
    }
}
