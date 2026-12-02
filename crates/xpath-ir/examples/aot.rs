//! The compiled tier's call boundary, cell by cell (plan-0134 S1): each
//! line of FILE (`id TAB key TAB arguments', the arguments XQuery
//! expressions separated by U+001F) has its arguments evaluated as the
//! members of one array, in a 3.1 context, and handed to the kernel entry
//! the emitted Rust calls for KEY exactly as the emitted code calls it —
//! the argument values as they are, `compat` false (XSLT 3.0) — with no
//! conversion between (crates/stylesheets: `rt::fn_abs(&…)'). The answer
//! as the census's wrapper writes it: `M'+size, `A'+size, `F', `N'+string
//! value, an atomic value's string, joined by `|'; an error `error CODE
//! message'; a key with no compiled entry `none'.
//!
//!     cargo run --release -p weft-xpath-ir --example aot -- s1/aot-args.tsv
use xdm::rt::{self, DateField, DateKind, Item, Seq};
use xdm::XdmResult;

type Entry = for<'d> fn(&[Seq<'d>]) -> XdmResult<Seq<'d>>;

fn opt<'a, 'd>(a: &'a [Seq<'d>], i: usize) -> Option<&'a [Item<'d>]> {
    a.get(i).map(Vec::as_slice)
}

macro_rules! date {
    ($kind:ident, $field:ident, $name:literal) => {
        (|a| rt::fn_date_component(&a[0], DateKind::$kind, DateField::$field, $name)) as Entry
    };
}

