//! cl plan-0667 (decisions 1128, 1152; cl plan-0649 R2, cl plan-0609 F4):
//! N1J-NO-PRESERVE and its family. Under copy-namespaces no-preserve,
//! inherit every copied node — a copied element's copied descendants too —
//! inherits the in-scope namespaces of the CONSTRUCTED node, not of its new
//! parent in the copy (XQuery 3.1 §3.9.1.3 Content: `For each node returned
//! by an enclosed expression, a new copy is made of the given node and all
//! nodes that have the given node as an ancestor, collectively referred to
//! as copied nodes' … `If copy-namespaces mode specifies inherit, the
//! copied node inherits all the in-scope namespaces of the constructed
//! node, augmented and overridden by the in-scope namespaces of the
//! original element that were preserved by the preceding rule'; XQuery 3.1
//! §4.9 Copy-Namespaces Declaration). Saxon-HE for Java 13.0, run as a
//! black box, answers so on every no-preserve cell, as the CL engine does
//! (cl plan-0667 s1-cells.txt). CELLS are cl plan-0667's cells.txt, each
//! query its items' strings joined by `|' (`()' for none), each with CL's
//! answer at the base (cl 66605125). PLAN_0667_CELLS set prints every
//! cell's answer.

use weft_xpath_ir::ctx::Quota;
use weft_xpath_ir::xquery::evaluate_text_message_limited_with_binary as evaluate;

/// Each cell's name, whether it is read under 4.0, its query, and CL's
/// answer (cl plan-0667 S1, CL at 66605125).
const CELLS: &[(&str, bool, &str, &str)] = &[
    ("N1J", false, r#"let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("N1J-Y", false, r#"let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value b"#),
    ("N1J-PREFIXES", false, r#"let $r := (sort(in-scope-prefixes(<x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*))) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value |p|xml"#),
    ("N1J-SERIALIZED", false, r#"let $r := (serialize(<x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value <x xmlns="a"><y xmlns="b"><p:z xmlns="a" xmlns:p="c"/></y></x>"#),
    ("N1J-Q", false, r#"let $r := (namespace-uri-for-prefix('q', <x xmlns:q='a'>{element {QName('b', 'q:y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("N1J-NO-INHERIT", false, r#"declare copy-namespaces preserve, no-inherit; let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("N1J-4.0", true, r#"let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("N1J-NO-PRESERVE", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("N1J-NO-PRESERVE-4.0", true, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("NP-Y", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value b"#),
    ("NP-PREFIXES", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (sort(in-scope-prefixes(<x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*))) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value |p|xml"#),
    ("NP-SERIALIZED", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (serialize(<x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value <x xmlns="a"><y xmlns="b"><p:z xmlns="a" xmlns:p="c"/></y></x>"#),
    ("NP-Q", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('q', <x xmlns:q='a'>{element {QName('b', 'q:y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("NP-R", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('r', <x xmlns='a'>{element {QName('b', 'r:y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value ()"#),
    ("NP-R-PREFIXES", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (sort(in-scope-prefixes(<x xmlns='a'>{element {QName('b', 'r:y')} {element {QName('c', 'p:z')} {}}}</x>/*/*))) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value |p|xml"#),
    ("NP-DIRECT-Y", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{<y xmlns='b'>{element {QName('c', 'p:z')} {}}</y>}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("NP-NESTED-DIRECT", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('', <x xmlns='a'><y xmlns='b'>{element {QName('c', 'p:z')} {}}</y></x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value b"#),
    ("NP-MADE-OUTSIDE", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (let $z := element {QName('c', 'p:z')} {} return namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {$z}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("NP-GRANDCHILD", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {element {QName('d', 's:w')} {}}}}</x>/*/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value a"#),
    ("NP-NO-INHERIT", false, r#"declare copy-namespaces no-preserve, no-inherit; let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value ()"#),
    ("Z-IN-Y-NP", false, r#"declare copy-namespaces no-preserve, inherit; let $r := (namespace-uri-for-prefix('', element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value b"#),
    ("Z-IN-Y", false, r#"let $r := (namespace-uri-for-prefix('', element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value b"#),
    ("Z-IN-QY", false, r#"let $r := (namespace-uri-for-prefix('q', element {QName('b', 'q:y')} {element {QName('c', 'p:z')} {}}/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value b"#),
    ("N1I-DIRECT-Y", false, r#"let $r := (namespace-uri-for-prefix('', <x xmlns='a'>{<y xmlns='b'>{element {QName('c', 'p:z')} {}}</y>}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value b"#),
    ("Z-MADE-OUTSIDE", false, r#"let $r := (let $z := element {QName('c', 'p:z')} {} return namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {$z}}</x>/*/*)) return if (empty($r)) then '()' else string-join($r ! string(), '|')"#, r#"value b"#),
];

/// A cell's answer: its value, or the error's code.
fn answer(text: &str, xp40: bool) -> String {
    match evaluate(text, xp40, Quota::default()) {
        Ok(v) => format!("value {v}"),
        Err(e) => format!("error {}", e.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("")),
    }
}

/// TEXT with each start tag's attributes sorted: the port writes a start
/// tag's namespace declarations in another order than CL (cl plan-0649 F2,
/// the serializer's, outside the copy).
fn attributes_in_order(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('>').map(|j| i + j).unwrap_or(rest.len() - 1);
        let tag = &rest[i + 1..j];
        let close = if tag.ends_with('/') { "/" } else { "" };
        let mut parts: Vec<&str> = tag.trim_end_matches('/').split(' ').collect();
        parts[1..].sort();
        out.push('<');
        out.push_str(&parts.join(" "));
        out.push_str(close);
        out.push('>');
        rest = &rest[j + 1..];
    }
    out.push_str(rest);
    out
}

#[test]
fn cells() {
    if std::env::var("PLAN_0667_CELLS").is_err() {
        eprintln!("skipped: PLAN_0667_CELLS prints the cells (cl plan-0667's measurements)");
        return;
    }
    println!();
    let mut differ = 0;
    for (name, xp40, text, want) in CELLS {
        let got = answer(text, *xp40);
        let verdict = if attributes_in_order(&got) == attributes_in_order(want) { "AGREE" } else { differ += 1; "DIFFER" };
        println!("CELL\t{name}\t{}\t{verdict}\tport {got}\tcl {want}", if *xp40 { "4.0" } else { "3.1" });
    }
    println!("CELLS {} differ {differ}", CELLS.len());
}

/// THE PINS (decision 1128): every cell's answer the CL engine's (cl
/// plan-0667 S1), compared with each start tag's attributes in order.
#[test]
fn every_cell_is_the_cl_engines() {
    let mut wrong = Vec::new();
    for (name, xp40, text, want) in CELLS {
        let got = answer(text, *xp40);
        if attributes_in_order(&got) != attributes_in_order(want) {
            wrong.push(format!("{name}: {got}, not {want}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
