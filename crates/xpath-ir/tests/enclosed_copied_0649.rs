//! cl plan-0649 (decision 1091; cl plan-0631 R1): an element an enclosed
//! expression's constructor builds — `{<e/>}' in direct content, a computed
//! element constructor's content — is a COPY under the copy-namespaces mode
//! (XQuery 3.1 §3.9.1.3 Content, Step 1e: `For each node returned by an
//! enclosed expression, a new copy is made of the given node'; XQuery 3.1
//! §3.9.3.1 Computed Element Constructors; XQuery 3.1 §4.9 Copy-Namespaces
//! Declaration), while a nested direct constructor is placed (Step 1d), as
//! the CL engine answers since cl plan-0631. CELLS are cl plan-0631's 56,
//! each with CL's answer at its repair (cl plan-0631/s2-cells.txt).
//! ENCLOSED_0649_CELLS set prints every cell's answer and the reader's IR
//! for cl plan-0631's seven IR texts (the record's measurements).

use weft_xpath_ir::ctx::Quota;
use weft_xpath_ir::xquery::evaluate_text_message_limited_with_binary as evaluate;
use xquery_parser::peg::Mode;
use xquery_parser::sx::Sx;
use xquery_parser::{read, ReadOptions};

/// Each cell's name, whether it is read under 4.0, its query, and CL's
/// answer (cl plan-0631 S2, CL at 529de9ea).
const CELLS: &[(&str, bool, &str, &str)] = &[
    ("COPY-NAMESPACES-DECL-001", false, r#"declare copy-namespaces no-preserve, no-inherit; string-join(sort(in-scope-prefixes(element o { element { QName('', 'e') } { namespace foo { 'f' } } }/e)), ' ')"#, r#"value xml"#),
    ("COPY-NAMESPACES-DECL-002", false, r#"declare copy-namespaces no-preserve, no-inherit; string-join(sort(in-scope-prefixes(element o { element e { namespace a { 'A' }, namespace b { 'B' }, namespace c { 'C' } } }/e)), ' ')"#, r#"value xml"#),
    ("CONSTR-INSCOPE-24", false, r#"declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(<foo:n>{ <e/> }</foo:n>/*)), ' ')"#, r#"value foo xml"#),
    ("COPY-NAMESPACES-DECL-001-4.0", true, r#"declare copy-namespaces no-preserve, no-inherit; string-join(sort(in-scope-prefixes(element o { element { QName('', 'e') } { namespace foo { 'f' } } }/e)), ' ')"#, r#"value xml"#),
    ("COPY-NAMESPACES-DECL-002-4.0", true, r#"declare copy-namespaces no-preserve, no-inherit; string-join(sort(in-scope-prefixes(element o { element e { namespace a { 'A' }, namespace b { 'B' }, namespace c { 'C' } } }/e)), ' ')"#, r#"value xml"#),
    ("CONSTR-INSCOPE-24-4.0", true, r#"declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(<foo:n>{ <e/> }</foo:n>/*)), ' ')"#, r#"value foo xml"#),
    ("CONSTR-INSCOPE-23", false, r#"declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(<foo:n><e/></foo:n>/*)), ' ')"#, r#"value xml"#),
    ("CONSTR-INSCOPE-25", false, r#"declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(let $e := <e/> return <foo:n>{ $e }</foo:n>/*)), ' ')"#, r#"value foo xml"#),
    ("CONSTR-INSCOPE-26", false, r#"declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(<foo:n>{ document { <e/> } }</foo:n>/*)), ' ')"#, r#"value foo xml"#),
    ("CONSTR-INSCOPE-27", false, r#"declare copy-namespaces preserve, no-inherit; declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(<foo:n>{ <e/> }</foo:n>/*)), ' ')"#, r#"value xml"#),
    ("K2-COPYNAMESPACESPROLOG-1", false, r#"declare copy-namespaces no-preserve, inherit; serialize(<doc> <a>{<b xmlns:p="http://example.com/"/>}</a> <a><b xmlns:p="http://example.com/"/></a> </doc>)"#, r#"value <doc><a><b/></a><a><b xmlns:p="http://example.com/"/></a></doc>"#),
    ("K2-COPYNAMESPACESPROLOG-4", false, r#"declare copy-namespaces preserve, no-inherit; serialize(<e xmlns="http://example.com/"> { <b/> } </e>)"#, r#"value <e xmlns="http://example.com/"><b/></e>"#),
    ("K2-COPYNAMESPACESPROLOG-5", false, r#"declare copy-namespaces no-preserve, no-inherit; serialize(<e xmlns:appearsUnused="http://example.com/"> { <b> <appearsUnused:c/> </b> } </e>)"#, r#"value <e xmlns:appearsUnused="http://example.com/"><b><appearsUnused:c/></b></e>"#),
    ("K2-COPYNAMESPACESPROLOG-7", false, r#"declare copy-namespaces no-preserve, no-inherit; serialize(<e> { <b> <c xmlns:unused="http://example.com"/> </b> } </e>)"#, r#"value <e><b><c/></b></e>"#),
    ("K2-COPYNAMESPACESPROLOG-8", false, r#"declare copy-namespaces no-preserve,inherit; serialize(<a> { <b>{()}</b> } </a>)"#, r#"value <a><b/></a>"#),
    ("K2-COPYNAMESPACESPROLOG-9B", false, r#"declare copy-namespaces preserve, no-inherit; string-join(for $n in <e3 xmlns:namespace3="http://www.namespace3.com">{<e2 xmlns:namespace2="http://www.namespace2.com">{<e1 xmlns:namespace1="http://www.namespace1.com"/>}</e2>}</e3>/e2/e1, $ps in in-scope-prefixes($n) order by $ps return $ps, ' ')"#, r#"value namespace1 namespace2 namespace3 xml"#),
    ("ID-TRANSFORM-EXPR-052-CTOR", false, r#"declare copy-namespaces preserve, no-inherit; let $a := <x:a xmlns:x='http://www.example.com/a'><b/></x:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"#, r#"value x xml"#),
    ("ENC-IN-COMPUTED", false, r#"string-join(sort(in-scope-prefixes(element o { <e xmlns:p='u'/> }/e)), ' ')"#, r#"value p xml"#),
    ("ENC-IN-COMPUTED-NP", false, r#"declare copy-namespaces no-preserve, inherit; string-join(sort(in-scope-prefixes(element o { <e xmlns:p='u'/> }/e)), ' ')"#, r#"value xml"#),
    ("ENC-IN-DIRECT-NP", false, r#"declare copy-namespaces no-preserve, inherit; string-join(sort(in-scope-prefixes(<o>{ <e xmlns:p='u'/> }</o>/e)), ' ')"#, r#"value xml"#),
    ("NESTED-IN-DIRECT-NP", false, r#"declare copy-namespaces no-preserve, inherit; string-join(sort(in-scope-prefixes(<o><e xmlns:p='u'/></o>/e)), ' ')"#, r#"value p xml"#),
    ("ENC-GRANDCHILD", false, r#"declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(<foo:n>{ <e><g/></e> }</foo:n>//g)), ' ')"#, r#"value foo xml"#),
    ("ENC-GRANDCHILD-NI", false, r#"declare copy-namespaces preserve, no-inherit; declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(<foo:n>{ <e><g/></e> }</foo:n>//g)), ' ')"#, r#"value xml"#),
    ("ENC-COMPUTED-GRANDCHILD", false, r#"string-join(sort(in-scope-prefixes(element {QName('b','q:y')} { element z { element w {} } }//w)), ' ')"#, r#"value q xml"#),
    ("ENC-SEQ-TWO", false, r#"declare namespace foo = 'urn:foo'; string-join(sort(in-scope-prefixes(<foo:n>{ <e/>, <f/> }</foo:n>/f)), ' ')"#, r#"value foo xml"#),
    ("ENC-SERIALIZED", false, r#"serialize(<x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>)"#, r#"value <x xmlns="a"><y xmlns="b"><p:z xmlns="a" xmlns:p="c"/></y></x>"#),
    ("ENC-TEXT-AROUND", false, r#"serialize(<a>x{<b/>}y<c/></a>)"#, r#"value <a>x<b/>y<c/></a>"#),
    ("ENC-BASE-URI", false, r#"declare base-uri 'http://s/'; string(base-uri(<a xml:base='http://b/'>{<e/>}</a>/e))"#, r#"value http://b/"#),
    ("ENC-NODE-IDENTITY", false, r#"let $a := <a>{<e/>}</a> return ($a/e/.. is $a)"#, r#"value true"#),
    ("ENC-TYPE-STRIP", false, r#"declare construction strip; (<a>{<e/>}</a>/e) instance of element(e, xs:untyped)"#, r#"value true"#),
    ("ENC-TYPE-PRESERVE", false, r#"declare construction preserve; (<a>{<e/>}</a>/e) instance of element(e, xs:anyType)"#, r#"value true"#),
    ("N1J", false, r#"namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)"#, r#"value a"#),
    ("N1J-Y", false, r#"namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*)"#, r#"value b"#),
    ("N1J-PREFIXES", false, r#"string-join(sort(in-scope-prefixes(<x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)), ',')"#, r#"value ,p,xml"#),
    ("N1J-SERIALIZED", false, r#"serialize(<x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>)"#, r#"value <x xmlns="a"><y xmlns="b"><p:z xmlns="a" xmlns:p="c"/></y></x>"#),
    ("N1J-Q", false, r#"namespace-uri-for-prefix('q', <x xmlns:q='a'>{element {QName('b', 'q:y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)"#, r#"value a"#),
    ("Z-IN-X", false, r#"namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('c', 'p:z')} {}}</x>/*)"#, r#"value a"#),
    ("N1J-NO-INHERIT", false, r#"declare copy-namespaces preserve, no-inherit; namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)"#, r#"value a"#),
    ("N1I-DIRECT-Y", false, r#"namespace-uri-for-prefix('', <x xmlns='a'>{<y xmlns='b'>{element {QName('c', 'p:z')} {}}</y>}</x>/*/*)"#, r#"value b"#),
    ("Z-MADE-OUTSIDE", false, r#"let $z := element {QName('c', 'p:z')} {} return namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {$z}}</x>/*/*)"#, r#"value b"#),
    ("N1J-4.0", true, r#"namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)"#, r#"value a"#),
    ("N1J-NO-PRESERVE", false, r#"declare copy-namespaces no-preserve, inherit; namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)"#, r#"value a"#),
    ("Z-IN-Y", false, r#"namespace-uri-for-prefix('', element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}/*)"#, r#"value b"#),
    ("Z-IN-QY", false, r#"namespace-uri-for-prefix('q', element {QName('b', 'q:y')} {element {QName('c', 'p:z')} {}}/*)"#, r#"value b"#),
    ("Z-IN-Y-MADE-OUTSIDE", false, r#"let $z := element {QName('c', 'p:z')} {} return namespace-uri-for-prefix('', element {QName('b', 'y')} {$z}/*)"#, r#"value b"#),
    ("INNER-IN-OUTER", false, r#"serialize(element outer { namespace out { 'http://out/' }, element inner {} }/inner)"#, r#"value <inner xmlns:out="http://out/"/>"#),
    ("P0536-N1", false, r#"declare copy-namespaces preserve, no-inherit; let $a := <x:a xmlns:x='http://www.example.com/a'><b/></x:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"#, r#"value x xml"#),
    ("P0536-N2", false, r#"declare copy-namespaces no-preserve, no-inherit; let $a := <x:a xmlns:x='http://www.example.com/a'><b/></x:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"#, r#"value x xml"#),
    ("P0536-N3", false, r#"declare copy-namespaces preserve, inherit; let $a := <x:a xmlns:x='http://www.example.com/a'><b/></x:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"#, r#"value x xml"#),
    ("P0536-N4", false, r#"declare copy-namespaces preserve, no-inherit; <a xmlns:x='u'>{string-join(sort(in-scope-prefixes(<b/>)), ' ')}</a>/string()"#, r#"value x xml"#),
    ("P0536-N5", false, r#"declare namespace p = 'u'; let $a := <p:a><b/></p:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"#, r#"value xml"#),
    ("P0536-N6", false, r#"declare copy-namespaces preserve, no-inherit; let $e := <b/> return string-join(sort(in-scope-prefixes(<x:a xmlns:x='u'>{$e}</x:a>/b)), ' ')"#, r#"value xml"#),
    ("P0536-N7", false, r#"declare copy-namespaces preserve, inherit; let $e := <b/> return string-join(sort(in-scope-prefixes(<x:a xmlns:x='u'>{$e}</x:a>/b)), ' ')"#, r#"value x xml"#),
    ("P0536-N8", false, r#"declare copy-namespaces no-preserve, inherit; let $a := <a><b xmlns:y='v'/></a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"#, r#"value xml y"#),
    ("P0536-N9", false, r#"declare copy-namespaces preserve, no-inherit; let $a := <x:a xmlns:x='u'><c xmlns:y='v'><b/></c></x:a> return string-join(sort(in-scope-prefixes($a/c/b)), ' ')"#, r#"value x xml y"#),
    ("X40-Z-IN-Y", true, r#"string(namespace-uri-for-prefix('', element {QName('b','y')} {element {QName('c','p:z')} {}}/*))"#, r#"value b"#),
];

/// cl plan-0631's IR texts (s2-cells.txt, THE READER'S IR).
const IR_TEXTS: &[(&str, &str)] = &[
    ("IR-ENCLOSED", "<p>{<e/>}</p>"),
    ("IR-NESTED", "<p><e/></p>"),
    ("IR-COMPUTED", "element p {element e {}}"),
    ("IR-COMPUTED-DIRECT", "element p {<e/>}"),
    ("IR-DIRECT-COMPUTED", "<p>{element e {}}</p>"),
    ("IR-PAREN", "<p>{(<e/>)}</p>"),
    ("IR-TWO", "<p>{<e/>, <f/>}</p>"),
];

/// A cell's answer: its value, or the error's code.
fn answer(text: &str, xp40: bool) -> String {
    match evaluate(text, xp40, Quota::default()) {
        Ok(v) => format!("value {v}"),
        Err(e) => format!("error {}", e.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("")),
    }
}

/// IR printed as CL prints it (keywords upper case, strings quoted).
fn cl(x: &Sx) -> String {
    match x {
        Sx::Nil => "NIL".into(),
        Sx::T => "T".into(),
        Sx::Kw(k) => format!(":{}", k.to_uppercase()),
        Sx::Star => "*".into(),
        Sx::Str(s) => format!("{s:?}"),
        Sx::Int(s) | Sx::Dec(s, _) => s.clone(),
        Sx::Dbl(d) => d.to_string(),
        Sx::Var(u, l) => format!("Q{{{u}}}{l}"),
        Sx::List(v) => format!("({})", v.iter().map(cl).collect::<Vec<_>>().join(" ")),
        Sx::Pair(a, b) => format!("({} . {})", cl(a), cl(b)),
    }
}

fn ir(text: &str) -> String {
    let opts = ReadOptions { mode: Mode::XQuery, xml11: false, v40: false, update: false };
    match read(text, opts) {
        Ok((x, _)) => cl(&x),
        Err(e) => format!("error {e:?}"),
    }
}

#[test]
fn cells() {
    if std::env::var("ENCLOSED_0649_CELLS").is_err() {
        eprintln!("skipped: ENCLOSED_0649_CELLS prints the cells (cl plan-0649's measurements)");
        return;
    }
    println!();
    let mut differ = 0;
    for (name, xp40, text, want) in CELLS {
        let got = answer(text, *xp40);
        let verdict = if got == *want { "AGREE" } else { differ += 1; "DIFFER" };
        println!("CELL\t{name}\t{}\t{verdict}\tport {got}\tcl {want}", if *xp40 { "4.0" } else { "3.1" });
    }
    println!("CELLS {} differ {differ}", CELLS.len());
    for (name, text) in IR_TEXTS {
        println!("IR\t{name}\t{text}\t{}", ir(text));
    }
}

/// The copy's cost (cl plan-0649 S2): each text evaluated REPS times, the
/// median wall clock printed; B3 an untouched path, the host's drift.
/// PERF_0649 set runs it (release).
const BENCH: &[(&str, &str)] = &[
    ("B1 enclosed direct", "count(for $i in 1 to 20000 return <a>{<b><c/></b>}</a>)"),
    ("B2 computed content", "count(for $i in 1 to 20000 return element a {element b {element c {}}})"),
    ("B3 nested direct", "count(for $i in 1 to 20000 return <a><b><c/></b></a>)"),
    ("B4 enclosed, no-preserve", "declare copy-namespaces no-preserve, inherit; count(for $i in 1 to 20000 return <a xmlns:p='u'>{<b><c/></b>}</a>)"),
];

#[test]
fn bench() {
    if std::env::var("PERF_0649").is_err() {
        eprintln!("skipped: PERF_0649 runs the copy's benchmark (cl plan-0649 S2)");
        return;
    }
    println!();
    for (name, text) in BENCH {
        let mut ms: Vec<f64> = (0..21)
            .map(|_| {
                let t = std::time::Instant::now();
                assert_eq!(answer(text, false), "value 20000");
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!("BENCH\t{name}\tmedian {:.2} ms\tmin {:.2} ms", ms[10], ms[0]);
    }
}

/// THE PINS (decision 1091): every cell's answer the CL engine's at cl
/// plan-0631's repair — N1J-NO-PRESERVE too since cl plan-0667 (decision
/// 1128: z's copy, a descendant of the copied y, inherits the constructed
/// node x's binding, `a', XQuery 3.1 §3.9.1.3 read as written and
/// Saxon-HE for Java 13.0's answer; tests/no_preserve_0667.rs) — and
/// K2-COPYNAMESPACESPROLOG-5, CL's own answer its serializer's (cl
/// plan-0631 F5), pinned as CL writes it. A serialized answer is compared
/// with each start tag's attributes in order (ENC-SERIALIZED,
/// N1J-SERIALIZED: the port writes z's two declarations in the other order,
/// the serializer's, outside the copy).
const UNPINNED: &[&str] = &[];

/// TEXT with each start tag's attributes sorted (none of these values
/// holds a space).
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
fn every_cell_is_the_cl_engines() {
    let mut wrong = Vec::new();
    for (name, xp40, text, want) in CELLS {
        if UNPINNED.contains(name) {
            continue;
        }
        let got = answer(text, *xp40);
        if attributes_in_order(&got) != attributes_in_order(want) {
            wrong.push(format!("{name}: {got}, not {want}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The reader's IR, CL's (cl plan-0631 s2-cells.txt, THE READER'S IR at the
/// repair): an enclosed expression's element constructor marked, a nested
/// direct one not, a sequence of two not.
#[test]
fn the_reader_writes_cls_mark() {
    let marked = "(:ELEMENT :NAME \"p\" :ATTRS NIL :CONTENT ((:SEQUENCE (:ELEMENT :NAME \"e\" :ATTRS NIL :CONTENT NIL))))";
    let pins = [
        ("IR-ENCLOSED", marked),
        ("IR-NESTED", "(:ELEMENT :NAME \"p\" :ATTRS NIL :CONTENT ((:ELEMENT :NAME \"e\" :ATTRS NIL :CONTENT NIL)))"),
        ("IR-COMPUTED", marked),
        ("IR-COMPUTED-DIRECT", marked),
        ("IR-DIRECT-COMPUTED", marked),
        ("IR-PAREN", marked),
        ("IR-TWO", "(:ELEMENT :NAME \"p\" :ATTRS NIL :CONTENT ((:SEQUENCE (:ELEMENT :NAME \"e\" :ATTRS NIL :CONTENT NIL) (:ELEMENT :NAME \"f\" :ATTRS NIL :CONTENT NIL))))"),
    ];
    for (name, want) in pins {
        let (_, text) = IR_TEXTS.iter().find(|(n, _)| *n == name).expect("an IR text");
        assert_eq!(ir(text), want, "{name}");
    }
}

/// The XQueryX writer writes a marked item as the constructor it encloses
/// (CL's EMIT-XQUERYX: elementContent cannot carry the mark), so the
/// XQueryX of `{<e/>}' is the nested `<e/>''s, and a computed constructor's
/// contentExpr holds the constructor itself.
#[test]
fn the_xqueryx_writer_writes_the_mark_as_before() {
    let opts = ReadOptions { mode: Mode::XQuery, xml11: false, v40: false, update: false };
    let xqx = |t: &str| {
        let (x, ns) = read(t, opts).expect("reads");
        xquery_parser::xqueryx::write(&x, &ns).expect("writes")
    };
    assert_eq!(xqx("<p>{<e/>}</p>"), xqx("<p><e/></p>"));
    // a literal name reads to the direct constructor's IR (as CL's)
    assert_eq!(xqx("element p {element e {}}"), xqx("<p><e/></p>"));
    let computed = xqx("element {'p'} {element e {}}");
    assert!(computed.contains("<xqx:contentExpr><xqx:elementConstructor>"), "{computed}");
    assert!(!computed.contains("sequenceExpr"), "{computed}");
}
