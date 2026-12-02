//! The events, run-time objects, deferred update, initialization and
//! refresh — form-events.lisp's, step for step. A run-time object is an
//! IR element and an RCTX (its repeat items, innermost first).

use crate::dom::NodeId;
use crate::eval::{OnError, Opts};
use crate::model::{acons, Flag, FormModel, Halt, Rctx, Snapshot, DEFERRED, R};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

/// One property of an event's context information (event()).
#[derive(Clone, Debug)]
pub enum EvVal {
    Str(String),
    Num(f64),
    Nodes(Vec<NodeId>),
}

/// One dispatched event (FM-EVENT).
#[derive(Clone, Debug)]
pub struct Event {
    pub name: String,
    pub target: usize,
    pub rctx: Rctx,
    pub context: Rc<Vec<(String, EvVal)>>,
    pub bubbles: bool,
    pub cancelable: bool,
    pub cancelled: Rc<Cell<bool>>,
    pub stopped: Rc<Cell<bool>>,
}

/// (NAME BUBBLES CANCELABLE), +EVENT-FLAGS+.
const EVENT_FLAGS: [(&str, bool, bool); 18] = [
    ("xforms-model-construct", true, false),
    ("xforms-model-construct-done", true, false),
    ("xforms-ready", true, false),
    ("xforms-model-destruct", false, false),
    ("xforms-rebuild", true, true),
    ("xforms-recalculate", true, true),
    ("xforms-revalidate", true, true),
    ("xforms-refresh", true, true),
    ("xforms-reset", true, true),
    ("xforms-next", false, true),
    ("xforms-previous", false, true),
    ("xforms-focus", false, true),
    ("xforms-help", true, true),
    ("xforms-hint", true, true),
    ("xforms-submit", true, true),
    ("DOMActivate", true, true),
    ("DOMFocusIn", true, false),
    ("DOMFocusOut", true, false),
];

/// EVENT-FLAGS: a predefined event's own; an xforms- one bubbles and is not
/// cancelable; a custom one as given (default true).
fn event_flags(name: &str, bubbles: Option<bool>, cancelable: Option<bool>) -> (bool, bool) {
    if let Some((_, b, c)) = EVENT_FLAGS.iter().find(|(n, _, _)| *n == name) {
        return (*b, *c);
    }
    if name.starts_with("xforms-") {
        return (true, false);
    }
    (bubbles.unwrap_or(true), cancelable.unwrap_or(true))
}

impl FormModel {
    // ------------------------------------------------------------ the IR

    pub fn ir_name(&self, e: usize) -> String {
        self.ir.name(e)
    }

    pub fn attr(&self, e: usize, name: &str) -> Option<String> {
        self.ir.attr(e, name)
    }

    pub fn bound_element_p(&self, e: usize) -> bool {
        matches!(self.ir_name(e).as_str(), "control" | "group" | "switch" | "repeat" | "itemset") && (self.ir.has(e, "ref") || self.ir.has(e, "bind"))
    }

    pub fn repeat_key_tuple(&self, repeat: usize, rctx: &Rctx) -> (String, Vec<NodeId>) {
        let items = self
            .ir
            .ancestors(repeat)
            .into_iter()
            .filter(|a| self.ir_name(*a) == "repeat")
            .map(|a| {
                let k = self.attr(a, "key").unwrap_or_default();
                rctx.iter().find(|(rk, _)| *rk == k).map(|(_, n)| *n).unwrap_or(usize::MAX)
            })
            .collect();
        (self.attr(repeat, "key").unwrap_or_default(), items)
    }

    pub fn repeat_items(&self, repeat: usize, rctx: &Rctx) -> R<Vec<NodeId>> {
        self.ui_binding_nodes(repeat, rctx, None)
    }

    /// REPEAT-INDEX, initialized from startindex at first sight.
    pub fn repeat_index(&self, repeat: usize, rctx: &Rctx) -> R<usize> {
        let key = self.repeat_key_tuple(repeat, rctx);
        if let Some(i) = self.st.borrow().repeat_indexes.get(&key) {
            return Ok(*i);
        }
        let n = self.repeat_items(repeat, rctx)?.len();
        let start = self.attr(repeat, "startindex").and_then(|s| leading_integer(&s)).unwrap_or(1);
        let i = if n == 0 { 0 } else { (start.max(1) as usize).min(n) };
        self.st.borrow_mut().repeat_indexes.insert(key, i);
        Ok(i)
    }

