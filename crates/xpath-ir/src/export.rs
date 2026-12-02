//! A whole export file, either version (plan-0018 S1).
//!
//! Version 1 is a bare array of cases (plan-0012's qt3-cases.json).
//! Version 2 (tools/emit-qt3-cases.lisp since plan-0014 S2) is an object:
//! `{format, version, subset, corpus, virtual-root, documents,
//! environments, cases}` — every QT3 case the CL engine passes on the XPath
//! route that needs no schema, with the files those cases read (as base64
//! under their path in the corpus) and the environments they run in. Both
//! are read here and written back in the exporter's own layout, so a file
//! re-encodes byte for byte; the environments are decoded into [`Env`].

use crate::ir::{DecodeError, Ir};
use crate::json::{self, Json};
use std::collections::BTreeMap;

/// One export file.
#[derive(Clone, Debug)]
pub struct Export {
    pub version: u32,
    /// The header members before `documents` (version 2), in order.
    pub header: Vec<(String, Json)>,
    /// Path under the corpus → the file's base64, in file order.
    pub documents: Vec<(String, String)>,
    /// Environment id → its JSON, in file order.
    pub environments: Vec<(String, Json)>,
    pub cases: Vec<Json>,
    /// The members after `documents` this reader does not know, each with
    /// how many of documents, environments and cases came before it, so
    /// the file re-encodes byte for byte (cl plan-0234, decision 373: an
    /// unknown header member is passed by, never a decode error).
    pub after: Vec<(usize, String, Json)>,
}

/// Whether J (a static-error node, a module's refusal, an XQueryX
/// `refused') carries `"fallback":true': its code is a tool's fallback for
/// a condition that carried none (cl plan-0568), never an engine's code
/// (cl plan-0536, decision 971).
pub fn is_fallback(j: &Json) -> bool {
    matches!(j.get("fallback"), Some(Json::Bool(true)))
}

