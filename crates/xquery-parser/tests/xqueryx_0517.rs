//! cl plan-0517 (decision 849): the reader's IR written as an XQueryX 3.1
//! document (xqueryx::write, Swift's XQueryXWriter ported) — the text of
//! Swift's cell to the byte, a well-formed document for a FLWOR, a head with
//! no writer refused by its name; and, ignored, the CL export's `xqueryx'
//! for every slice text held to the writer's by canonical XML.

use weft_xquery_parser::json::{self, Json};
use weft_xquery_parser::peg::Mode;
use weft_xquery_parser::sx::Sx;
use weft_xquery_parser::xqueryx::{self, Unsupported};
use weft_xquery_parser::{read, ReadOptions};

const OPTS: ReadOptions = ReadOptions { mode: Mode::XQuery, xml11: false, v40: false, update: false };

fn xqx(text: &str) -> Result<String, Unsupported> {
    let (ir, ns) = read(text, OPTS).expect("the text reads");
    xqueryx::write(&ir, &ns)
}

/// Swift's testXQueryXOfReplaceValue: XQUF 3.0 Appendix E.1's replaceExpr,
/// its namespace declared once on the outermost update element.
#[test]
fn replace_value_is_swifts_text() {
    assert_eq!(
        xqx("replace value of node $x with 'v'").unwrap(),
        concat!(
            "<xqx:module xmlns:xqx=\"http://www.w3.org/2005/XQueryX\"><xqx:mainModule><xqx:queryBody>",
            "<xqxuf:replaceExpr xmlns:xqxuf=\"http://www.w3.org/2007/xquery-update-10\"><xqxuf:replaceValue></xqxuf:replaceValue>",
            "<xqxuf:targetExpr><xqx:varRef><xqx:name>x</xqx:name></xqx:varRef></xqxuf:targetExpr>",
            "<xqxuf:replacementExpr><xqx:stringConstantExpr><xqx:value>v</xqx:value></xqx:stringConstantExpr></xqxuf:replacementExpr>",
            "</xqxuf:replaceExpr></xqx:queryBody></xqx:mainModule></xqx:module>"
        )
    );
}

#[test]
fn a_flwor_writes_a_well_formed_module() {
    let text = xqx("for $a in /r/a[@k = 1] let $n := count($a/b) where $n gt 2 order by $n descending return concat($a/@k, ':', $n)").unwrap();
    assert!(text.starts_with("<xqx:module xmlns:xqx=\"http://www.w3.org/2005/XQueryX\">"), "{text}");
    assert!(text.ends_with("</xqx:module>"));
    for part in ["<xqx:flworExpr>", "<xqx:functionCallExpr><xqx:functionName>count</xqx:functionName>", "<xqx:rootExpr></xqx:rootExpr>", "<xqx:orderingKind>descending</xqx:orderingKind>"] {
        assert!(text.contains(part), "{part} in {text}");
    }
    canonical(&text).expect("well-formed");
}

#[test]
fn a_head_with_no_writer_is_unsupported_by_name() {
    let e = xqueryx::write(&Sx::form("no-such-head", vec![]), &[]).unwrap_err();
    assert_eq!(e, Unsupported { head: "no-such-head".into(), no_standard_spelling: None });
    assert_eq!(e.to_string(), "XQueryX emit: no emitter for the IR head no-such-head");
    // a shape with no element: a decimal format declaration
    let e = xqx("declare decimal-format f grouping-separator = '_'; 1").unwrap_err();
    assert_eq!(e.head, "decimal-formats");
}