    pub fn set_repeat_index(&self, repeat: usize, rctx: &Rctx, index: usize) {
        let key = self.repeat_key_tuple(repeat, rctx);
        self.st.borrow_mut().repeat_indexes.insert(key, index);
        let model = self.find_model(self.attr(repeat, "model").as_deref()).unwrap_or(0);
        let mut st = self.models[model].st.borrow_mut();
        if let Some(id) = self.attr(repeat, "id") {
            if !st.changed_indexes.contains(&id) {
                st.changed_indexes.insert(0, id);
            }
        }
        let k = self.attr(repeat, "key").unwrap_or_default();
        if !st.changed_indexes.contains(&k) {
            st.changed_indexes.insert(0, k);
        }
    }

    pub fn index_item(&self, repeat: usize, rctx: &Rctx) -> R<Option<NodeId>> {
        let i = self.repeat_index(repeat, rctx)?;
        if i == 0 {
            return Ok(None);
        }
        Ok(self.repeat_items(repeat, rctx)?.get(i - 1).copied())
    }

    fn template_item(&self, template: usize, rctx: &Rctx) -> R<Option<NodeId>> {
        let repeat = self.ir.parent(template).expect("a template's repeat");
        let k = self.attr(repeat, "key").unwrap_or_default();
        match rctx.iter().find(|(rk, _)| *rk == k) {
            Some((_, n)) => Ok(Some(*n)),
            None => self.index_item(repeat, rctx),
        }
    }

    /// OUTER-CONTEXT (XForms 1.1 §7.2).
    pub fn outer_context(&self, e: usize, rctx: &Rctx) -> R<Option<NodeId>> {
        for p in self.ir.ancestors(e) {
            let name = self.ir_name(p);
            if name == "template" {
                if self.ir.parent(p).is_some_and(|r| self.ir_name(r) == "repeat") {
                    return self.template_item(p, rctx);
                }
            } else if name == "model" {
                return Ok(self.find_model(self.attr(p, "key").as_deref()).and_then(|m| self.default_root(m)));
            } else if self.bound_element_p(p) && name != "repeat" {
                return Ok(self.ui_binding_nodes(p, rctx, None)?.first().copied());
            }
        }
        Ok(self.default_root(0))
    }

    pub fn in_scope_context(&self, e: usize, rctx: &Rctx) -> R<Option<NodeId>> {
        let ctx = self.outer_context(e, rctx)?;
        let model = self.find_model(self.attr(e, "model").as_deref());
        match model {
            Some(m) if Some(m) != self.node_model(ctx) => Ok(self.default_root(m)),
            _ => Ok(ctx),
        }
    }

    /// UI-BINDING-NODES: a bind's nodes (narrowed to the in-scope node's),
    /// or ref evaluated in CONTEXT (default the in-scope context).
    pub fn ui_binding_nodes(&self, e: usize, rctx: &Rctx, context: Option<NodeId>) -> R<Vec<NodeId>> {
        if let Some(bind) = self.attr(e, "bind") {
            let ctx = self.in_scope_context(e, rctx)?;
            let Some((m, _)) = self.find_bind(&bind) else { return Err(Halt::Error(format!("no bind {bind}"))) };
            let entries = self.models[m].st.borrow().bind_nodes.get(&bind).cloned().unwrap_or_default();
            let narrowed: Vec<NodeId> = entries.iter().filter(|(_, c)| Some(*c) == ctx).map(|(n, _)| *n).collect();
            return Ok(if narrowed.is_empty() { entries.iter().map(|(n, _)| *n).collect() } else { narrowed });
        }
        if let Some(r) = self.attr(e, "ref") {
            let ctx = match context {
                Some(c) => Some(c),
                None => self.in_scope_context(e, rctx)?,
            };
            return match ctx {
                Some(c) => self.fm_nodes(&r, Some(c), Opts { on_error: OnError::Binding, target: Some(e), ..Default::default() }),
                None => Ok(Vec::new()),
            };
        }
        Ok(Vec::new())
    }