impl Export {
    pub fn parse(text: &str) -> Result<Export, DecodeError> {
        let doc = json::parse(text).map_err(|e| DecodeError::Malformed(format!("not JSON: {e:?}")))?;
        match doc {
            Json::Arr(cases) => Ok(Export { version: 1, header: Vec::new(), documents: Vec::new(), environments: Vec::new(), cases, after: Vec::new() }),
            Json::Obj(members) => {
                let (mut header, mut after) = (Vec::new(), Vec::new());
                let (mut documents, mut environments, mut cases) = (None, None, None);
                for (k, v) in members {
                    match k.as_str() {
                        "documents" => {
                            let Json::Obj(ds) = v else { return Err(DecodeError::Malformed("documents is not an object".into())) };
                            documents = Some(
                                ds.into_iter()
                                    .map(|(path, d)| match d.get("base64").and_then(Json::as_str) {
                                        Some(b) => Ok((path, b.to_string())),
                                        None => Err(DecodeError::Malformed(format!("document {path} without base64"))),
                                    })
                                    .collect::<Result<Vec<_>, _>>()?,
                            );
                        }
                        "environments" => {
                            let Json::Obj(es) = v else { return Err(DecodeError::Malformed("environments is not an object".into())) };
                            environments = Some(es);
                        }
                        "cases" => {
                            let Json::Arr(cs) = v else { return Err(DecodeError::Malformed("cases is not an array".into())) };
                            cases = Some(cs);
                        }
                        _ if documents.is_none() => header.push((k, v)),
                        _ => after.push(([documents.is_some(), environments.is_some(), cases.is_some()].iter().filter(|b| **b).count(), k, v)),
                    }
                }
                let mut version = match header.iter().find(|(k, _)| k == "version") {
                    Some((_, Json::Num(n))) => n.parse().map_err(|_| DecodeError::Malformed("version".into()))?,
                    _ => return Err(DecodeError::Malformed("an object export without a version".into())),
                };
                // cl plan-0490 (decision 791): the update export keeps its own
                // header, format `xquf-cases' version 1 (cl plan-0443
                // EXPORT-XQUF-CASES), and its rows ARE the XQuery form's
                // version-4 rows with `verdict', `updates', `after' and
                // `steps' beside them (cl plan-0489 F3): read as version 4;
                // its header, and `pin-cells' after the cases, kept as read.
                // Version 2 (cl plan-0496, decision 808) adds `xqueryx' and
                // `steps-xqueryx' to a row, the expected parse: read as
                // version 4 too, not as the XPath form's version 2 (cl
                // plan-0491)
                // Version 3 (cl plan-0548, decisions 906, 907) adds to a row's
                // `settings' the revalidation mode its main module declares
                // none of (the default, skip), and to each library module its
                // own `settings': read as version 4 too
                // Version 4 (cl plan-0536, decision 946) declares `scraped' on an
                // AFTER's error (pul::after_error), with pul-format xquf-pul 3.
                // A version this reader does not know is REFUSED by name
                // (decision 933), never read as another form's number
                let format = header.iter().find(|(k, _)| k == "format").and_then(|(_, v)| v.as_str()).unwrap_or("").to_string();
                match format.as_str() {
                    "xquf-cases" if (1..=4).contains(&version) => version = 4,
                    "xquf-cases" => return Err(DecodeError::Malformed(format!("xquf-cases version {version}: a version this reader does not know (it reads 1 to 4)"))),
                    // version 5 (cl plan-0536, decision 971) is version 4 with
                    // `"fallback":true' beside a code that is a tool's
                    // fallback (is_fallback): read as version 4
                    "qt3-xquery-cases" if (4..=5).contains(&version) => version = 4,
                    "qt3-xquery-cases" => return Err(DecodeError::Malformed(format!("qt3-xquery-cases version {version}: a version this reader does not know (it reads 4 and 5)"))),
                    _ => {}
                }
                // the update export's list form: xquf-pul 2, or 3 (version 2's
                // lists, an AFTER's `scraped'; cl plan-0536)
                if let Some((_, pf)) = header.iter().find(|(k, _)| k == "pul-format") {
                    let pv = pf.get("version").map(Json::to_text).unwrap_or_default();
                    if pf.get("format").and_then(Json::as_str) != Some("xquf-pul") || !matches!(pv.as_str(), "2" | "3") {
                        return Err(DecodeError::Malformed(format!("pul-format {}: a list form this reader does not know (it reads xquf-pul 2 and 3)", pf.to_text())));
                    }
                }
                // 3 (plan-0021) is 2 with two optional keys on a case; 4 (plan-0027)
                // the XQuery cases, whose rows plan-0032 reads (crate::xquery)
                if !(2..=4).contains(&version) {
                    return Err(DecodeError::Malformed(format!("{} version {version}: a version this reader does not know", if format.is_empty() { "export" } else { &format })));
                }
                Ok(Export {
                    version,
                    header,
                    documents: documents.ok_or_else(|| DecodeError::Malformed("no documents".into()))?,
                    environments: environments.ok_or_else(|| DecodeError::Malformed("no environments".into()))?,
                    cases: cases.ok_or_else(|| DecodeError::Malformed("no cases".into()))?,
                    after,
                })
            }
            _ => Err(DecodeError::Malformed("an export is an array or an object".into())),
        }
    }

    /// The file as the exporter writes it (EXPORT-CASES): version 1 one case
    /// per line inside `[` `]`; version 2 on, its top-level members by
    /// [`join_members`] — the header members in file order, then documents,
    /// environments and cases, each document, environment and case on its
    /// own line inside its member. No member is named for its line.
    pub fn encode(&self, cases: &[Json]) -> String {
        if self.version == 1 {
            return crate::ir::encode_export(cases);
        }
        let mut members = Vec::with_capacity(self.header.len() + 3);
        for (k, v) in &self.header {
            let mut m = String::new();
            json::write_string(k, &mut m);
            m.push(':');
            v.write(&mut m);
            members.push(m);
        }
        let unknown = |n: usize, members: &mut Vec<String>| {
            for (_, k, v) in self.after.iter().filter(|(at, _, _)| *at == n) {
                let mut m = String::new();
                json::write_string(k, &mut m);
                m.push(':');
                v.write(&mut m);
                members.push(m);
            }
        };
        let mut m = String::from("\"documents\":{\n");
        for (i, (path, b64)) in self.documents.iter().enumerate() {
            if i > 0 {
                m.push_str(",\n");
            }
            json::write_string(path, &mut m);
            m.push_str(":{\"base64\":");
            json::write_string(b64, &mut m);
            m.push('}');
        }
        m.push('}');
        members.push(m);
        unknown(1, &mut members);
        let mut m = String::from("\"environments\":{\n");
        for (i, (id, e)) in self.environments.iter().enumerate() {
            if i > 0 {
                m.push_str(",\n");
            }
            json::write_string(id, &mut m);
            m.push(':');
            e.write(&mut m);
        }
        m.push('}');
        members.push(m);
        unknown(2, &mut members);
        let mut m = String::from("\"cases\":[\n");
        for (i, c) in cases.iter().enumerate() {
            if i > 0 {
                m.push_str(",\n");
            }
            c.write(&mut m);
        }
        m.push_str("\n]");
        members.push(m);
        unknown(3, &mut members);
        join_members(&members)
    }

