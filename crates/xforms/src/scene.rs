//! The scene target's generic scene and its canonical frames
//! (form-scene.lisp; docs/backlog/xforms-scene.xhtml §4 in the cl tree).
//! Every rule here is a rule of the frame form, compared BYTE FOR BYTE with
//! the CL producer's (decision 405): change one only with docs/backlog/xforms-scene.xhtml §4.
//!
//! IDENTITY. A repeat item's id is minted once, in ui-objects document
//! order, from one counter per form ("i1", "i2", …), never reused. A scene
//! id is the object's IR key and "~ID" for each repeat item around it,
//! outermost first; a repeat item's group is its repeat's key and the same
//! chain ending with its own id; a control's text is its id with "~t"; the
//! root is "scene". The feed key goes in s:key; it may change, the id never.
//!
//! The authored scene (substrates, host AVTs: cl plan-0251) is stage 2.

use crate::dom::NodeId;
use crate::eval::{OnError, Opts};
use crate::model::{FormModel, Rctx, R};
use std::collections::HashMap;

pub const SCENE_NS: &str = "http://afluentlife.com/ns/ui-scene";
pub const SVG_NS: &str = "http://www.w3.org/2000/svg";

/// An item: (ID, PARENT, TAG, ATTRS sorted by name, TEXT).
#[derive(Clone, Debug, PartialEq)]
pub struct SceneItem {
    pub id: String,
    pub parent: Option<String>,
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Remove(String),
    Move(String, String, Option<String>),
    Insert(SceneItem, Option<String>),
    Set(String, String, Option<String>),
    Content(String, String),
}

impl FormModel {
    /// ITEM-ID: minted at first sight, never reused.
    pub fn item_id(&self, node: NodeId) -> String {
        if let Some(i) = self.st.borrow().item_ids.get(&node) {
            return i.clone();
        }
        let mut st = self.st.borrow_mut();
        st.next_item_id += 1;
        let id = format!("i{}", st.next_item_id);
        st.item_ids.insert(node, id.clone());
        id
    }

    fn mint_item_ids(&self, objects: &[(usize, Rctx)]) -> R<()> {
        for (e, rctx) in objects {
            if self.ir_name(*e) == "repeat" {
                for item in self.repeat_items(*e, rctx)? {
                    self.item_id(item);
                }
            }
        }
        Ok(())
    }

    /// SCENE-SUFFIX: the "~ID" chain, outermost first.
    fn scene_suffix(&self, rctx: &Rctx) -> String {
        rctx.iter().rev().map(|(_, n)| format!("~{}", self.item_id(*n))).collect()
    }

    fn rctx_of(&self, e: usize, rctx: &Rctx) -> Rctx {
        let keys: Vec<String> = self.ir.ancestors(e).into_iter().filter(|a| self.ir_name(*a) == "repeat").filter_map(|a| self.attr(a, "key")).collect();
        rctx.iter().filter(|(k, _)| keys.contains(k)).cloned().collect()
    }

    fn scene_object_id(&self, e: usize, rctx: &Rctx) -> String {
        format!("{}{}", self.attr(e, "key").unwrap_or_default(), self.scene_suffix(&self.rctx_of(e, rctx)))
    }

    fn scene_item_group_id(&self, repeat: usize, rctx: &Rctx, item: NodeId) -> String {
        let key = self.attr(repeat, "key").unwrap_or_default();
        format!("{key}{}", self.scene_suffix(&crate::model::acons(&key, item, &self.rctx_of(repeat, rctx))))
    }

    fn scene_parent_id(&self, e: usize, rctx: &Rctx) -> String {
        for a in self.ir.ancestors(e) {
            let name = self.ir_name(a);
            if name == "template" {
                let repeat = self.ir.parent(a).expect("a template's repeat");
                let k = self.attr(repeat, "key").unwrap_or_default();
                let item = rctx.iter().find(|(rk, _)| *rk == k).map(|(_, n)| *n).expect("the template's item in RCTX");
                return self.scene_item_group_id(repeat, rctx, item);
            }
            if matches!(name.as_str(), "switch" | "case" | "repeat" | "control" | "group") {
                return self.scene_object_id(a, rctx);
            }
        }
        "scene".into()
    }