    /// UI-OBJECTS: every run-time UI object, document order.
    pub fn ui_objects(&self) -> R<Vec<(usize, Rctx)>> {
        let mut acc = Vec::new();
        fn walk(fm: &FormModel, e: usize, rctx: &Rctx, acc: &mut Vec<(usize, Rctx)>) -> R<()> {
            for c in fm.ir.element_children(e) {
                let name = fm.ir_name(c);
                if name == "repeat" {
                    acc.push((c, rctx.clone()));
                    if let Some(t) = fm.ir.named_children(c, "template").first() {
                        let k = fm.attr(c, "key").unwrap_or_default();
                        for item in fm.repeat_items(c, rctx)? {
                            walk(fm, *t, &acons(&k, item, rctx), acc)?;
                        }
                    }
                } else if matches!(name.as_str(), "control" | "group" | "switch" | "case") {
                    acc.push((c, rctx.clone()));
                    walk(fm, c, rctx, acc)?;
                }
            }
            Ok(())
        }
        if let Some(ui) = self.ir.named_children(self.ir_root(), "ui").first() {
            walk(self, *ui, &Vec::new(), &mut acc)?;
        }
        Ok(acc)
    }

    /// ELEMENT-BY-ID: never a bind, an idref, nor a target.
    pub fn element_by_id(&self, id: &str) -> Option<usize> {
        self.ir.descendants(self.ir_root()).into_iter().find(|e| self.attr(*e, "id").as_deref() == Some(id) && !matches!(self.ir_name(*e).as_str(), "bind" | "idref"))
    }

    /// RESOLVE-ID (XForms 1.1 §4.7.1).
    pub fn resolve_id(&self, id: Option<&str>, rctx: &Rctx) -> R<Option<(usize, Rctx)>> {
        let Some(e) = id.and_then(|i| self.element_by_id(i)) else { return Ok(None) };
        let mut target: Rctx = Vec::new();
        let repeats: Vec<usize> = self.ir.ancestors(e).into_iter().filter(|a| self.ir_name(*a) == "repeat").collect();
        for r in repeats.into_iter().rev() {
            let k = self.attr(r, "key").unwrap_or_default();
            let item = match rctx.iter().find(|(rk, _)| *rk == k) {
                Some((_, n)) => *n,
                None => match self.index_item(r, &target)? {
                    Some(n) => n,
                    None => return Ok(None),
                },
            };
            target = acons(&k, item, &target);
        }
        Ok(Some((e, target)))
    }

    pub fn repeat_index_by_id(&self, id: &str) -> R<Option<usize>> {
        match self.resolve_id(Some(id), &Vec::new())? {
            Some((e, rctx)) if self.ir_name(e) == "repeat" => Ok(Some(self.repeat_index(e, &rctx)?)),
            _ => Ok(None),
        }
    }

    // ------------------------------------------------------------ listeners

    fn observers_of(&self, listen: usize, action: usize) -> Vec<usize> {
        if let Some(key) = self.attr(listen, "observer") {
            return self.ir.descendants(self.ir_root()).into_iter().filter(|e| self.attr(*e, "key").as_deref() == Some(key.as_str()) && !matches!(self.ir_name(*e).as_str(), "bind" | "instance" | "action")).collect();
        }
        if self.ir.has(listen, "observer-element") {
            return self.ir.parent(action).into_iter().collect();
        }
        if let Some(h) = self.attr(listen, "observer-host") {
            let root = self.ir_root();
            return vec![if h.contains("body") { self.ir.named_children(root, "ui").first().copied().unwrap_or(root) } else { root }];
        }
        Vec::new()
    }

    fn listener_table(&self) -> Rc<HashMap<usize, Vec<(usize, usize)>>> {
        if let Some(t) = &self.st.borrow().listeners {
            return Rc::clone(t);
        }
        let mut table: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for listen in self.ir.descendants(self.ir_root()).into_iter().filter(|e| self.ir_name(*e) == "listen") {
            let action = self.ir.parent(listen).expect("a listen's action");
            for o in self.observers_of(listen, action) {
                table.entry(o).or_default().push((listen, action));
            }
        }
        let t = Rc::new(table);
        self.st.borrow_mut().listeners = Some(Rc::clone(&t));
        t
    }