    pub fn virtual_root(&self) -> &str {
        self.header.iter().find(|(k, _)| k == "virtual-root").and_then(|(_, v)| v.as_str()).unwrap_or("file:///qt3tests/")
    }

    /// The decoded files, path → bytes.
    pub fn files(&self) -> Result<BTreeMap<String, Vec<u8>>, DecodeError> {
        self.documents.iter().map(|(p, b)| Ok((p.clone(), base64_decode(b).ok_or_else(|| DecodeError::Malformed(format!("document {p}: bad base64")))?))).collect()
    }

    /// The decoded environments, by id.
    pub fn envs(&self) -> Result<BTreeMap<String, Env>, DecodeError> {
        self.environments.iter().map(|(id, j)| Ok((id.clone(), Env::decode(j).map_err(|e| DecodeError::Malformed(format!("environment {id}: {e:?}")))?))).collect()
    }
}

/// THE HEADER LAYOUT RULE every JSON file of the CL export follows (cl
/// plan-0067, tools/export-manifest.lisp; EXPORT-ALL refuses a file that
/// breaks it; plan-0064 F1, plan-0070 S2): `{`, the first top-level member,
/// then for each further member `,` newline and that member, then `}`
/// newline — no other byte between top-level members. What is inside a
/// value is the value's own. MEMBERS are `"key":value` texts.
pub fn join_members<S: AsRef<str>>(members: &[S]) -> String {
    let mut out = String::from("{");
    for (i, m) in members.iter().enumerate() {
        if i > 0 {
            out.push_str(",\n");
        }
        out.push_str(m.as_ref());
    }
    out.push_str("}\n");
    out
}

/// TEXT's top-level members as [`join_members`] writes them, each its
/// `"key":value` text, or why TEXT breaks the rule — so that
/// `join_members(&split_members(t)?) == t` for any file that keeps it,
/// whatever its format.
pub fn split_members(text: &str) -> Result<Vec<&str>, String> {
    let body = text.strip_prefix('{').and_then(|t| t.strip_suffix("}\n")).ok_or("not `{` … `}` newline")?;
    let b = body.as_bytes();
    let (mut members, mut start, mut depth, mut in_string, mut escaped) = (Vec::new(), 0, 0usize, false, false);
    for (i, &c) in b.iter().enumerate() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.checked_sub(1).ok_or_else(|| format!("unbalanced at byte {}", i + 1))?,
            b',' if depth == 0 => {
                if b.get(i + 1) != Some(&b'\n') {
                    return Err(format!("member {} does not start a line", members.len() + 2));
                }
                members.push(&body[start..i]);
                start = i + 2;
            }
            _ => {}
        }
    }
    members.push(&body[start..]);
    for (n, m) in members.iter().enumerate() {
        if !m.starts_with('"') {
            return Err(format!("member {} starts with {:?}, not its key", n + 1, m.chars().next()));
        }
    }
    Ok(members)
}

/// RFC 4648 base64, as the exporter writes it (BASE64-FILE): padded, no
/// line breaks.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let b = s.as_bytes();
    if b.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for q in b.chunks(4) {
        let pad = q.iter().rev().take_while(|c| **c == b'=').count();
        let mut w = 0u32;
        for (i, c) in q.iter().enumerate() {
            w |= if i >= 4 - pad { 0 } else { val(*c)? } << (18 - 6 * i);
        }
        out.push((w >> 16) as u8);
        if pad < 2 {
            out.push((w >> 8) as u8);
        }
        if pad < 1 {
            out.push(w as u8);
        }
    }
    Some(out)
}

/// A `<source>`: its role (`.`, `$name` or none), its file under the
/// corpus, its declared URI.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub role: Option<String>,
    pub file: Option<String>,
    pub uri: Option<String>,
    pub validation: Option<String>,
}

/// A `<param>`: name (`local` or `Q{uri}local`), its select's text and IR,
/// its declared type.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub select: Option<String>,
    pub ir: Option<Ir>,
    pub as_text: Option<String>,
    pub as_type: Option<Ir>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    pub uri: Option<String>,
    pub file: Option<String>,
    pub media_type: Option<String>,
    pub encoding: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    pub uri: String,
    pub sources: Vec<Option<String>>,
    pub queries: Vec<Option<Ir>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecimalFormat {
    /// The expanded name (`Q{uri}local` or `local`), None for the default.
    pub name: Option<String>,
    pub properties: Vec<(String, String)>,
}

