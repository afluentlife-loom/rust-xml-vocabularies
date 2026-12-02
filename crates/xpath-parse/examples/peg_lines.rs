//! plan-0213: the third reading for the differential's cells — each
//! NUL-separated expression read by the port's GENERATED parser in XPath
//! mode (crates/xquery-parser, from the engine's grammar JSON; the
//! qt3-xpath-oracle's reading), written as wire_lines writes this
//! parser's: where the engine and this parser part from the 3.1 grammar.
//!
//!   cargo run -p weft-xpath-parse --release --example peg_lines -- IN OUT

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).expect("the inputs");
    let st = weft_xpath_parse::statics(&[], "");
    let inputs: Vec<&str> = text.split('\0').collect();
    let lines = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(xpath_ir::parse::STACK)
            .spawn_scoped(s, || {
                inputs
                    .iter()
                    .map(|x| {
                        let r = std::panic::catch_unwind(|| xpath_ir::parse::parity::xpath_json(x, false, &st));
                        match r {
                            Ok(Ok(j)) => j.to_text(),
                            Ok(Err(e)) => format!("UNTRANSLATABLE {e}"),
                            Err(_) => "ERROR panic".to_string(),
                        }
                        .replace('\n', " ")
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap()
            .join()
            .unwrap()
    });
    std::fs::write(&args[2], lines.join("\n") + "\n").expect("the output");
}