    /// CONTROL-SCENE-VALUE.
    fn control_scene_value(&self, e: usize, rctx: &Rctx, s: Option<&crate::targets::ObjectState>) -> R<Option<String>> {
        if matches!(self.attr(e, "kind").as_deref(), Some("trigger" | "submit")) {
            return Ok(None);
        }
        if let Some(s) = s {
            return Ok(Some(s.value.clone()));
        }
        if self.attr(e, "kind").as_deref() == Some("output") {
            if let Some(x) = self.ir.named_children(e, "expression").into_iter().find(|x| self.attr(*x, "attribute").as_deref() == Some("value")) {
                let ctx = self.in_scope_context(e, rctx)?;
                return Ok(Some(self.fm_string(&self.attr(x, "expr").unwrap_or_default(), ctx, Opts { on_error: OnError::Value, ..Default::default() })?));
            }
        }
        Ok(None)
    }

    /// OBJECT-LABEL: E's label as its generic scene item carries it in
    /// s:label (cl plan-0254 H8; XForms 1.1 §8.2.1) — with a binding, the
    /// first node's string value ("" for none); with a value expression,
    /// that in E's in-scope context; else its inline text. None when E has
    /// no label.
    fn object_label(&self, e: usize, rctx: &Rctx) -> R<Option<String>> {
        let Some(label) = self.ir.named_children(e, "label").first().copied() else { return Ok(None) };
        if self.attr(label, "ref").is_some() || self.attr(label, "bind").is_some() {
            return Ok(Some(self.ui_binding_nodes(label, rctx, None)?.first().map(|n| self.store.string_value(*n)).unwrap_or_default()));
        }
        if let Some(x) = self.ir.named_children(label, "expression").first() {
            let ctx = self.in_scope_context(e, rctx)?;
            return Ok(Some(self.fm_string(&self.attr(*x, "expr").unwrap_or_default(), ctx, Opts { on_error: OnError::Value, ..Default::default() })?));
        }
        Ok(Some(self.attr(label, "text").unwrap_or_default()))
    }

    /// OBJECT-ITEMS: the run-time UI object's items under PARENT.
    fn object_items(&self, e: usize, rctx: &Rctx, parent: &str) -> R<Vec<SceneItem>> {
        let id = self.scene_object_id(e, rctx);
        let name = self.ir_name(e);
        let key = self.object_feed_key(e, rctx)?;
        let mut items = Vec::new();
        let mut add = |id: String, parent: &str, tag: &str, attrs: Vec<(&str, Option<String>)>, text: Option<String>| {
            items.push(SceneItem { id, parent: Some(parent.to_string()), tag: tag.into(), attrs: scene_attrs(attrs), text });
        };
        match name.as_str() {
            "repeat" => {
                add(id.clone(), parent, "g", vec![("s:key", Some(key))], None);
                let index = self.repeat_index(e, rctx)?;
                let positions = self.item_positions(e, rctx)?;
                let rkey = self.attr(e, "key").unwrap_or_default();
                for (k, item) in self.repeat_items(e, rctx)?.into_iter().enumerate() {
                    let pos = k + 1;
                    let mut ps = positions.clone();
                    ps.push(pos);
                    add(self.scene_item_group_id(e, rctx, item), &id, "g", vec![("class", (pos == index).then(|| "current".to_string())), ("s:key", Some(crate::targets::item_key(&rkey, &ps)))], None);
                }
            }
            "switch" => add(id, parent, "g", vec![("s:key", Some(key))], None),
            "case" => {
                let sw = self.ir.parent(e).expect("a case's switch");
                let visible = self.selected_case(sw, rctx) == Some(e);
                add(id, parent, "g", vec![("s:key", Some(key)), ("visibility", Some(if visible { "visible" } else { "hidden" }.into()))], None);
            }
            "control" | "group" => {
                let s = self.object_state(e, rctx)?;
                let class = s.as_ref().map(|s| format!("{}{}{}", s.validity.name(), if s.readonly { " readonly" } else { "" }, if s.required { " required" } else { "" }));
                let vis = s.as_ref().map(|s| if s.relevant { "visible" } else { "hidden" }.to_string());
                // cl plan-0254 H8: what a player names the control by
                let label = self.object_label(e, rctx)?;
                add(id.clone(), parent, "g", vec![("class", class), ("s:key", Some(key)), ("s:label", label), ("visibility", vis)], None);
                if name == "control" {
                    if let Some(v) = self.control_scene_value(e, rctx, s.as_ref())? {
                        add(format!("{id}~t"), &id, "text", Vec::new(), Some(v));
                    }
                }
            }
            _ => {}
        }
        Ok(items)
    }