    fn listener_fires(&self, listen: usize, ev: &Event, phase: &str) -> bool {
        self.attr(listen, "event").as_deref() == Some(ev.name.as_str()) && self.attr(listen, "phase").as_deref() == Some(phase) && self.attr(listen, "target").is_none_or(|t| Some(t) == self.attr(ev.target, "id"))
    }

    /// HANDLER-COPIES (XForms 1.1 §9.3.3).
    fn handler_copies(&self, action: usize, rctx: &Rctx) -> R<Vec<Rctx>> {
        let open: Vec<usize> = self.ir.ancestors(action).into_iter().filter(|a| self.ir_name(*a) == "repeat").collect::<Vec<_>>().into_iter().rev().filter(|r| {
            let k = self.attr(*r, "key").unwrap_or_default();
            !rctx.iter().any(|(rk, _)| *rk == k)
        }).collect();
        fn expand(fm: &FormModel, repeats: &[usize], rc: Rctx) -> R<Vec<Rctx>> {
            match repeats.first() {
                None => Ok(vec![rc]),
                Some(r) => {
                    let k = fm.attr(*r, "key").unwrap_or_default();
                    let mut out = Vec::new();
                    for item in fm.repeat_items(*r, &rc)? {
                        out.extend(expand(fm, &repeats[1..], acons(&k, item, &rc))?);
                    }
                    Ok(out)
                }
            }
        }
        expand(self, &open, rctx.clone())
    }

    fn notify_observer(&self, observer: usize, ev: &Event, phase: &str) -> R<()> {
        let table = self.listener_table();
        let Some(pairs) = table.get(&observer) else { return Ok(()) };
        for (listen, action) in pairs.clone() {
            if self.listener_fires(listen, ev, phase) {
                for rctx in self.handler_copies(action, &ev.rctx)? {
                    let copy = Event { rctx, ..ev.clone() };
                    self.run_handler(action, &copy)?;
                }
                if self.attr(listen, "propagate").as_deref() == Some("stop") {
                    ev.stopped.set(true);
                }
                if self.attr(listen, "default-action").as_deref() == Some("cancel") && ev.cancelable {
                    ev.cancelled.set(true);
                }
            }
        }
        Ok(())
    }

    fn event_label(&self, target: usize) -> String {
        self.attr(target, "key").or_else(|| self.attr(target, "id")).unwrap_or_else(|| self.ir_name(target))
    }

    /// DISPATCH-EVENT: capture, target, bubble, then the default action.
    pub fn dispatch_event(&self, name: &str, target: usize, rctx: Rctx, context: Vec<(String, EvVal)>, bubbles: Option<bool>, cancelable: Option<bool>) -> R<Event> {
        let (b, c) = event_flags(name, bubbles, cancelable);
        let ev = Event { name: name.to_string(), target, rctx, context: Rc::new(context), bubbles: b, cancelable: c, cancelled: Rc::new(Cell::new(false)), stopped: Rc::new(Cell::new(false)) };
        let ancestors = self.ir.ancestors(target);
        let label = self.event_label(target);
        self.st.borrow_mut().trace.push((name.to_string(), label));
        for o in ancestors.iter().rev() {
            if !ev.stopped.get() {
                self.notify_observer(*o, &ev, "capture")?;
            }
        }
        if !ev.stopped.get() {
            self.notify_observer(target, &ev, "default")?;
        }
        if b {
            for o in &ancestors {
                if !ev.stopped.get() {
                    self.notify_observer(*o, &ev, "default")?;
                }
            }
        }
        if !ev.cancelled.get() {
            self.default_action(&ev)?;
        }
        Ok(ev)
    }

    pub fn dispatch(&self, name: &str, target: usize, rctx: Rctx) -> R<Event> {
        self.dispatch_event(name, target, rctx, Vec::new(), None, None)
    }

    /// RAISE-EXCEPTION (XForms 1.1 §4.5): the halt to propagate.
    pub fn raise_exception(&self, name: &str, target: Option<usize>, message: &str) -> Halt {
        let target = target.or_else(|| self.models.first().map(|m| m.ir)).unwrap_or_else(|| self.ir_root());
        let raising = self.st.borrow().raising.clone();
        if raising.is_none() {
            self.st.borrow_mut().raising = Some(name.to_string());
            let r = self.dispatch_event(name, target, Vec::new(), vec![("error-message".into(), EvVal::Str(message.into())), ("resource-uri".into(), EvVal::Str(message.into()))], None, None);
            self.st.borrow_mut().raising = None;
            if let Err(h) = r {
                return h;
            }
        }
        let event = self.st.borrow().raising.clone().unwrap_or_else(|| name.to_string());
        Halt::Fatal { event, message: message.to_string() }
    }

