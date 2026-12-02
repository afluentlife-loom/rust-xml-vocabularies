//! cl plan-0368 (611; cl plan-0363 R1): fn:type-of names a built-in type
//! as the engine does since cl plan-0363 (`xs:NCName', not `xs:ncname'), and
//! fn:atomic-type-annotation answers the engine's fn:schema-type-record for
//! it (spec:fn-40#func-atomic-type-annotation “fn:atomic-type-annotation”;
//! ctx::schema_type_map). Every expected string is the CL engine's at cl
//! plan-0368's base (its cells611.lisp, plan-0363's census with the record's
//! fields: s1-cl-cells611.txt), but where named: xs:dateTimeStamp, which the
//! kernel holds as an xs:dateTime (xdm rt/coerce.rs), and xs:QName's
//! constructor row, whose empty `constructor' the engine calls to the empty
//! sequence (spec:xpath-40#id-dynamic-function-invocation “Dynamic Function
//! Calls”: `applied to … the empty sequence') where this port raises XPTY0004
//! (named in cl plan-0368, a dynamic call's gap, not the record's). Until cl
//! plan-0368 fn:atomic-type-annotation was a missing function here.

use weft_xpath_ir::xquery::evaluate_text_message;

fn answer(text: &str, v40: bool) -> String {
    match evaluate_text_message(text, v40) {
        Ok(v) => v,
        Err(e) => format!("!{}", e.split(' ').next().unwrap_or("")),
    }
}

/// (type, the census's lexical value): plan-0363's 44 constructible
/// built-ins.
const LEXICAL: &[(&str, &str)] = &[
    ("string", "a"),
    ("normalizedString", "a"),
    ("token", "a"),
    ("language", "en"),
    ("NMTOKEN", "a"),
    ("Name", "a"),
    ("NCName", "a"),
    ("ID", "a"),
    ("IDREF", "a"),
    ("ENTITY", "a"),
    ("boolean", "true"),
    ("decimal", "1.5"),
    ("integer", "1"),
    ("nonPositiveInteger", "0"),
    ("negativeInteger", "-1"),
    ("long", "1"),
    ("int", "1"),
    ("short", "1"),
    ("byte", "1"),
    ("nonNegativeInteger", "1"),
    ("unsignedLong", "1"),
    ("unsignedInt", "1"),
    ("unsignedShort", "1"),
    ("unsignedByte", "1"),
    ("positiveInteger", "1"),
    ("float", "1"),
    ("double", "1"),
    ("duration", "P1D"),
    ("dayTimeDuration", "P1D"),
    ("yearMonthDuration", "P1Y"),
    ("dateTime", "2002-02-02T00:00:00"),
    ("dateTimeStamp", "2002-02-02T00:00:00Z"),
    ("time", "00:00:00"),
    ("date", "2002-02-02"),
    ("gYearMonth", "2002-02"),
    ("gYear", "2002"),
    ("gMonthDay", "--02-02"),
    ("gDay", "---02"),
    ("gMonth", "--02"),
    ("hexBinary", "00"),
    ("base64Binary", "AA=="),
    ("anyURI", "a"),
    ("QName", "a"),
    ("untypedAtomic", "a"),
];

