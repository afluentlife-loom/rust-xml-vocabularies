//! Print a query's members as the parser writes them (a debugging aid).
fn main() {
    let text = std::env::args().nth(1).expect("a query");
    let (ir, bindings) = weft_xpath_ir::parse::read(&text, weft_xpath_ir::parse::ReadOptions { mode: weft_xpath_ir::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false }).map_err(|e| e.code).expect("reads");
    let mut ns: Vec<(String, String)> = bindings.clone();
    ns.extend(weft_xpath_ir::parse::write::XQUERY_PREDECLARED.iter().chain(weft_xpath_ir::parse::write::IMPLICIT_NAMESPACES).map(|(p, u)| (p.to_string(), u.to_string())));
    let st = weft_xpath_ir::parse::write::Statics { namespaces: ns, default_element_namespace: String::new() };
    let m = st.module_json(&ir).expect("writes");
    for (k, v) in m.members {
        println!("{k}: {}", v.to_text());
    }
    println!("ir: {}", m.body.map(|b| b.to_text()).unwrap_or_default());
}
