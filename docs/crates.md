# The crates and the layout

## The crates a user gets

`cargo build` at the root builds these eleven. A name inside the workspace is
the last part (`use xdm::Document`); another project names the package, or
renames it as the [README](../README.md#steps) does.

| package | directory | what it gives you |
|---|---|---|
| `weft-xml` | `crates/xml` | the `weft` command |
| `weft-xdm` | `crates/xdm` | the data model: atomic values, sequences, the document tree, a builder, the XML, HTML, XHTML and text serializers, errors as W3C codes |
| `weft-xdm-generated` | `crates/xdm-generated` | tables generated from the engine: function signatures, the casting matrix, error descriptions, Unicode normalization and case mapping |
| `weft-xquery-parser` | `crates/xquery-parser` | XQuery 3.1 and XPath 3.1 read by a parser generated from the specification's grammar |
| `weft-xpath-parse` | `crates/xpath-parse` | XPath 3.1 read by a hand-written parser |
| `weft-xpath-ir` | `crates/xpath-ir` | plans and evaluates XPath and XQuery; with the feature `xslt`, the XSLT 3.0 compiler and `fn:transform` |
| `weft-xpath-ffi` | `crates/xpath-ffi` | XPath for Swift and Kotlin through uniffi |
| `weft-xforms` | `crates/xforms` | the XForms processing model over a compiled form, and the frames of an SVG scene |
| `weft-svg-syntax` | `crates/svg-syntax` | SVG 1.1's small syntaxes: paths, transforms, lengths, colours |
| `weft-xslt-runner` | `crates/xslt-runner` | the host side of a stylesheet compiled ahead of time |
| `weft-xpointer` | `crates/xpointer` | XPointer: the framework, element(), xmlns() and xpointer() on XPath 3.1; a page module and its glue in `js/` |

## What cargo fetches

`Cargo.lock` names 87 crates from crates.io. The `weft` command builds eight of
them. Nearly all the others are for `uniffi`, which only `weft-xpath-ffi` and
the binding generator use; a plain `cargo build` or `cargo test` at the root
includes `weft-xpath-ffi`.

## Features

- `xslt` (of `weft-xpath-ir`, `weft-xpath-parse`, `weft-xforms` and
  `weft-xpath-ffi`; in no default): the XSLT compiler. The command turns it
  on.
- `parked` and `xquf`: tests of work that is parked
  ([`ADMISSION.md`](../ADMISSION.md)). A user needs neither.

## What else is in the repository

| | |
|---|---|
| `crates/stylesheets/` | stylesheets compiled ahead of time, generated and parked; built only when named with `-p` |
| `crates/uniffi-bindgen/` | uniffi's binding generator (`cargo run -p uniffi-bindgen`) |
| `corpus/` | the small inputs the examples and tests read |
| `js/` | the browser prototype |
| `docs/` | [what is here](README.md) |
| `tools/` | the checks and generators |

Files that say they are generated are: change the generator, not the file.
The generators that read the engine's tables live in the engine's repository.

## Names

The crates share one prefix, set once in the workspace's `Cargo.toml`
(`[workspace.metadata.crate-names]`) and applied by
`python3 -I tools/crate-names.py apply`; `check` holds every manifest,
dependency and script to it.
