//! The crate-name prefix held in every tier that builds this crate (cl
//! plan-0655, decisions 1106 and 1108): the workspace's one setting,
//! [workspace.metadata.crate-names] prefix, is every crate's package prefix,
//! its [workspace.dependencies] packages' and this command's binary name.
//! tools/crate-names.py check holds the scripts and the crates' own paths too.

fn text(path: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)).expect(path)
}

fn prefix() -> String {
    let ws = text("Cargo.toml");
    let table = ws.find("\n[workspace.metadata.crate-names]").expect("the setting's table");
    let line = ws[table..].lines().find(|l| l.starts_with("prefix")).expect("prefix = ...");
    line.split('"').nth(1).expect("a quoted prefix").to_string()
}

const BASES: &[(&str, &str)] = &[
    ("xdm-generated", "crates/xdm-generated"),
    ("xdm", "crates/xdm"),
    ("xquery-parser", "crates/xquery-parser"),
    ("xpath-ir", "crates/xpath-ir"),
    ("xpath-parse", "crates/xpath-parse"),
    ("xpath-ffi", "crates/xpath-ffi"),
    ("xslt-runner", "crates/xslt-runner"),
    ("svg-syntax", "crates/svg-syntax"),
    ("xforms", "crates/xforms"),
    ("xml", "crates/xml"),
];

#[test]
fn every_package_name_is_the_prefix_s() {
    let p = prefix();
    assert_eq!(p, "weft", "decision 1108");
    let ws = text("Cargo.toml");
    for (base, dir) in BASES {
        let manifest = text(&format!("{dir}/Cargo.toml"));
        let want = format!("name = \"{p}-{base}\"");
        assert!(manifest.lines().any(|l| l == want), "{dir}/Cargo.toml: not {want}");
        if *base != "xml" {
            let dep = format!("{base} = {{ package = \"{p}-{base}\", path = \"{dir}\", version = ");
            assert!(ws.contains(&dep), "Cargo.toml's [workspace.dependencies]: no {dep}");
        }
    }
    assert_eq!(env!("CARGO_PKG_NAME"), format!("{p}-xml"));
    let bin = text("crates/xml/Cargo.toml");
    assert!(bin.contains(&format!("[[bin]]\nname = \"{p}\"")), "decision 1109: the binary is the prefix");
}