/// (type, the engine's record as the census renders it: name | is-simple |
/// variety | base-type()?name | primitive-type()?name | matches(the value) |
/// the keys | type-of(constructor(the lexical value))).
const RECORDS: &[(&str, &str)] = &[
    ("string", "xs:string | true | atomic | xs:anyAtomicType | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:string"),
    ("normalizedString", "xs:normalizedString | true | atomic | xs:string | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:normalizedString"),
    ("token", "xs:token | true | atomic | xs:normalizedString | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:token"),
    ("language", "xs:language | true | atomic | xs:token | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:language"),
    ("NMTOKEN", "xs:NMTOKEN | true | atomic | xs:token | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:NMTOKEN"),
    ("Name", "xs:Name | true | atomic | xs:token | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:Name"),
    ("NCName", "xs:NCName | true | atomic | xs:Name | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:NCName"),
    ("ID", "xs:ID | true | atomic | xs:NCName | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:ID"),
    ("IDREF", "xs:IDREF | true | atomic | xs:NCName | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:IDREF"),
    ("ENTITY", "xs:ENTITY | true | atomic | xs:NCName | xs:string | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:ENTITY"),
    ("boolean", "xs:boolean | true | atomic | xs:anyAtomicType | xs:boolean | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:boolean"),
    ("decimal", "xs:decimal | true | atomic | xs:anyAtomicType | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:decimal"),
    ("integer", "xs:integer | true | atomic | xs:decimal | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:integer"),
    ("nonPositiveInteger", "xs:nonPositiveInteger | true | atomic | xs:integer | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:nonPositiveInteger"),
    ("negativeInteger", "xs:negativeInteger | true | atomic | xs:nonPositiveInteger | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:negativeInteger"),
    ("long", "xs:long | true | atomic | xs:integer | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:long"),
    ("int", "xs:int | true | atomic | xs:long | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:int"),
    ("short", "xs:short | true | atomic | xs:int | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:short"),
    ("byte", "xs:byte | true | atomic | xs:short | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:byte"),
    ("nonNegativeInteger", "xs:nonNegativeInteger | true | atomic | xs:integer | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:nonNegativeInteger"),
    ("unsignedLong", "xs:unsignedLong | true | atomic | xs:nonNegativeInteger | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:unsignedLong"),
    ("unsignedInt", "xs:unsignedInt | true | atomic | xs:unsignedLong | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:unsignedInt"),
    ("unsignedShort", "xs:unsignedShort | true | atomic | xs:unsignedInt | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:unsignedShort"),
    ("unsignedByte", "xs:unsignedByte | true | atomic | xs:unsignedShort | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:unsignedByte"),
    ("positiveInteger", "xs:positiveInteger | true | atomic | xs:nonNegativeInteger | xs:decimal | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:positiveInteger"),
    ("float", "xs:float | true | atomic | xs:anyAtomicType | xs:float | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:float"),
    ("double", "xs:double | true | atomic | xs:anyAtomicType | xs:double | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:double"),
    ("duration", "xs:duration | true | atomic | xs:anyAtomicType | xs:duration | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:duration"),
    ("dayTimeDuration", "xs:dayTimeDuration | true | atomic | xs:duration | xs:duration | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:dayTimeDuration"),
    ("yearMonthDuration", "xs:yearMonthDuration | true | atomic | xs:duration | xs:duration | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:yearMonthDuration"),
    ("dateTime", "xs:dateTime | true | atomic | xs:anyAtomicType | xs:dateTime | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:dateTime"),
    ("dateTimeStamp", "xs:dateTimeStamp | true | atomic | xs:dateTime | xs:dateTime | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:dateTimeStamp"),
    ("time", "xs:time | true | atomic | xs:anyAtomicType | xs:time | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:time"),
    ("date", "xs:date | true | atomic | xs:anyAtomicType | xs:date | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:date"),
    ("gYearMonth", "xs:gYearMonth | true | atomic | xs:anyAtomicType | xs:gYearMonth | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:gYearMonth"),
    ("gYear", "xs:gYear | true | atomic | xs:anyAtomicType | xs:gYear | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:gYear"),
    ("gMonthDay", "xs:gMonthDay | true | atomic | xs:anyAtomicType | xs:gMonthDay | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:gMonthDay"),
    ("gDay", "xs:gDay | true | atomic | xs:anyAtomicType | xs:gDay | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:gDay"),
    ("gMonth", "xs:gMonth | true | atomic | xs:anyAtomicType | xs:gMonth | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:gMonth"),
    ("hexBinary", "xs:hexBinary | true | atomic | xs:anyAtomicType | xs:hexBinary | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:hexBinary"),
    ("base64Binary", "xs:base64Binary | true | atomic | xs:anyAtomicType | xs:base64Binary | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:base64Binary"),
    ("anyURI", "xs:anyURI | true | atomic | xs:anyAtomicType | xs:anyURI | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:anyURI"),
    ("QName", "xs:QName | true | atomic | xs:anyAtomicType | xs:QName | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | empty-sequence()"),
    ("untypedAtomic", "xs:untypedAtomic | true | atomic | xs:anyAtomicType | xs:untypedAtomic | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:untypedAtomic"),
];