    /// FORM-SCENE: the generic scene, items in document order.
    pub fn form_scene(&self) -> R<Vec<SceneItem>> {
        let objects = self.ui_objects()?;
        self.mint_item_ids(&objects)?;
        let mut out = vec![SceneItem { id: "scene".into(), parent: None, tag: "svg".into(), attrs: Vec::new(), text: None }];
        for (e, rctx) in &objects {
            let parent = self.scene_parent_id(*e, rctx);
            out.extend(self.object_items(*e, rctx, &parent)?);
        }
        Ok(out)
    }
}

fn scene_attrs(pairs: Vec<(&str, Option<String>)>) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = pairs.into_iter().filter_map(|(k, v)| v.map(|v| (k.to_string(), v))).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// SCENE-DIFF: removes, moves, inserts, sets, contents (§4.2's order).
pub fn scene_diff(old: &[SceneItem], new: &[SceneItem]) -> Vec<Op> {
    let oi: HashMap<&str, &SceneItem> = old.iter().map(|i| (i.id.as_str(), i)).collect();
    let ni: HashMap<&str, &SceneItem> = new.iter().map(|i| (i.id.as_str(), i)).collect();
    let children = |scene: &[SceneItem]| {
        let mut h: HashMap<String, Vec<String>> = HashMap::new();
        for i in scene {
            if let Some(p) = &i.parent {
                h.entry(p.clone()).or_default().push(i.id.clone());
            }
        }
        h
    };
    let (ok, nk) = (children(old), children(new));
    let retained = |id: &str| oi.contains_key(id) && ni.contains_key(id);
    let mut ops = Vec::new();
    for o in old {
        if !ni.contains_key(o.id.as_str()) && o.parent.as_deref().is_none_or(|p| ni.contains_key(p)) {
            ops.push(Op::Remove(o.id.clone()));
        }
    }
    for n in new {
        if retained(&n.id) {
            let was: Vec<&String> = ok.get(&n.id).map(|v| v.iter().filter(|c| retained(c)).collect()).unwrap_or_default();
            let now: Vec<&String> = nk.get(&n.id).map(|v| v.iter().filter(|c| retained(c)).collect()).unwrap_or_default();
            if was != now {
                for (k, c) in now.iter().enumerate() {
                    ops.push(Op::Move((*c).clone(), n.id.clone(), now.get(k + 1).map(|x| (*x).clone())));
                }
            }
        }
    }
    for n in new {
        if !oi.contains_key(n.id.as_str()) {
            let siblings = n.parent.as_ref().and_then(|p| nk.get(p)).cloned().unwrap_or_default();
            let after = siblings.iter().position(|s| *s == n.id).map(|p| &siblings[p + 1..]).unwrap_or(&[]);
            ops.push(Op::Insert(n.clone(), after.iter().find(|s| retained(s)).cloned()));
        }
    }
    let mut sets = Vec::new();
    let mut contents = Vec::new();
    for n in new {
        if let Some(o) = oi.get(n.id.as_str()) {
            let mut names: Vec<&String> = o.attrs.iter().chain(n.attrs.iter()).map(|(k, _)| k).collect();
            names.sort();
            names.dedup();
            for name in names {
                let was = o.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v);
                let now = n.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v);
                if was != now {
                    sets.push(Op::Set(n.id.clone(), name.clone(), now.cloned()));
                }
            }
            if o.text != n.text {
                contents.push(Op::Content(n.id.clone(), n.text.clone().unwrap_or_default()));
            }
        }
    }
    ops.extend(sets);
    ops.extend(contents);
    ops
}

