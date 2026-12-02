//! Evaluate an XQuery main module's text with no environment (a debugging
//! aid): `cargo run -p weft-xpath-ir --example xq -- 'QUERY'`
//! (`--ser`: serialized as its output declarations ask; `--40`: in a 4.0
//! static context, plan-0099 S3; `--msg': a dynamic error with its message,
//! plan-0114 S1; `--module URI FILE': FILE's text a library module for URI
//! at file:///pins/ and its file name, with --msg's answer, plan-0116 S1;
//! `--batch FILE': each line `id TAB version TAB query' --msg's answer at
//! that version, `id TAB answer' a line, a panic `panic', plan-0134 S1;
//! `--seed-state': the query's first atomic item as a random-number-generator
//! seed, `STATE TAB FORM', the state in hex and cl's printed form with each
//! newline `|', no item the empty seed's, plan-0142 S1).
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--seed-state") {
        let q = args.iter().skip(1).find(|a| !a.starts_with("--")).expect("a query");
        fn atomic(items: &[xdm::rt::Item<'_>]) -> Option<xdm::AtomicValue> {
            items.iter().find_map(|i| match i {
                xdm::rt::Item::Atomic(a) => Some(a.clone()),
                _ => None,
            })
        }
        fn finish(items: &[xdm::rt::Item<'_>]) -> String {
            let a = atomic(items);
            // the empty seed's form is current-dateTime()'s, the seed it stands for
            let shown = a.clone().or_else(|| atomic(&xdm::rt::fn_current_datetime()));
            let form = shown.as_ref().and_then(weft_xpath_ir::ctx::cl_seed_form).unwrap_or_default().replace('\n', "|");
            format!("{:016X}\t{form}", weft_xpath_ir::ctx::rng_seed_state(a.as_ref()))
        }
        match weft_xpath_ir::xquery::evaluate_text_then(q, args.iter().any(|a| a == "--40"), &finish) {
            Ok(s) => println!("{s}"),
            Err(e) => println!("error {e}"),
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--batch") {
        use std::io::Write;
        let text = std::fs::read_to_string(&args[i + 1]).expect("the batch file");
        let mut out = std::io::stdout().lock();
        for line in text.lines() {
            let mut f = line.splitn(3, '\t');
            let (id, v, q) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
            let r = std::panic::catch_unwind(|| weft_xpath_ir::xquery::evaluate_text_message(q, v == "4.0"));
            let a = match r {
                Ok(Ok(s)) => s,
                Ok(Err(e)) => format!("error {e}"),
                Err(_) => "panic".to_string(),
            };
            writeln!(out, "{id}\t{}", a.replace(['\n', '\t'], " ")).unwrap();
            out.flush().unwrap();
        }
        return;
    }
    let ser = args.iter().any(|a| a == "--ser");
    let xp40 = args.iter().any(|a| a == "--40");
    let msg = args.iter().any(|a| a == "--msg");
    let mut modules: Vec<(String, String, String)> = Vec::new();
    let mut rest = Vec::new();
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "--module" {
            let (uri, file) = (it.next().expect("a module URI"), it.next().expect("a module file"));
            let name = std::path::Path::new(file).file_name().expect("a file name").to_string_lossy().to_string();
            modules.push((uri.clone(), name, std::fs::read_to_string(file).expect("the module's text")));
        } else if !["--ser", "--40", "--msg"].contains(&a.as_str()) {
            rest.push(a);
        }
    }
    let text = rest.first().expect("a query");
    let r = if !modules.is_empty() {
        let m: Vec<(&str, &str, &str)> = modules.iter().map(|(u, p, t)| (u.as_str(), p.as_str(), t.as_str())).collect();
        weft_xpath_ir::xquery::evaluate_text_message_with(text, &m, xp40)
    } else if ser {
        weft_xpath_ir::xquery::serialize_text(text)
    } else if msg {
        weft_xpath_ir::xquery::evaluate_text_message(text, xp40)
    } else if xp40 {
        weft_xpath_ir::xquery::evaluate_text_40(text)
    } else {
        weft_xpath_ir::xquery::evaluate_text(text)
    };
    match r {
        Ok(s) => println!("{s}"),
        Err(e) => println!("error {e}"),
    }
}