/// The oracle: every slice row's texts (expr and steps) of the CL update
/// export QT4_XQUF_CASES (qt4-xquf-cases.json), the rows named one a line by
/// QT4_XQUF_SLICE (slice-rows.txt), written and held to the export's
/// `xqueryx' / `steps-xqueryx' by canonical XML.
#[test]
#[ignore = "reads the CL export named by QT4_XQUF_CASES and QT4_XQUF_SLICE"]
fn the_slice_is_the_cl_export() {
    let cases = xdm::host::read_text(std::env::var("QT4_XQUF_CASES").expect("QT4_XQUF_CASES")).unwrap();
    let slice = xdm::host::read_text(std::env::var("QT4_XQUF_SLICE").expect("QT4_XQUF_SLICE")).unwrap();
    let names: Vec<&str> = slice.split_whitespace().collect();
    let cases = json::parse(&cases).unwrap();
    let (mut same, mut bytes, mut differ) = (0, 0, Vec::new());
    for row in cases.get("cases").and_then(Json::as_arr).unwrap() {
        let name = row.get("name").and_then(Json::as_str).unwrap();
        if !names.contains(&name) {
            continue;
        }
        let mut texts = vec![(name.to_string(), row.get("expr").and_then(Json::as_str).unwrap(), row.get("xqueryx"))];
        let steps = row.get("steps").and_then(Json::as_arr).unwrap_or(&[]);
        let expected = row.get("steps-xqueryx").and_then(Json::as_arr).unwrap_or(&[]);
        for (i, s) in steps.iter().enumerate() {
            texts.push((format!("{name} step {i}"), s.as_str().unwrap(), expected.get(i)));
        }
        for (label, text, expected) in texts {
            let Some(expected) = expected.and_then(Json::as_str) else {
                differ.push(format!("{label}: the export has no document: {:?}", expected.map(Json::to_text)));
                continue;
            };
            let got = match read(text, OPTS) {
                Ok((ir, ns)) => xqueryx::write(&ir, &ns).map_err(|e| e.to_string()),
                Err(e) => Err(format!("{e:?}")),
            };
            match got {
                Err(e) => differ.push(format!("{label}: {e}")),
                Ok(got) => match (canonical(&got), canonical(expected)) {
                    _ if got == expected => {
                        same += 1;
                        bytes += 1;
                    }
                    (Ok(g), Ok(x)) if g == x => same += 1,
                    (Ok(g), Ok(x)) => {
                        let at = g.chars().zip(x.chars()).take_while(|(a, b)| a == b).count();
                        let from = at.saturating_sub(80);
                        let tail = |s: &str| s.chars().skip(from).take(240).collect::<String>();
                        differ.push(format!("{label}: differs at {at}\n  got      …{}\n  expected …{}", tail(&g), tail(&x)));
                    }
                    (g, x) => differ.push(format!("{label}: not well-formed: {:?} {:?}", g.err(), x.err())),
                },
            }
        }
    }
    eprintln!("SAME {same} ({bytes} to the byte), DIFFER {}", differ.len());
    for d in &differ {
        eprintln!("{d}");
    }
    assert!(differ.is_empty());
}