    fn event_model(&self, ev: &Event) -> Option<usize> {
        if self.ir_name(ev.target) == "model" {
            self.find_model(self.attr(ev.target, "key").as_deref())
        } else {
            None
        }
    }

    /// DEFAULT-ACTION (XForms 1.1 §4).
    fn default_action(&self, ev: &Event) -> R<()> {
        let name = ev.name.as_str();
        let model = self.event_model(ev);
        match (model, name) {
            (Some(m), "xforms-model-construct") => self.construct_model(m),
            (Some(_), "xforms-model-construct-done") => self.initialize_ui(),
            (Some(m), "xforms-rebuild") => self.model_behavior(m, Flag::Rebuild),
            (Some(m), "xforms-recalculate") => self.model_behavior(m, Flag::Recalculate),
            (Some(m), "xforms-revalidate") => self.model_behavior(m, Flag::Revalidate),
            (Some(m), "xforms-refresh") => self.model_behavior(m, Flag::Refresh),
            (Some(m), "xforms-reset") => self.reset_model(m),
            (_, "xforms-focus") => self.focus(ev.target, &ev.rctx),
            (_, "xforms-help") => self.help_message(ev.target, &ev.rctx, "help"),
            (_, "xforms-hint") => self.help_message(ev.target, &ev.rctx, "hint"),
            _ if name.len() > 10 && name.ends_with("-exception") => {
                let message = ev.context.iter().find(|(k, _)| k == "error-message").map(|(_, v)| if let EvVal::Str(s) = v { s.clone() } else { String::new() }).unwrap_or_default();
                Err(Halt::Fatal { event: name.to_string(), message })
            }
            _ if name == "DOMActivate" && self.attr(ev.target, "kind").as_deref() == Some("submit") => crate::model::unsupported("submission", "a submit control activated"),
            _ => Ok(()),
        }
    }

    // ------------------------------------------------------------ deferred update

    pub fn model_behavior(&self, model: usize, flag: Flag) -> R<()> {
        self.models[model].st.borrow_mut().flags.retain(|f| *f != flag);
        match flag {
            Flag::Rebuild => {
                self.rebuild(model)?;
                self.record_change(crate::model::Change::Rebuilt);
                Ok(())
            }
            Flag::Recalculate => self.recalculate(model),
            Flag::Revalidate => self.revalidate(model),
            Flag::Refresh => self.refresh(model),
        }
    }

    /// DEFERRED-UPDATE (XForms 1.1 §10).
    pub fn deferred_update(&self) -> R<()> {
        for m in 0..self.models.len() {
            for flag in DEFERRED {
                let set = self.models[m].st.borrow().flags.contains(&flag);
                if set {
                    self.models[m].st.borrow_mut().flags.retain(|f| *f != flag);
                    self.dispatch(&format!("xforms-{}", flag.name()), self.models[m].ir, Vec::new())?;
                }
            }
        }
        Ok(())
    }

    /// RUN-HANDLER: an outermost handler is followed by the deferred update.
    pub fn run_handler(&self, action: usize, ev: &Event) -> R<()> {
        if self.st.borrow().outermost {
            return self.perform_action(action, ev);
        }
        self.st.borrow_mut().outermost = true;
        let r = self.perform_action(action, ev);
        self.st.borrow_mut().outermost = false;
        r?;
        self.deferred_update()
    }

    // ------------------------------------------------------------ initialization

    fn check_extension_functions(&self, model: usize) -> R<()> {
        let Some(src) = self.models[model].source else { return Ok(()) };
        let Some(declared) = self.source.attr(src, "functions") else { return Ok(()) };
        for name in declared.split_whitespace() {
            if !crate::functions::is_declared_name(name) {
                return Err(self.raise_exception("xforms-compute-exception", Some(self.models[model].ir), &format!("no implementation of the declared extension function {name}")));
            }
        }
        Ok(())
    }