/// SCENE-ESCAPE: & < > and carriage return everywhere; " tab newline in an
/// attribute; NEL and LINE SEPARATOR as character references everywhere
/// (decision 422), so a line-based reader never sees a line end in a value.
pub fn scene_escape(s: &str, attribute: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '\r' => o.push_str("&#13;"),
            '\u{85}' => o.push_str("&#133;"),
            '\u{2028}' => o.push_str("&#8232;"),
            '"' if attribute => o.push_str("&quot;"),
            '\t' if attribute => o.push_str("&#9;"),
            '\n' if attribute => o.push_str("&#10;"),
            _ => o.push(c),
        }
    }
    o
}

fn write_element(out: &mut String, qname: &str, attrs: &[(String, String)], text: Option<&str>) {
    out.push('<');
    out.push_str(qname);
    let mut a = attrs.to_vec();
    a.sort_by(|x, y| x.0.cmp(&y.0));
    for (k, v) in &a {
        out.push_str(&format!(" {k}=\"{}\"", scene_escape(v, true)));
    }
    match text {
        Some(t) if !t.is_empty() => out.push_str(&format!(">{}</{qname}>", scene_escape(t, false))),
        _ => out.push_str("/>"),
    }
}

/// SCENE-FRAME-TEXT: the canonical text of a frame.
pub fn scene_frame_text(revision: u64, ops: &[Op], full: bool) -> String {
    let mut out = format!("<frame xmlns=\"{SCENE_NS}\" xmlns:s=\"{SCENE_NS}\" xmlns:svg=\"{SVG_NS}\"{} revision=\"{revision}\"", if full { " full=\"true\"" } else { "" });
    if ops.is_empty() {
        out.push_str("/>");
        return out;
    }
    out.push('>');
    for op in ops {
        match op {
            Op::Remove(id) => write_element(&mut out, "remove", &[("id".into(), id.clone())], None),
            Op::Move(id, parent, before) => {
                let mut a = vec![("id".to_string(), id.clone()), ("parent".to_string(), parent.clone())];
                if let Some(b) = before {
                    a.push(("before".into(), b.clone()));
                }
                write_element(&mut out, "move", &a, None)
            }
            Op::Set(id, name, value) => {
                let mut a = vec![("id".to_string(), id.clone()), ("name".to_string(), name.clone())];
                if let Some(v) = value {
                    a.push(("value".into(), v.clone()));
                }
                write_element(&mut out, "set", &a, None)
            }
            Op::Content(id, text) => write_element(&mut out, "content", &[("id".into(), id.clone())], Some(text)),
            Op::Insert(item, before) => {
                out.push_str("<insert");
                let mut a: Vec<(String, String)> = Vec::new();
                if let Some(b) = before {
                    a.push(("before".into(), b.clone()));
                }
                if let Some(p) = &item.parent {
                    a.push(("parent".into(), p.clone()));
                }
                a.sort_by(|x, y| x.0.cmp(&y.0));
                for (k, v) in &a {
                    out.push_str(&format!(" {k}=\"{}\"", scene_escape(v, true)));
                }
                out.push('>');
                let mut attrs = vec![("s:id".to_string(), item.id.clone())];
                attrs.extend(item.attrs.iter().cloned());
                write_element(&mut out, &format!("svg:{}", item.tag), &attrs, item.text.as_deref());
                out.push_str("</insert>");
            }
        }
    }
    out.push_str("</frame>");
    out
}

/// A running form's frame source (SCENE-PRODUCER): the last scene sent and
/// the producer's own frame sequence (not the model's revision).
pub struct SceneProducer {
    scene: Vec<SceneItem>,
    revision: u64,
}

impl SceneProducer {
    /// SCENE-FIRST-FRAME: the whole scene, from the empty one.
    pub fn first_frame(fm: &FormModel) -> R<(SceneProducer, String)> {
        let scene = fm.form_scene()?;
        let text = scene_frame_text(0, &scene_diff(&[], &scene), true);
        Ok((SceneProducer { scene, revision: 0 }, text))
    }

    /// SCENE-NEXT-FRAME: from the last scene sent to the current one.
    pub fn next_frame(&mut self, fm: &FormModel) -> R<String> {
        let scene = fm.form_scene()?;
        let ops = scene_diff(&self.scene, &scene);
        self.scene = scene;
        self.revision += 1;
        Ok(scene_frame_text(self.revision, &ops, false))
    }
}