/// The F&O key → the kernel entry the emitted code calls for it, by the
/// census of `rt::fn_*' in crates/stylesheets (plan-0134 S1).
fn entry(key: &str) -> Option<Entry> {
    Some(match key {
        "fn:data#1" => |a| rt::fn_data(&a[0]),
        "fn:outermost#1" => |a| rt::fn_outermost(&a[0]),
        "fn:innermost#1" => |a| rt::fn_innermost(&a[0]),
        "fn:number#1" => |a| rt::fn_number(&a[0], false),
        "fn:name#1" => |a| rt::fn_name(&a[0]),
        "fn:local-name#1" => |a| rt::fn_local_name(&a[0]),
        "fn:namespace-uri#1" => |a| rt::fn_namespace_uri(&a[0]),
        "fn:node-name#1" => |a| rt::fn_node_name(&a[0]),
        "fn:nilled#1" => |a| rt::fn_nilled(&a[0]),
        "fn:has-children#1" => |a| rt::fn_has_children(&a[0]),
        "fn:base-uri#1" => |a| rt::fn_base_uri(&a[0]),
        "fn:root#1" => |a| rt::fn_root(&a[0]),
        "fn:generate-id#1" => |a| rt::fn_generate_id(&a[0]),
        "fn:head#1" => |a| Ok(rt::fn_head(&a[0])),
        "fn:tail#1" => |a| Ok(rt::fn_tail(&a[0])),
        "fn:reverse#1" => |a| Ok(rt::fn_reverse(&a[0])),
        "fn:count#1" => |a| Ok(rt::fn_count(&a[0])),
        "fn:empty#1" => |a| Ok(rt::fn_empty(&a[0])),
        "fn:exists#1" => |a| Ok(rt::fn_exists(&a[0])),
        "fn:not#1" => |a| rt::fn_not(&a[0]),
        "fn:boolean#1" => |a| rt::fn_boolean(&a[0]),
        "fn:subsequence#2" | "fn:subsequence#3" => |a| rt::fn_subsequence(&a[0], &a[1], opt(a, 2), false),
        "fn:round#1" | "fn:round#2" => |a| rt::fn_round(&a[0], opt(a, 1)),
        "fn:round-half-to-even#1" | "fn:round-half-to-even#2" => |a| rt::fn_round_half_to_even(&a[0], opt(a, 1)),
        "fn:tokenize#1" | "fn:tokenize#2" | "fn:tokenize#3" => |a| rt::fn_tokenize(&a[0], opt(a, 1), opt(a, 2), false),
        "fn:avg#1" => |a| rt::fn_avg(&a[0]),
        "fn:sum#1" => |a| rt::fn_sum(&a[0]),
        "fn:remove#2" => |a| rt::fn_remove(&a[0], &a[1]),
        "fn:insert-before#3" => |a| rt::fn_insert_before(&a[0], &a[1], &a[2]),
        "fn:index-of#2" => |a| rt::fn_index_of(&a[0], &a[1]),
        "fn:distinct-values#1" => |a| rt::fn_distinct_values(&a[0]),
        "fn:abs#1" => |a| rt::fn_abs(&a[0]),
        "fn:floor#1" => |a| rt::fn_floor(&a[0]),
        "fn:ceiling#1" => |a| rt::fn_ceiling(&a[0]),
        "fn:concat#2" | "fn:concat#3" => |a| rt::fn_concat(a),
        "fn:string#1" => |a| rt::fn_string(&a[0]),
        "fn:string-length#1" => |a| rt::fn_string_length(&a[0]),
        "fn:normalize-space#1" => |a| rt::fn_normalize_space(&a[0], false),
        "fn:upper-case#1" => |a| rt::fn_upper_case(&a[0], false),
        "fn:lower-case#1" => |a| rt::fn_lower_case(&a[0], false),
        "fn:contains#2" => |a| rt::fn_contains(&a[0], &a[1], false),
        "fn:starts-with#2" => |a| rt::fn_starts_with(&a[0], &a[1], false),
        "fn:ends-with#2" => |a| rt::fn_ends_with(&a[0], &a[1], false),
        "fn:substring-before#2" => |a| rt::fn_substring_before(&a[0], &a[1], false),
        "fn:substring-after#2" => |a| rt::fn_substring_after(&a[0], &a[1], false),
        "fn:substring#2" | "fn:substring#3" => |a| rt::fn_substring(&a[0], &a[1], opt(a, 2), false),
        "fn:translate#3" => |a| rt::fn_translate(&a[0], &a[1], &a[2], false),
        "fn:matches#2" | "fn:matches#3" => |a| rt::fn_matches(&a[0], &a[1], opt(a, 2), false),
        "fn:replace#3" | "fn:replace#4" => |a| rt::fn_replace(&a[0], &a[1], &a[2], opt(a, 3), false),
        "fn:string-join#1" | "fn:string-join#2" => |a| rt::fn_string_join(&a[0], opt(a, 1), false),
        "fn:max#1" => |a| rt::fn_max(&a[0]),
        "fn:min#1" => |a| rt::fn_min(&a[0]),
        "fn:codepoints-to-string#1" => |a| rt::fn_codepoints_to_string(&a[0]),
        "fn:string-to-codepoints#1" => |a| rt::fn_string_to_codepoints(&a[0]),
        "fn:local-name-from-QName#1" => |a| rt::fn_local_name_from_qname(&a[0]),
        "fn:namespace-uri-from-QName#1" => |a| rt::fn_namespace_uri_from_qname(&a[0]),
        "fn:prefix-from-QName#1" => |a| rt::fn_prefix_from_qname(&a[0]),
        "fn:dateTime#2" => |a| rt::fn_datetime(&a[0], &a[1]),
        "fn:function-name#1" => |a| rt::function_name(&a[0]),
        "fn:function-arity#1" => |a| rt::function_arity(&a[0]),
        "fn:QName#2" => |a| rt::fn_qname(&a[0], &a[1]),
        "fn:error#0" | "fn:error#1" | "fn:error#2" => |a| rt::fn_error(opt(a, 0), opt(a, 1)),
        "fn:compare#2" => |a| rt::fn_compare(&a[0], &a[1]),
        "fn:year-from-date#1" => date!(Date, Year, "fn:year-from-date"),
        "fn:month-from-date#1" => date!(Date, Month, "fn:month-from-date"),
        "fn:day-from-date#1" => date!(Date, Day, "fn:day-from-date"),
        "fn:year-from-dateTime#1" => date!(DateTime, Year, "fn:year-from-dateTime"),
        "fn:month-from-dateTime#1" => date!(DateTime, Month, "fn:month-from-dateTime"),
        "fn:day-from-dateTime#1" => date!(DateTime, Day, "fn:day-from-dateTime"),
        "fn:hours-from-dateTime#1" => date!(DateTime, Hours, "fn:hours-from-dateTime"),
        "fn:minutes-from-dateTime#1" => date!(DateTime, Minutes, "fn:minutes-from-dateTime"),
        "fn:seconds-from-dateTime#1" => date!(DateTime, Seconds, "fn:seconds-from-dateTime"),
        "fn:hours-from-time#1" => date!(Time, Hours, "fn:hours-from-time"),
        "fn:minutes-from-time#1" => date!(Time, Minutes, "fn:minutes-from-time"),
        "fn:seconds-from-time#1" => date!(Time, Seconds, "fn:seconds-from-time"),
        _ => return None,
    })
}

fn render(v: &[Item<'_>]) -> String {
    v.iter()
        .map(|i| match i {
            Item::Map(m) => format!("M{}", m.entries.len()),
            Item::Array(a) => format!("A{}", a.len()),
            Item::Function(_) => "F".to_string(),
            Item::Node(n) => format!("N{}", n.string_value()),
            Item::Atomic(a) => a.string_value(),
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn main() {
    let file = std::env::args().nth(1).expect("the argument file");
    let text = std::fs::read_to_string(file).expect("the argument file");
    for line in text.lines() {
        let mut f = line.splitn(3, '\t');
        let (id, key, args) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
        let Some(e) = entry(key) else {
            println!("{id}\tnone");
            continue;
        };
        let query = format!("[{}]", args.split('\u{1f}').collect::<Vec<_>>().join(", "));
        let finish = move |v: &[Item<'_>]| -> String {
            let [Item::Array(members)] = v else { return "error ? not one array".to_string() };
            match e(members) {
                Ok(r) => render(&r),
                Err(x) => format!("error {} {}", x.code, x.message),
            }
        };
        let a = match weft_xpath_ir::xquery::evaluate_text_then(&query, false, &finish) {
            Ok(s) => s,
            Err(x) => format!("error {x}"),
        };
        println!("{id}\t{}", a.replace(['\n', '\t'], " "));
    }
}
