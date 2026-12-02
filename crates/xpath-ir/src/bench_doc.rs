//! The one document plan-0012's benchmark (S4) and its agreement test run
//! over: a catalog of SECTIONS × PER items, every value a function of the
//! item's number, so a run is reproducible to the byte.

/// `<catalog><section name="sN"><item id="iK" price="P"><title>Title
/// K</title><category>C</category></item>…</section>…</catalog>`.
pub fn catalog(sections: usize, per: usize) -> String {
    let categories = ["books", "music", "games"];
    let mut s = String::from("<catalog>");
    for sec in 0..sections {
        s.push_str(&format!("<section name=\"s{sec}\">"));
        for j in 0..per {
            let k = sec * per + j;
            let price = (k * 37) % 1000;
            s.push_str(&format!(
                "<item id=\"i{k}\" price=\"{price}\"><title>Title {k}</title><category>{}</category></item>",
                categories[k % 3]
            ));
        }
        s.push_str("</section>");
    }
    s.push_str("</catalog>");
    s
}