    fn construct_model(&self, model: usize) -> R<()> {
        self.check_extension_functions(model)?;
        let link = self.st.borrow().failed_links.iter().find(|(m, _)| *m == model).map(|(_, l)| l.clone());
        if let Some(l) = link {
            return Err(self.raise_exception("xforms-link-exception", Some(self.models[model].ir), &l));
        }
        self.rebuild(model)?;
        self.recalculate(model)?;
        self.revalidate(model)?;
        self.models[model].st.borrow_mut().flags.clear();
        Ok(())
    }

    fn lazy_instances(&self) -> R<()> {
        for m in 0..self.models.len() {
            if !self.models[m].instances.borrow().is_empty() {
                continue;
            }
            let key = self.models[m].key.clone();
            let controls: Vec<(usize, Rctx)> = self.ui_objects()?.into_iter().filter(|(e, _)| self.ir_name(*e) == "control" && self.attr(*e, "model").as_deref() == Some(key.as_str()) && self.ir.has(*e, "ref")).collect();
            if controls.is_empty() {
                continue;
            }
            let doc = self.store.new_document();
            let root = self.store.new_element("", "", "instanceData");
            self.store.append_child(doc, root);
            self.models[m].instances.borrow_mut().push(crate::model::Instance { key: "instanceData".into(), id: None, ir: None, doc: Some(doc) });
            for (e, _) in controls {
                let r = self.attr(e, "ref").unwrap_or_default();
                if !qname_p(&r) {
                    return Err(self.raise_exception("xforms-binding-exception", Some(e), &format!("{r:?} is not a QName to create an instance node from")));
                }
                if self.fm_nodes(&r, Some(root), Opts::default())?.is_empty() {
                    let local = r.split_once(':').map(|(_, l)| l).unwrap_or(&r).to_string();
                    let el = self.store.new_element("", "", &local);
                    self.store.append_child(root, el);
                }
            }
            self.construct_model(m)?;
        }
        Ok(())
    }

    fn ui_expression_check(&self, e: usize, rctx: &Rctx) -> R<()> {
        if self.bound_element_p(e) {
            self.ui_binding_nodes(e, rctx, None)?;
        }
        for x in self.ir.named_children(e, "expression") {
            let ctx = self.in_scope_context(e, rctx)?;
            self.fm_eval(&self.attr(x, "expr").unwrap_or_default(), ctx, Opts { target: Some(e), on_error: OnError::Binding, ..Default::default() })?;
        }
        Ok(())
    }

    /// INITIALIZE-UI: xforms-model-construct-done's default action, once.
    fn initialize_ui(&self) -> R<()> {
        if self.st.borrow().ui_ready {
            return Ok(());
        }
        self.st.borrow_mut().ui_ready = true;
        self.lazy_instances()?;
        for (e, rctx) in self.ui_objects()? {
            self.ui_expression_check(e, &rctx)?;
            if self.ir_name(e) == "repeat" {
                self.repeat_index(e, &rctx)?;
            }
            let snap = self.control_snapshot(e, &rctx)?;
            self.st.borrow_mut().control_states.insert(object_key(e, &rctx), snap);
        }
        Ok(())
    }

    fn snapshot_instances(&self) {
        for m in &self.models {
            let docs: Vec<Option<NodeId>> = m.instances.borrow().iter().map(|i| i.doc).collect();
            let copies = docs.into_iter().map(|d| d.and_then(|d| self.store.document_element(d)).map(|e| self.store.copy_into_document(e))).collect();
            m.st.borrow_mut().initial = copies;
        }
    }

    /// INITIALIZE-FORM (XForms 1.1 §4.2): revision 0 — its changes are no
    /// batch, even the one a halting initialization closes (cl decision 527).
    pub fn initialize_form(&self) -> R<()> {
        let r = self.run_operation(|fm| {
            for m in &fm.models {
                fm.dispatch("xforms-model-construct", m.ir, Vec::new())?;
            }
            for m in &fm.models {
                fm.dispatch("xforms-model-construct-done", m.ir, Vec::new())?;
            }
            for m in &fm.models {
                fm.dispatch("xforms-ready", m.ir, Vec::new())?;
            }
            fm.snapshot_instances();
            Ok(())
        });
        {
            let mut st = self.st.borrow_mut();
            st.batches.clear();
            st.revision = 0;
        }
        r?;
        self.reset_state_baseline()
    }

    // ------------------------------------------------------------ refresh

