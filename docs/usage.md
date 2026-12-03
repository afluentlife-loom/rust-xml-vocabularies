# Using weft

Each section is one job. Install first: [README](../README.md#install).

## Run an expression, a query or a stylesheet

```text
weft xpath EXPRESSION [FILE.xml]
weft xquery QUERY.xq [FILE.xml]
weft xquery -e 'QUERY TEXT' [FILE.xml]
weft xslt [-o DIRECTORY [--allow-outside]] STYLESHEET.xsl [SOURCE.xml]
```

- The file is the context item, or the stylesheet's source. `-` reads
  standard input. Text must be UTF-8, or UTF-16 with a byte order mark.
- With no source, a stylesheet starts at its `xsl:initial-template`.
- `doc()` and the functions like it read files. A relative name is resolved
  against the query's or the stylesheet's own location, and for `weft xpath`
  and `weft xquery -e` against the current directory.
- XPath and XQuery results are serialized as XML with no declaration, or as
  the query's `declare option output:…` asks. A stylesheet's result follows
  its `xsl:output`.
- The principal result is printed. With `-o DIRECTORY`, each document that
  `xsl:result-document` makes is written under DIRECTORY, at its `href` and by
  its own output definition; directories are made as needed. All of them are
  made before any is written. Without `-o`, a stylesheet that makes one is an
  error that names it.
- An `href` outside DIRECTORY (`../x.xml`, an absolute `file:` URI, a link
  that leads out) is refused, unless `--allow-outside` is given. An `href`
  that is not a file's is always refused.
- Exit status: 0; 1 for an error, its W3C code and message on standard error;
  2 for a usage error.

## Query a document from Rust

An XPath expression is also an XQuery, so one call serves both. The result
comes back serialized.

```rust
use xpath_ir::ctx::DocSource;
use xpath_ir::xquery::run_main_module;

/// What doc() and unparsed-text() may read: here, nothing.
struct NoDocuments;
impl DocSource for NoDocuments {
    fn path_of(&self, _uri: &str) -> Option<String> {
        None
    }
    fn bytes(&self, _path: &str) -> Option<&[u8]> {
        None
    }
    fn uri_of(&self, path: &str) -> String {
        path.to_string()
    }
}

fn main() {
    let document = ("<d><i n='1'/><i n='2'/></d>", "file:///d.xml"); // its text and its URI
    match run_main_module("sum(//@n) + 1", "file:///query.xq", Some(document), &NoDocuments) {
        Ok(result) => println!("{result}"),
        Err(error) => eprintln!("{error}"), // the W3C error code, then a message
    }
}
```

It prints `4`. From the repository:

```sh
cargo run --locked -p weft-xml --example query     # => 4
```

## Transform many documents with one stylesheet

Compile once and run the result as often as you like. A compiled stylesheet
is plain data (`Send + Sync`), so threads can share it; each run has its own
arena, which holds the source and every tree the run makes and frees them
together.

```rust
use xdm::{arena::TreeArena, rt::Item, Document, XdmError};
use xpath_ir::ctx::Dyn;
use xpath_ir::xslt::transform::{run, strip, Invocation};
use xpath_ir::xslt::{compile_text, Resources};

/// What xsl:import, xsl:include and document() may read: here, nothing.
struct NoFiles;
impl Resources for NoFiles {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}
static NO_FILES: NoFiles = NoFiles;

fn main() -> Result<(), XdmError> {
    let text = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
      <xsl:output omit-xml-declaration="yes"/>
      <xsl:template match="/"><n><xsl:value-of select="sum(//@n)"/></n></xsl:template>
    </xsl:stylesheet>"#;
    let sheet = compile_text(text, "file:///sum.xsl", &NO_FILES)?;
    for source in ["<d><i n='1'/><i n='2'/></d>", "<d><i n='40'/><i n='2'/></d>"] {
        let arena = TreeArena::new(); // holds the source and every tree the run makes
        let mut context = Dyn::empty();
        context.arena = Some(&arena);
        let document: &Document = arena.alloc(Document::parse(source)?);
        let root = strip(&sheet, document, &context).root_ref(); // xsl:strip-space
        let outcome = run(&sheet, &context, Invocation { source: Some(Item::Node(root)), ..Invocation::default() })?;
        let tree = outcome.tree.expect("a principal result");
        println!("{}", xpath_ir::serfn::serialize_document_checked(&tree, &outcome.params)?);
    }
    Ok(())
}
```

It prints `<n>3</n>` and `<n>42</n>`. From the repository:

```sh
cargo run --locked -p weft-xml --example compile_once
```

`Invocation` also takes stylesheet parameters, an initial template, mode or
function. `crates/xml/src/main.rs`, the command, is the example that reads
files.

## Stream a large document

Where a stylesheet declares its initial mode streamable (`<xsl:mode
streamable="yes"/>`), the source can be read as it comes and the result taken
as it is made. `weft xslt` does this by itself. In the library,
`transform::streams_source` answers whether the source can be, and why not
where it cannot; `Invocation::stream` takes a `Stream` (any `std::io::Read`,
and the document's URI) in place of `source`; and `transform::run_in_parts`
runs the stylesheet and hands the result's text to a closure, part by part.
An `xsl:source-document streamable="yes"` is read through
`DocSource::open`, which a host whose documents are files should provide: its
default reads the whole file first.

After a run `Dyn::xsl.streamed` says how many documents were read as streams
and which constructs held a node whole, and how deep it was: at depth 0 or 1
the whole document was in memory.

## Decide what a run may reach

The libraries reach nothing a host does not hand them:

- `Resources` (above) answers the modules a stylesheet imports and includes;
  `Dyn::docs`, a `DocSource`, answers `doc()`, `document()` and
  `unparsed-text()` while it runs.
- `Dyn::environment_variables` is empty until the host fills it.
- `xdm::host::Host` is the interface behind files, the clock and the
  environment on every target; `xdm::host::with_host` runs a piece of work
  under a host of your own.
- An external entity or DTD is refused (`FODC0016`) unless the host supplies
  the file (`xdm::dtd::with_supplied_files`), opens the file system
  (`xdm::dtd::with_file_system`), or answers for it by its absolute URI:
  `Resources::entity` for a stylesheet's modules, `DocSource::entity` for the
  documents a run reads. Both refuse everything unless written.

## Limits

The evaluator can be given a quota (`xpath_ir::ctx::Quota`, armed on
`Dyn::meter`; `Limits` in the Swift and Kotlin binding): a number of steps, a
deadline, a memory ceiling. A limit reached is refused with `XPDY0130` and
its name. The memory ceiling needs the program to install the counting
allocator, `xdm::metered::Counting`; the binding does. There is no limit
unless you set one, with one exception: a recursion that would overflow the
stack is refused with the same code
([techniques/deep-input.md](techniques/deep-input.md#recursion-bound)).

## Build for WebAssembly

The library crates build for both WebAssembly targets. Add a target once with
`rustup target add wasm32-wasip1` (or `wasm32-unknown-unknown`), then:

```sh
cargo build --target wasm32-wasip1
```

They start no thread on these targets and make no host call but through
`xdm::host::Host`.

## Run XSLT in a web page

`js/` holds a prototype of an `XSLTProcessor` for a page, over this port
built for `wasm32-unknown-unknown`: [js/README.md](../js/README.md) says how
to build it and what it does not do. It is not published as a package.

## Call it from Swift or Kotlin

`crates/xpath-ffi` gives XPath 3.1 (not XSLT) to Swift and Kotlin through
uniffi: [Apple platforms](../crates/xpath-ffi/apple/README.md),
[Android](../crates/xpath-ffi/android/README.md).