/// A document's canonical form: element expanded names, attributes (minus
/// namespace declarations) by expanded name sorted, adjacent character data
/// merged, prefixes ignored.
fn canonical(text: &str) -> Result<String, String> {
    let c: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut out = String::new();
    let mut scopes: Vec<Vec<(String, String)>> = vec![vec![("xml".into(), "http://www.w3.org/XML/1998/namespace".into())]];
    let mut open: Vec<String> = Vec::new();
    let mut data = String::new();
    let resolve = |scopes: &[Vec<(String, String)>], prefix: &str| -> Result<String, String> {
        for s in scopes.iter().rev() {
            if let Some((_, u)) = s.iter().rev().find(|(p, _)| p == prefix) {
                return Ok(u.clone());
            }
        }
        if prefix.is_empty() {
            Ok(String::new())
        } else {
            Err(format!("unbound prefix {prefix}"))
        }
    };
    let flush = |data: &mut String, out: &mut String| {
        if !data.is_empty() {
            out.push_str(&format!("T{:?}", data));
            data.clear();
        }
    };
    let name_at = |i: &mut usize| -> String {
        let s = *i;
        while *i < c.len() && !c[*i].is_whitespace() && !matches!(c[*i], '>' | '/' | '=') {
            *i += 1;
        }
        c[s..*i].iter().collect()
    };
    let split = |q: &str| -> (String, String) {
        match q.split_once(':') {
            Some((p, l)) => (p.into(), l.into()),
            None => (String::new(), q.into()),
        }
    };
    while i < c.len() {
        if c[i] == '<' {
            let rest: String = c[i..c.len().min(i + 9)].iter().collect();
            if rest.starts_with("<!--") {
                let end = (i..c.len()).find(|&j| c[j..].starts_with(&['-', '-', '>'])).ok_or("comment")?;
                i = end + 3;
            } else if rest.starts_with("<![CDATA[") {
                let end = (i..c.len()).find(|&j| c[j..].starts_with(&[']', ']', '>'])).ok_or("cdata")?;
                data.extend(&c[i + 9..end]);
                i = end + 3;
            } else if rest.starts_with("<?") {
                let end = (i..c.len()).find(|&j| c[j..].starts_with(&['?', '>'])).ok_or("pi")?;
                i = end + 2;
            } else if rest.starts_with("</") {
                i += 2;
                let q = name_at(&mut i);
                while c[i] != '>' {
                    i += 1;
                }
                i += 1;
                if open.pop().as_deref() != Some(q.as_str()) {
                    return Err(format!("mismatched end tag {q}"));
                }
                scopes.pop();
                flush(&mut data, &mut out);
                out.push(')');
            } else {
                flush(&mut data, &mut out);
                i += 1;
                let q = name_at(&mut i);
                let mut attrs: Vec<(String, String)> = Vec::new();
                let mut decls = Vec::new();
                let empty;
                loop {
                    while c[i].is_whitespace() {
                        i += 1;
                    }
                    if c[i] == '>' {
                        i += 1;
                        empty = false;
                        break;
                    }
                    if c[i] == '/' {
                        i += 2;
                        empty = true;
                        break;
                    }
                    let a = name_at(&mut i);
                    while c[i] != '"' && c[i] != '\'' {
                        i += 1;
                    }
                    let quote = c[i];
                    i += 1;
                    let s = i;
                    while c[i] != quote {
                        i += 1;
                    }
                    let v = unescape(&c[s..i].iter().collect::<String>())?;
                    i += 1;
                    if a == "xmlns" {
                        decls.push((String::new(), v));
                    } else if let Some(p) = a.strip_prefix("xmlns:") {
                        decls.push((p.to_string(), v));
                    } else {
                        attrs.push((a, v));
                    }
                }
                scopes.push(decls);
                let (p, l) = split(&q);
                let mut expanded: Vec<String> = Vec::new();
                for (a, v) in &attrs {
                    let (ap, al) = split(a);
                    let u = if ap.is_empty() { String::new() } else { resolve(&scopes, &ap)? };
                    expanded.push(format!("@{{{u}}}{al}={v:?}"));
                }
                expanded.sort();
                out.push_str(&format!("({{{}}}{l}{}", resolve(&scopes, &p)?, expanded.join("")));
                if empty {
                    scopes.pop();
                    out.push(')');
                } else {
                    open.push(q);
                }
            }
        } else {
            let s = i;
            while i < c.len() && c[i] != '<' {
                i += 1;
            }
            let t: String = c[s..i].iter().collect();
            if open.is_empty() {
                if !t.trim().is_empty() {
                    return Err("text outside the element".into());
                }
            } else {
                data.push_str(&unescape(&t)?);
            }
        }
    }
    if !open.is_empty() {
        return Err(format!("unclosed {open:?}"));
    }
    Ok(out)
}

fn unescape(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let semi = rest[amp..].find(';').ok_or("unterminated reference")? + amp;
        let r = &rest[amp + 1..semi];
        out.push(match r {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let n = if let Some(h) = r.strip_prefix("#x") {
                    u32::from_str_radix(h, 16)
                } else if let Some(d) = r.strip_prefix('#') {
                    d.parse()
                } else {
                    return Err(format!("unknown reference {r}"));
                };
                n.ok().and_then(char::from_u32).ok_or(format!("bad reference {r}"))?
            }
        });
        rest = &rest[semi + 1..];
    }
    out.push_str(rest);
    Ok(out)
}