/// An environment, as ENVIRONMENT-JSON writes it: data, nothing evaluated.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Env {
    pub namespaces: Vec<(String, String)>,
    pub sources: Vec<Source>,
    pub params: Vec<Param>,
    /// `<context-item select>`: Some(None) when its select did not translate.
    pub context_item: Option<Option<Ir>>,
    pub resources: Vec<Resource>,
    pub collections: Vec<Collection>,
    pub decimal_formats: Vec<DecimalFormat>,
    pub collations: Vec<(Option<String>, bool)>,
    pub static_base_uri: Option<String>,
    pub unmodelled: Vec<String>,
}

fn opt_str(j: Option<&Json>) -> Result<Option<String>, String> {
    match j {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(s)) => Ok(Some(s.clone())),
        Some(other) => Err(format!("{} is not a string", other.to_text())),
    }
}

fn opt_ir(j: Option<&Json>) -> Result<Option<Ir>, String> {
    match j {
        None | Some(Json::Null) => Ok(None),
        Some(i) => Ir::decode(i).map(Some).map_err(|e| format!("{e:?}")),
    }
}

fn arr<'a>(j: &'a Json, k: &str) -> Result<&'a [Json], String> {
    j.get(k).and_then(Json::as_arr).ok_or_else(|| format!("{k} is not an array"))
}

impl Env {
    pub fn decode(j: &Json) -> Result<Env, String> {
        let mut e = Env::default();
        for p in arr(j, "namespaces")? {
            match p.as_arr() {
                Some([Json::Str(a), Json::Str(b)]) => e.namespaces.push((a.clone(), b.clone())),
                _ => return Err("a namespace is not a pair".into()),
            }
        }
        for s in arr(j, "sources")? {
            e.sources.push(Source { role: opt_str(s.get("role"))?, file: opt_str(s.get("file"))?, uri: opt_str(s.get("uri"))?, validation: opt_str(s.get("validation"))? });
        }
        for p in arr(j, "params")? {
            e.params.push(Param {
                name: opt_str(p.get("name"))?.ok_or("a param without a name")?,
                select: opt_str(p.get("select"))?,
                ir: opt_ir(p.get("ir"))?,
                as_text: opt_str(p.get("as"))?,
                as_type: opt_ir(p.get("as-type"))?,
            });
        }
        e.context_item = match j.get("context-item") {
            None | Some(Json::Null) => None,
            Some(c) => Some(opt_ir(c.get("ir"))?),
        };
        for r in arr(j, "resources")? {
            e.resources.push(Resource { uri: opt_str(r.get("uri"))?, file: opt_str(r.get("file"))?, media_type: opt_str(r.get("media-type"))?, encoding: opt_str(r.get("encoding"))? });
        }
        for c in arr(j, "collections")? {
            e.collections.push(Collection {
                uri: opt_str(c.get("uri"))?.unwrap_or_default(),
                sources: arr(c, "sources")?.iter().map(|s| opt_str(Some(s))).collect::<Result<_, _>>()?,
                queries: arr(c, "queries")?.iter().map(|q| opt_ir(Some(q))).collect::<Result<_, _>>()?,
            });
        }
        for d in arr(j, "decimal-formats")? {
            let props = match d.get("properties") {
                Some(Json::Obj(m)) => m.iter().map(|(k, v)| Ok((k.clone(), v.as_str().ok_or("a property that is not a string")?.to_string()))).collect::<Result<_, String>>()?,
                _ => return Err("decimal-format without properties".into()),
            };
            e.decimal_formats.push(DecimalFormat { name: opt_str(d.get("name"))?, properties: props });
        }
        for c in arr(j, "collations")? {
            e.collations.push((opt_str(c.get("uri"))?, c.get("default") == Some(&Json::Bool(true))));
        }
        e.static_base_uri = opt_str(j.get("static-base-uri"))?;
        e.unmodelled = arr(j, "unmodelled")?.iter().map(|u| u.as_str().map(str::to_string).ok_or_else(|| "unmodelled entry".to_string())).collect::<Result<_, _>>()?;
        Ok(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_reads_the_exporters_padding() {
        assert_eq!(base64_decode("PGE+").unwrap(), b"<a>");
        assert_eq!(base64_decode("PGEv").unwrap(), b"<a/");
        assert_eq!(base64_decode("PGE=").unwrap(), b"<a");
        assert_eq!(base64_decode("PA==").unwrap(), b"<");
        assert!(base64_decode("PA=").is_none());
    }
}
