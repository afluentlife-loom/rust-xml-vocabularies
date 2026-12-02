//! plan-0213: the differential's port side — each NUL-separated
//! expression of a file read by this parser and written as the wire form
//! in XPath's static context (the predeclared prefixes, no default element
//! namespace), one line each, as scripts/oracle-mutations.lisp writes the
//! engine's: the IR, the static error with its code, or UNTRANSLATABLE.
//! GEN, 3.1 (the default) or 4.0, is the generation read (cl plan-0311).
//!
//!   cargo run -p weft-xpath-parse --release --example wire_lines -- IN OUT [GEN]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).expect("the inputs");
    let st = weft_xpath_parse::statics(&[], "");
    let gen = match args.get(3).map(String::as_str) {
        None | Some("3.1") => weft_xpath_parse::Generation::Xpath31,
        Some("4.0") => weft_xpath_parse::Generation::Xpath40,
        Some(g) => panic!("no generation {g}: 3.1 or 4.0"),
    };
    let mut out = String::new();
    for x in text.split('\0') {
        let line = match weft_xpath_parse::wire_in(x, &st, gen) {
            Ok(j) => j.to_text(),
            Err(_) => "UNTRANSLATABLE".to_string(),
        };
        out.push_str(&line.replace('\n', " "));
        out.push('\n');
    }
    std::fs::write(&args[2], out).expect("the output");
}