    fn object_model(&self, e: usize, rctx: &Rctx) -> R<Option<usize>> {
        let node = self.ui_binding_nodes(e, rctx, None)?.first().copied();
        Ok(self.node_model(node).or_else(|| self.find_model(self.attr(e, "model").as_deref())))
    }

    /// CONTROL-SNAPSHOT.
    pub fn control_snapshot(&self, e: usize, rctx: &Rctx) -> R<Snapshot> {
        match self.ui_binding_nodes(e, rctx, None)?.first().copied() {
            Some(node) => {
                let value = self.store.string_value(node);
                let in_range = if self.attr(e, "kind").as_deref() == Some("range") { Some(self.in_range(e, &value)) } else { None };
                Ok(Snapshot { value: Some(value), node: Some(node), valid: self.valid_p(node)?, relevant: self.relevant_p(node), required: self.required_p(node), readonly: self.readonly_p(node), in_range })
            }
            None => Ok(Snapshot { value: None, node: None, valid: false, relevant: false, required: false, readonly: false, in_range: None }),
        }
    }

    fn in_range(&self, range: usize, value: &str) -> bool {
        let n = crate::functions::node_number_string(value);
        let start = self.attr(range, "start").map(|s| crate::functions::node_number_string(&s));
        let end = self.attr(range, "end").map(|s| crate::functions::node_number_string(&s));
        !n.is_nan() && start.is_none_or(|s| s.is_nan() || n >= s) && end.is_none_or(|e| e.is_nan() || n <= e)
    }

    /// REFRESH (XForms 1.1 §4.3.4). A control whose value changed because
    /// it is bound to another node puts that node in the change feed's
    /// batch as a value change (decision 458), and one rebound from a node
    /// to another each state the two differ in (decision 494): the feed is
    /// complete for a target that reads no frames.
    fn refresh(&self, model: usize) -> R<()> {
        if !self.st.borrow().ui_ready {
            return Ok(());
        }
        for (e, rctx) in self.ui_objects()? {
            if self.bound_element_p(e) && self.ir_name(e) != "repeat" && self.object_model(e, &rctx)? == Some(model) {
                let key = object_key(e, &rctx);
                let old = self.st.borrow().control_states.get(&key).cloned();
                let new = self.control_snapshot(e, &rctx)?;
                self.st.borrow_mut().control_states.insert(key, new.clone());
                if let Some(old) = old {
                    let value_changed = self.ir_name(e) == "control" && old.value != new.value && new.value.is_some();
                    // a control now bound to ANOTHER node, with another value:
                    // no write recorded it, so the feed takes the node it
                    // reads now, as a value change (decision 458)
                    if value_changed && old.node != new.node {
                        if let Some(n) = new.node {
                            self.record_change(crate::model::Change::Value(n));
                        }
                    }
                    // and, rebound from one node to another, each state the
                    // two differ in: the new node's own state may not have
                    // changed, so the batch's baseline does not see it
                    // (decision 494)
                    if let (Some(_), Some(n)) = (old.node, new.node) {
                        if old.node != new.node {
                            for (mip, was, now) in [("relevant", old.relevant, new.relevant), ("readonly", old.readonly, new.readonly), ("required", old.required, new.required), ("valid", old.valid, new.valid)] {
                                if was != now {
                                    self.record_change(crate::model::Change::State(n, mip));
                                }
                            }
                        }
                    }
                    for name in state_events(&old, &new, value_changed) {
                        self.dispatch(name, e, rctx.clone())?;
                    }
                }
            }
        }
        Ok(())
    }

    /// RESET-MODEL (XForms 1.1 §4.3.5).
    fn reset_model(&self, model: usize) -> R<()> {
        let initial = self.models[model].st.borrow().initial.clone();
        let n = self.models[model].instances.borrow().len();
        for (i, saved) in initial.into_iter().enumerate().take(n) {
            if let Some(saved) = saved {
                let e = self.store.document_element(saved).expect("a saved instance's element");
                let doc = self.store.copy_into_document(e);
                self.models[model].instances.borrow_mut()[i].doc = Some(doc);
            }
        }
        self.record_change(crate::model::Change::Rebuilt);
        for name in ["xforms-rebuild", "xforms-recalculate", "xforms-revalidate", "xforms-refresh"] {
            self.dispatch(name, self.models[model].ir, Vec::new())?;
        }
        Ok(())
    }