#[test]
fn fn_type_of_names_every_built_in_as_the_engine_does() {
    let mut bad = Vec::new();
    for (t, lex) in LEXICAL {
        let got = answer(&format!("type-of(xs:{t}('{lex}'))"), true);
        // the kernel's xs:dateTimeStamp is an xs:dateTime (named)
        let want = if *t == "dateTimeStamp" { "xs:dateTime".to_string() } else { format!("xs:{t}") };
        if got != want {
            bad.push(format!("{t}: {got} (want {want})"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn fn_atomic_type_annotation_answers_the_engines_record() {
    let mut bad = Vec::new();
    for (t, want) in RECORDS {
        let lex = LEXICAL.iter().find(|(n, _)| n == t).unwrap().1;
        let call = if *t == "QName" { "'-'".to_string() } else { format!("if (map:contains($r, 'constructor')) then type-of($r?constructor('{lex}')) else '-'") };
        let q = format!("let $r := atomic-type-annotation(xs:{t}('{lex}')) return string-join((string($r?name), string($r?is-simple), string($r?variety), string($r?base-type()?name), string($r?primitive-type()?name), string($r?matches(xs:{t}('{lex}'))), string-join(sort(map:keys($r)), ','), {call}), ' | ')");
        let got = answer(&q, true);
        let want = match *t {
            // the kernel's xs:dateTime record (named)
            "dateTimeStamp" => "xs:dateTime | true | atomic | xs:anyAtomicType | xs:dateTime | true | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety | xs:dateTime".to_string(),
            // the record the engine's; its empty constructor not called
            "QName" => want.replace("| empty-sequence()", "| -"),
            _ => want.to_string(),
        };
        if got != want {
            bad.push(format!("{t}: {got}\n   want {want}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_records_chain_fields_and_door_are_the_engines() {
    let cells: &[(&str, &str)] = &[
        ("atomic-type-annotation(1)?base-type()?base-type()?base-type()?name ! string()", "xs:anySimpleType"),
        ("string-join(atomic-type-annotation(1)?base-type()?base-type()?base-type()?base-type() ! string(?name), ',')", "xs:anyType"),
        ("let $r := atomic-type-annotation(xs:anyURI('a'))?base-type()?base-type() return string-join((string($r?name), string($r?is-simple), string($r?variety), string-join(sort(map:keys($r)), ',')), ' | ')", "xs:anySimpleType | true |  | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety"),
        ("let $r := atomic-type-annotation(xs:anyURI('a'))?base-type()?base-type()?base-type() return string-join((string($r?name), string($r?is-simple), string($r?variety), string-join(sort(map:keys($r)), ',')), ' | ')", "xs:anyType | false | mixed | base-type,constructor,is-simple,matches,members,name,primitive-type,simple-content-type,variety"),
        ("atomic-type-annotation(xs:integer(1))?matches(xs:byte(1))", "true"),
        ("atomic-type-annotation(xs:byte(1))?matches(1)", "false"),
        ("atomic-type-annotation(xs:byte(1))?constructor(300)", "!FORG0001"),
        ("atomic-type-annotation(())", "!XPTY0004"),
        ("atomic-type-annotation((1, 2))", "!XPTY0004"),
        ("atomic-type-annotation(parse-xml('<a>1</a>')/a)?name ! string()", "xs:untypedAtomic"),
        ("atomic-type-annotation([1])?name ! string()", "xs:integer"),
        ("atomic-type-annotation(xs:NMTOKENS('a b'))", "!XPTY0004"),
    ];
    let mut bad = Vec::new();
    for (q, want) in cells {
        let got = answer(q, true);
        if got != *want {
            bad.push(format!("{q}: {got} (the engine {want})"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
    // a 4.0 function: under 3.1 no function of that name
    assert_eq!(answer("atomic-type-annotation(1)", false), "!XPST0017");
}

/// The bare root step (cl plan-0363's 601 b, plan-0356's here): `/' over a
/// context item that is no node is the absolute path's own refusal,
/// XPTY0004 under 4.0 (spec:xpath-40#id-absolute-single-slash “Absolute Path
/// Expressions: Single Slash”) and XPTY0020 under 3.1
/// (spec:xpath-31#id-path-expressions “Path Expressions”, XPath 3.1 §3.3);
/// the engine's answers. A map's or an array's `/' under 4.0 is its JTree's
/// root in the engine (count 1) and a not-yet here: this port has no JNodes.
#[test]
fn the_bare_root_step_is_the_engines() {
    let cells: &[(&str, &str, &str)] = &[
        ("1 ! (/)", "!XPTY0004", "!XPTY0020"),
        ("'a' ! (/)", "!XPTY0004", "!XPTY0020"),
        ("(1, 2) ! (/)", "!XPTY0004", "!XPTY0020"),
        ("true#0 ! (/)", "!XPTY0004", "!XPTY0020"),
        ("count(1 ! (/))", "!XPTY0004", "!XPTY0020"),
        ("exists(1 ! (/))", "!XPTY0004", "!XPTY0020"),
        ("1 ! (/a)", "!XPTY0004", "!XPTY0020"),
        ("1 ! (//a)", "!XPTY0004", "!XPTY0020"),
        ("[1] ! (/) ! count(.)", "!NOTYET", "!XPTY0020"),
        ("/", "!XPDY0002", "!XPDY0002"),
        ("count(parse-xml('<a/>') ! (/))", "1", "1"),
        ("<a/> ! (/)", "!XPDY0050", "!XPDY0050"),
    ];
    let mut bad = Vec::new();
    for (q, w40, w31) in cells {
        for (v40, want) in [(true, w40), (false, w31)] {
            let got = answer(q, v40);
            if got != *want {
                bad.push(format!("{q} under {}: {got} (want {want})", if v40 { "4.0" } else { "3.1" }));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
