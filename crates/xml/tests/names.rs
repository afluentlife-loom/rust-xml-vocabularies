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
    ("xpointer", "crates/xpointer"),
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

/// What crates.io receives (cl plan-0724, decision 1243): every crate of
/// BASES publishable — the public repository from the workspace's one
/// setting, a description for a stranger (no record or decision number),
/// keywords, an include list that ships src/ (no tests, their data or the
/// tooling), the licence files beside it — and every other member not.
/// tools/package-check.sh packages, scans and builds the .crate files.
#[test]
fn every_published_crate_carries_what_crates_io_shows() {
    let ws = text("Cargo.toml");
    assert!(
        ws.contains("\nrepository = \"https://github.com/afluentlife-loom/rust-xml-vocabularies\"\n"),
        "[workspace.package] repository: the public repository, set once"
    );
    for (_, dir) in BASES {
        let manifest = text(&format!("{dir}/Cargo.toml"));
        let package = &manifest[..manifest.find("\n[dependencies]").unwrap_or(manifest.len())];
        for key in ["version", "edition", "license", "readme", "repository"] {
            let want = format!("\n{key}.workspace = true\n");
            assert!(package.contains(&want), "{dir}/Cargo.toml: no {key}.workspace = true");
        }
        assert!(!package.contains("publish = false"), "{dir}: published");
        let description = package.lines().find_map(|l| l.strip_prefix("description = \"")).expect("a description");
        for internal in ["plan-", "decision", "CL tree", "cl tree", ".lisp", "hand-edit"] {
            assert!(!description.contains(internal), "{dir}: the description names {internal:?}");
        }
        assert!(package.lines().any(|l| l.starts_with("keywords = [\"")), "{dir}: no keywords");
        let include = package.lines().find_map(|l| l.strip_prefix("include = [")).unwrap_or_else(|| panic!("{dir}: no include"));
        assert!(include.starts_with("\"src/**\""), "{dir}: the include list ships src/ first");
        for file in ["\"LICENSE\"", "\"NOTICE\""] {
            assert!(include.contains(file), "{dir}: {file} not included");
        }
        for file in ["LICENSE", "NOTICE"] {
            assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir).join(file).exists(), "{dir}/{file}");
        }
        if manifest.contains("\nxslt = [") || manifest.contains("\nxslt = []") {
            assert!(manifest.contains("[package.metadata.docs.rs]\nfeatures = [\"xslt\"]"), "{dir}: docs.rs documents xslt");
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut others = vec!["crates/uniffi-bindgen".to_string()];
    for entry in std::fs::read_dir(root.join("crates/stylesheets")).expect("crates/stylesheets") {
        others.push(format!("crates/stylesheets/{}", entry.unwrap().file_name().to_str().unwrap()));
    }
    for dir in others {
        assert!(text(&format!("{dir}/Cargo.toml")).contains("\npublish = false\n"), "{dir}: publish = false");
    }
}