    fn help_message(&self, target: usize, rctx: &Rctx, which: &str) -> R<()> {
        let Some(support) = self.ir.named_children(target, which).first().copied() else { return Ok(()) };
        let text = if self.ir.has(support, "ref") || self.ir.has(support, "bind") {
            self.ui_binding_nodes(support, rctx, None)?.first().map(|n| self.store.string_value(*n)).unwrap_or_default()
        } else if let Some(x) = self.ir.named_children(support, "expression").first() {
            let ctx = self.in_scope_context(support, rctx)?;
            self.fm_string(&self.attr(*x, "expr").unwrap_or_default(), ctx, Opts { on_error: OnError::Value, ..Default::default() })?
        } else {
            self.attr(support, "text").unwrap_or_default()
        };
        self.st.borrow_mut().messages.push((if which == "help" { "modeless" } else { "ephemeral" }.into(), text));
        Ok(())
    }

    /// FOCUS (XForms 1.1 §4.3.7).
    fn focus(&self, target: usize, rctx: &Rctx) -> R<()> {
        let node = if self.bound_element_p(target) { self.ui_binding_nodes(target, rctx, None)?.first().copied() } else { None };
        let previous = self.st.borrow().focused.clone();
        if node.is_none_or(|n| self.relevant_p(n)) {
            let repeats: Vec<usize> = self.ir.ancestors(target).into_iter().filter(|a| self.ir_name(*a) == "repeat").collect();
            for (k, (key, item)) in rctx.iter().enumerate() {
                if let Some(repeat) = repeats.iter().find(|r| self.attr(**r, "key").as_deref() == Some(key.as_str())) {
                    let outer: Rctx = rctx[k + 1..].to_vec();
                    let items = self.repeat_items(*repeat, &outer)?;
                    if let Some(pos) = items.iter().position(|n| n == item) {
                        self.set_repeat_index(*repeat, &outer, pos + 1);
                    }
                }
            }
            let same = previous.as_ref().is_some_and(|(e, r)| *e == target && r == rctx);
            if !same {
                self.st.borrow_mut().focused = Some((target, rctx.clone()));
                if let Some((e, r)) = previous {
                    self.dispatch("DOMFocusOut", e, r)?;
                }
                self.dispatch("DOMFocusIn", target, rctx.clone())?;
            }
        }
        Ok(())
    }
}

pub fn object_key(e: usize, rctx: &Rctx) -> (usize, Vec<NodeId>) {
    (e, rctx.iter().map(|(_, n)| *n).collect())
}

/// STATE-EVENTS, in XForms 1.1 §4.6.7's order.
fn state_events(old: &Snapshot, new: &Snapshot, value_changed: bool) -> Vec<&'static str> {
    let mut v = Vec::new();
    if value_changed {
        v.push("xforms-value-changed");
    }
    for (was, now, yes, no) in [(old.valid, new.valid, "xforms-valid", "xforms-invalid"), (old.relevant, new.relevant, "xforms-enabled", "xforms-disabled"), (old.required, new.required, "xforms-required", "xforms-optional"), (old.readonly, new.readonly, "xforms-readonly", "xforms-readwrite")] {
        if value_changed || was != now {
            v.push(if now { yes } else { no });
        }
    }
    if let (Some(was), Some(now)) = (old.in_range, new.in_range) {
        if was != now {
            v.push(if now { "xforms-in-range" } else { "xforms-out-of-range" });
        }
    }
    v
}

fn qname_p(s: &str) -> bool {
    let ok = |p: &str| {
        let mut c = p.chars();
        c.next().is_some_and(|f| f.is_ascii_alphabetic() || f == '_') && c.all(|x| x.is_ascii_alphanumeric() || matches!(x, '-' | '_' | '.'))
    };
    match s.split_once(':') {
        Some((p, l)) => ok(p) && ok(l),
        None => ok(s),
    }
}

/// PARSE-INTEGER :JUNK-ALLOWED T: the leading integer, if any.
fn leading_integer(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (neg, body) = match t.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = body.chars().take_while(|c| c.is_ascii_digit()).collect();
    let v: i64 = digits.parse().ok()?;
    Some(if neg { -v } else { v })
}
