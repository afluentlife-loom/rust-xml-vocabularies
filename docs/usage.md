# Using weft

Each section is one job. Install first: [README](../README.md#install).

## Run an expression, a query or a stylesheet

```text
weft xpath EXPRESSION [FILE.xml]
weft xquery QUERY.xq [FILE.xml]
weft xquery -e 'QUERY TEXT' [FILE.xml]
weft xslt [-o DIRECTORY [--allow-outside]] [--quiet] STYLESHEET.xsl [SOURCE.xml]
```

Each also takes the limits [below](#run-what-you-do-not-trust).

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
- What `xsl:message` says is written to standard error as it is raised, each
  message starting a line, as XML with no declaration (`a < b` is written
  `a &lt; b`). So is the message of an `xsl:assert` that fails, and those of a
  stylesheet that `fn:transform` runs. `terminate="yes"` then ends the run with
  `XTMM9000`, or the `error-code` given, and exit status 1.
- An error raised by a message's own content does not end the run. It is
  written in the message's place, with its code
  (`xsl:message: FOAR0001 division by zero`), and the run goes on; with
  `terminate="yes"` the run then ends with the message's code, not the
  error's. A limit you set (`--max-steps`, `--max-depth` and the rest) that is
  reached inside a message still ends the run.
- `--quiet` writes no messages, nor the errors in them, and changes nothing
  else: the error that ends a run is still written.
- `weft xpath` and `weft xquery` write no messages: those of a stylesheet that
  their `fn:transform` runs are dropped.
- Exit status: 0; 1 for an error, its W3C code and message on standard error;
  2 for a usage error.

## Run what you do not trust

With no flag, a stylesheet or query can read any file you can, and runs until
it ends. These flags limit it. They go anywhere after `xpath`, `xquery` or
`xslt`, and none is set unless you give it.

| flag | what it limits | with `--untrusted` |
|---|---|---|
| `--read DIRECTORY` | the files it may read: those you name on the command line, and those under DIRECTORY; repeatable | |
| `--no-read` | the same, with no directory: only the files you name | on, unless `--read` is given |
| `--timeout SECONDS` | the time from the start until the result is made | 10 |
| `--max-steps N` | expressions evaluated, calls made and `xsl:for-each` items processed | 100,000,000 |
| `--max-depth N` | calls of templates and functions inside one another | 10,000 |
| `--max-memory MIB` | memory allocated and not yet freed, whatever for, in units of 1,048,576 bytes; not the stacks ([below](#cap-the-memory)) | 512 |

`--untrusted` sets all of them. A flag of your own replaces its value:
`--untrusted --timeout 60 --read shared`. It cannot be combined with
`--allow-outside`, so `-o` writes under its directory or not at all.

**Reading.** The rule covers `doc()`, `document()`, `unparsed-text()`,
`json-doc()`, `xsl:source-document`, `xsl:import`, `xsl:include`, XQuery's
`import module`, `fn:load-xquery-module` and the stylesheets `fn:transform`
names.

- A file outside is refused with the code it would have if it did not exist:
  `FODC0002`, `FOUT1170`, `XTSE0165`, `XQST0059`, `FOQM0002` or `FOXT0002`. A
  stylesheet cannot tell the two apart. If the run fails, a line on standard
  error names the files that were there and not read.
- Symbolic links, `..` and percent-escapes are followed before the file is
  judged, so a link that leads out of DIRECTORY is outside it.
- Only regular files are read: not a FIFO or a device.
- A stylesheet with modules of its own needs `--read` for their directory.
- `collection()` reads nothing with or without a flag (`FODC0002`), and an
  external entity is always refused (`FODC0016`).

**Time.** The clock covers reading standard input, compiling and evaluating.
It does not cover writing a result that is already made. When it runs out the
process ends with `XPDY0130 quota-deadline: …` on standard error and exit
status 1, within a second even if nobody is reading standard error. Documents
for `-o` are then all written or none; a result that was
being streamed to standard output stops where it was.

**Steps, depth and memory.** Reaching one is `XPDY0130` too, its message
starting `quota-steps`, `recursion-depth` or `quota-memory`, and the exit status
is 1. A stylesheet can catch `recursion-depth` with `xsl:try` and go on; it
cannot go on after the other two. With `--max-steps` (and so with
`--untrusted`) a stylesheet that could be streamed has its source read whole
first; `--timeout`, `--read` and `--max-memory` leave it streaming. A recursion
that would overflow the stack is refused with no flag at all.

What `--untrusted` does **not** limit:

- **The stacks.** See the next section.
- **Processor time** beyond the timeout: one core is busy until then. Steps
  are counted apart while a stylesheet is compiled, so a run can spend that
  budget more than once; the timeout is the limit on it all.
- **The size of the result**, where it is streamed. A result that is not
  streamed is made in memory first, so the memory limit bounds it.
- **The files you name.** They are read whatever their size, up to the memory
  limit.

### Cap the memory

`--max-memory` is a cap on the command's heap. The command's own allocator
keeps it: an allocation that would pass it is not made, and the process ends
with `XPDY0130 quota-memory: …` on standard error and exit status 1, as it does
for the clock. Reading, compiling, evaluating and serializing are all under it,
in every thread. A run that stays under it gives what it gives without it, more
slowly where it allocates much: three transformations took 6%, 7% and 34%
longer.

What the cap does not count, and so what to add to it when you size a machine
or a container:

- **The program**: about 15 MB resident before it has done anything.
- **The stacks.** The command reserves 256 MB of address space for each stack
  it needs and uses little of it unless the stylesheet recurses. One that
  recurses until it is refused held 255 MB of stack; at the 10,000 calls of
  `--untrusted`, 222 MB. `--max-depth` lowers it.
- **What the system's allocator keeps** between allocations, which was little:
  of 22 ways to allocate without end, none held more than 80 MB resident
  outside its stacks under `--max-memory 64`, nor 524 MB under the 512 of
  `--untrusted`, the program included (Linux, glibc). It was not measured on
  macOS.

So 1 GB is room for `--untrusted`. Where that must hold whatever the command
does, set a limit outside it as well: run it in a container with a memory limit,
or on Linux in a control group or under `ulimit`. Past the first two the kernel
kills the process (status 137). Past `ulimit` the process aborts (status 134).
Neither says a W3C code. Give `ulimit -v` 1 GiB or more, for the stacks' address
space: one that does not fit is a panic.

```sh
systemd-run --user --scope -p MemoryMax=1G -p MemorySwapMax=0 weft xslt --untrusted s.xsl d.xml
(ulimit -v 1048576; weft xslt --untrusted s.xsl d.xml)
```

This cap is the command's. **A program that embeds the library** chooses its
own allocator, and the library has only a count the evaluator reads as it goes
([Limits](#limits)), which a run can pass. **The library compiled to
WebAssembly** ([below](#build-for-webassembly)) cannot hold more than its
linear memory, and the maximum is the host's to set: when the module is linked
(`--max-memory`, the linker's), or in the runtime that runs it. The browser
polyfill's `memoryCeiling`, 64 MB, is not that cap: an instance above it is
dropped after the call, and a call can pass it.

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

## Changes in 0.3.0

**weft now refuses stylesheets that it used to run.** XSLT 3.0 makes
the 57 mistakes below errors. 0.2.1 and before gave a result all the same and
said nothing; 0.3.0 raises the error. All but the last are static: the stylesheet
does not compile, whether or not the construct would be reached. `XTDE1490` is
raised when the transformation reaches it.

**What to do: correct the stylesheet.** The message says what is wrong, the
section, and the place, which is the module's URI and the element's path in it:

```text
XTSE0090 the attribute odd on xsl:value-of (XSLT 3.0 §3.2), at file:///…/a.xsl#/xsl:stylesheet/xsl:template[1]/xsl:value-of[1]
```

There is no lenient mode, and no flag that brings the old behaviour back. The
only leniency is the specification's: where `version` is above 3.0, forwards
compatible processing
(XSLT 3.0 §3.10) ignores attributes and elements that 3.0 does not know; and an
attribute in a namespace of your own is always permitted.

| code | section | what it is | an example |
|---|---|---|---|
| XTSE0010 | XSLT 3.0 §2.2 | an element where its parent does not permit it, or without a required attribute or child | `<xsl:choose><xsl:when test="1"/><xsl:otherwise/><xsl:otherwise/></xsl:choose>` |
| XTSE0020 | XSLT 3.0 §2.2 | an attribute value its element does not permit | `<xsl:mode warning-on-no-match="Yes"/>` |
| XTSE0080 | XSLT 3.0 §5.1.3 | a name in a reserved namespace | `<xsl:template name="xs:t"/>` |
| XTSE0085 | XSLT 3.0 §24 | an extension element prefix bound to a reserved namespace | `<o xsl:extension-element-prefixes="xs"/>` |
| XTSE0090 | XSLT 3.0 §3.2 | an attribute its element does not have | `<xsl:value-of select="1" odd="2"/>` |
| XTSE0110 | XSLT 3.0 §3.7 | a version that is no decimal | `<o xsl:version="three"/>` |
| XTSE0120 | XSLT 3.0 §3.7 | text at the top level | `loose text` |
| XTSE0125 | XSLT 3.0 §3.7.1 | a default collation list with none that is known | `<o xsl:default-collation="urn:none"/>` |
| XTSE0260 | XSLT 3.0 §4.3 | content in an element that must be empty | `<xsl:strip-space elements="a">x</xsl:strip-space>` |
| XTSE0270 | XSLT 3.0 §4.4.2 | one name both stripped and preserved | `<xsl:strip-space elements="a"/><xsl:preserve-space elements="a"/>` |
| XTSE0340 | XSLT 3.0 §5.5.2 | a predicate pattern as part of another pattern | `<xsl:template match="a \| .[. = 1]"/>` |
| XTSE0500 | XSLT 3.0 §6.1 | a mode or a priority with no match | `<xsl:template name="t" priority="1"/>` |
| XTSE0530 | XSLT 3.0 §6.4 | a priority that is no decimal | `<xsl:template match="a" priority="1e3"/>` |
| XTSE0545 | XSLT 3.0 §6.6.1 | two values for one attribute of one mode | `<xsl:mode use-accumulators="#all"/><xsl:mode use-accumulators=""/>` |
| XTSE0550 | XSLT 3.0 §6.6.2 | a mode list that repeats a mode, or adds to `#all` | `<xsl:template match="a" mode="m m"/>` |
| XTSE0580 | XSLT 3.0 §9.2 | two parameters of one name | `<xsl:iterate select="1"><xsl:param name="p"/><xsl:param name="p"/></xsl:iterate>` |
| XTSE0680 | XSLT 3.0 §10.1.2 | a parameter passed to a named template that has none of that name | `<xsl:template name="t"/><xsl:template name="u"><xsl:call-template name="t"><xsl:with-param name="q"/></xsl:call-template></xsl:template>` |
| XTSE0710 | XSLT 3.0 §10.2.1 | an attribute set that is not declared | `<xsl:attribute-set name="a" use-attribute-sets="b"/>` |
| XTSE0760 | XSLT 3.0 §10.3.2 | a function parameter with a default | `<xsl:function name="f:a"><xsl:param name="p" select="1"/></xsl:function>` |
| XTSE0805 | XSLT 3.0 §11.1.2 | an `xsl:` attribute a literal result element does not have | `<o xsl:if="1"/>` |
| XTSE0809 | XSLT 3.0 §11.1.3 | `#default` excluded where there is no default namespace | `<o xsl:exclude-result-prefixes="#default"/>` |
| XTSE0810 | XSLT 3.0 §11.1.4 | one namespace aliased to two | `<xsl:namespace-alias stylesheet-prefix="f" result-prefix="xs"/><xsl:namespace-alias stylesheet-prefix="f" result-prefix="err"/>` |
| XTSE0840 | XSLT 3.0 §11.3 | `select` and content | `<o><xsl:attribute name="a" select="1">x</xsl:attribute></o>` |
| XTSE0870 | XSLT 3.0 §11.4.3 | `select` and content | `<xsl:value-of select="1">x</xsl:value-of>` |
| XTSE0880 | XSLT 3.0 §11.6 | `select` and content | `<xsl:processing-instruction name="p" select="1">x</xsl:processing-instruction>` |
| XTSE0910 | XSLT 3.0 §11.7 | `select` and content | `<o><xsl:namespace name="p" select="1">x</xsl:namespace></o>` |
| XTSE0940 | XSLT 3.0 §11.8 | `select` and content | `<xsl:comment select="1">x</xsl:comment>` |
| XTSE0975 | XSLT 3.0 §12 | `value` beside `level`, `count`, `from` or `select` | `<xsl:number value="1" level="any"/>` |
| XTSE1015 | XSLT 3.0 §13.1 | `select` and content | `<xsl:perform-sort select="1"><xsl:sort select=".">x</xsl:sort></xsl:perform-sort>` |
| XTSE1017 | XSLT 3.0 §13.1 | `stable` on a sort key after the first | `<xsl:perform-sort select="1"><xsl:sort/><xsl:sort stable="yes"/></xsl:perform-sort>` |
| XTSE1040 | XSLT 3.0 §13.2 | `select` and content | `<xsl:perform-sort select="1"><xsl:sort/><a/></xsl:perform-sort>` |
| XTSE1060 | XSLT 3.0 §14.2.1 | `current-group()` in a pattern | `<xsl:template match="a[current-group()]"/>` |
| XTSE1070 | XSLT 3.0 §14.2.2 | `current-grouping-key()` in a pattern | `<xsl:template match="a[current-grouping-key()]"/>` |
| XTSE1080 | XSLT 3.0 §14.1 | none or several of the four grouping attributes | `<xsl:for-each-group select="1" group-by="." group-adjacent="."><a/></xsl:for-each-group>` |
| XTSE1130 | XSLT 3.0 §17.1 | neither matching nor non-matching branch | `<xsl:analyze-string select="'a'" regex="a"><xsl:fallback/></xsl:analyze-string>` |
| XTSE1205 | XSLT 3.0 §20.2.1 | `use` and content, or neither | `<xsl:key name="k" match="a" use="1">x</xsl:key>` |
| XTSE1210 | XSLT 3.0 §20.2.1 | a collation that is not known | `<xsl:key name="k" match="a" use="1" collation="urn:none"/>` |
| XTSE1220 | XSLT 3.0 §20.2.1 | keys of one name with two collations | `<xsl:key name="k" match="a" use="1"/><xsl:key name="k" match="b" use="1" collation="http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive"/>` |
| XTSE1222 | XSLT 3.0 §20.2.1 | keys of one name that differ in `composite` | `<xsl:key name="k" match="a" use="1"/><xsl:key name="k" match="b" use="1" composite="yes"/>` |
| XTSE1290 | XSLT 3.0 §5.4 | two values for one attribute of one decimal format | `<xsl:decimal-format percent="P"/><xsl:decimal-format percent="Q"/>` |
| XTSE1295 | XSLT 3.0 §5.4 | a zero digit that is none | `<xsl:decimal-format zero-digit="1"/>` |
| XTSE1300 | XSLT 3.0 §5.4 | one character in two roles | `<xsl:decimal-format decimal-separator=","/>` |
| XTSE1560 | XSLT 3.0 §26 | two values for one attribute of one output definition | `<xsl:output indent="no"/><xsl:output indent="yes"/>` |
| XTSE1580 | XSLT 3.0 §26.1 | two character maps of one name | `<xsl:character-map name="m"/><xsl:character-map name="m"/>` |
| XTSE3085 | XSLT 3.0 §3.5.4.1 | an undeclared mode in a package that declares its modes | `<xsl:package version="3.0"><xsl:template match="a" mode="m"/></xsl:package>` |
| XTSE3088 | XSLT 3.0 §10.1.1 | a context item that is absent and has a type | `<xsl:template name="t"><xsl:context-item as="node()" use="absent"/></xsl:template>` |
| XTSE3120 | XSLT 3.0 §7.2 | `xsl:break` or `xsl:next-iteration` not in a tail position | `<xsl:iterate select="1"><xsl:if test="1"><xsl:break/></xsl:if>x</xsl:iterate>` |
| XTSE3125 | XSLT 3.0 §7.2 | `select` and content | `<xsl:iterate select="1"><xsl:break select="1">x</xsl:break></xsl:iterate>` |
| XTSE3140 | XSLT 3.0 §8.3 | `select` and content | `<xsl:try select="1">x<xsl:catch/></xsl:try>` |
| XTSE3150 | XSLT 3.0 §8.3 | `select` and content | `<xsl:try select="1"><xsl:catch select="1">x</xsl:catch></xsl:try>` |
| XTSE3185 | XSLT 3.0 §11.10 | `select` and content | `<xsl:sequence select="1">x</xsl:sequence>` |
| XTSE3195 | XSLT 3.0 §15.3 | `for-each-item` with `for-each-source` or `streamable` | `<xsl:merge><xsl:merge-source for-each-item="1" for-each-source="'a'" select="1"><xsl:merge-key/></xsl:merge-source><xsl:merge-action/></xsl:merge>` |
| XTSE3200 | XSLT 3.0 §15.5 | `select` and content | `<xsl:merge><xsl:merge-source select="1"><xsl:merge-key select=".">x</xsl:merge-key></xsl:merge-source><xsl:merge-action/></xsl:merge>` |
| XTSE3280 | XSLT 3.0 §21.3 | `select` and content | `<xsl:map><xsl:map-entry key="1" select="1">x</xsl:map-entry></xsl:map>` |
| XTSE3350 | XSLT 3.0 §18.2.8 | two accumulators of one name | `<xsl:accumulator name="a" initial-value="1"><xsl:accumulator-rule match="b" select="1"/></xsl:accumulator><xsl:accumulator name="a" initial-value="1"><xsl:accumulator-rule match="b" select="1"/></xsl:accumulator>` |
| XTSE3450 | XSLT 3.0 §9.6 | a static variable that disagrees with the one imported | `<xsl:import href="one.xsl"/><xsl:variable name="s" static="yes" select="2"/>` |
| XTDE1490 | XSLT 3.0 §25.1 | the principal result written by `xsl:result-document` and beside it | `<a/><xsl:result-document href=""><b/></xsl:result-document>` |

`XTSE3120` is the one a stylesheet that worked is likeliest to meet: `<xsl:if
test="…"><xsl:break/></xsl:if>` with an `xsl:next-iteration` after it. Write the
two as `xsl:when` and `xsl:otherwise`.

Some of these codes were raised before for other forms of the same mistake. The
table has every code that a stylesheet can now meet where it did not.

**Results that changed, because they were wrong:**

- `xsl:number` and `format-integer` with a numbering sequence other than digits,
  letters and Roman numerals (`①`, `⒈`, `α`, the digits of other scripts), or with
  words in a language other than English (XSLT 3.0 §12.4);
- `snapshot()` has the node's ancestors (XSLT 3.0 §18.4), and what it and
  `copy-of()` copy has the accumulators' values at the original;
- `inherit-namespaces="no"` (XSLT 3.0 §5.7.1);
- `unparsed-entity-uri()` and `unparsed-entity-public-id()` answer from the DTD
  (XSLT 3.0 §20.4.2, §20.4.3);
- text that a comment divides is one text node before whitespace is stripped from
  a stylesheet (XSLT 3.0 §4.3);
- `item-separator`, an `xsl:result-document`'s own character maps, and the QName
  lists of an output definition (XSLT 3.0 §25.1, §26);
- `xsl:catch` matches an error by its whole name, namespace included, and
  `$err:value` has the value or the message (XSLT 3.0 §8.3). **A catch that named
  a user's error by its local part alone, `errors="err:MINE"` for `f:MINE`, no
  longer matches**: write `errors="f:MINE"`;
- `xsl:comment`, `xsl:processing-instruction` and `xsl:namespace` put a space
  between the atomic values their content gives (XSLT 3.0 §5.7.2);
- a key whose value is its content (XSLT 3.0 §20.2.1); a pattern with a
  parenthesized union, `intersect` or `except` (XSLT 3.0 §5.5.3); `id()` in a
  document whose whitespace was stripped; `document-uri()` of the source;
- a static parameter given to the compiler has that value in the run too (XSLT
  3.0 §9.5).

**Conformance notices are new.** What weft is still known to get wrong it now says
on standard error, where the stylesheet meets it
([Conformance notices](#conformance-notices)). `--no-notices` drops them;
`--strict-conformance` makes one an error.

**For a program that uses the libraries:** `xpath_ir::xslt::compile_text` gives an
`Err` with these codes where it gave a `Stylesheet`. `xdm::dtd::Prepared` and
`xdm::Document` have new public fields, and `Invocation` has `nested`, so write it
with `..Invocation::default()`. `python3 -I tools/api-diff.py` lists the rest.

## Conformance notices

What weft is known to evaluate wrongly, it says where a stylesheet meets it. A
notice never changes a result. `weft xslt` writes each as a line on standard
error; `--no-notices` drops them, and `--strict-conformance` makes one an error,
before the stylesheet runs where the compiler can see it. With strict mode a
streamed result is held until it is whole.

In the library there are two kinds, and both are lists of
`xslt::notice::Notice` (`cause`, `spec`, `location`, `what`), one for each
cause:

```text
sheet.notices                      what the compiler saw; read it after compile_text
sheet.noticed(&outcome.notices)    those, and what this run met; ask it on the same thread,
                                   after the results are serialized
xslt::notice::strict(&notices)     an Err in their place: NONCONFORMING, in the namespace
                                   urn:cl-xml-vocabularies:conformance
```

A cause is a construct weft gets wrong; a mistake in the stylesheet is an error
([Changes in 0.3.0](#changes-in-030)). `location` is the module's URI and the
element's place in it. For a cause only a run can meet it is the first such
construct in the stylesheet, which need not be the one that was run. A
stylesheet with no notice is not proved right
([README](../README.md#when-weft-knows-a-result-may-be-wrong)).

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

## Know what a run has made

A result is only ever added to. What a construct may still withdraw (an
`xsl:try`'s body, `xsl:where-populated`, `xsl:on-empty`) is built apart and
given only once decided. So nothing a host has been given is taken back. If
the run fails after some of it was given, that part stays with the host, and
the run's error is the only sign that it is the start of a failed result.

`transform::run_observed` takes an `Observer` with three optional parts:

- `text`: the result's text in parts, as `run_in_parts` gives it.
- `events`: a `weft_xdm::events::EventSink`. It is told the result's
  structure as it is let go: document start and end; an element's start,
  with its name and the namespace bindings it introduces; attribute; text;
  comment; processing instruction; element end; and, for a raw result, each
  non-node item. They come from the same drain the serializer writes from,
  in document order. An element's start waits until its content begins or
  it ends, since an attribute may still come. Adjacent text events may split
  one text node. With `text` asked for, the events are held to the end
  wherever the text is (`indent`, a DOCTYPE). With events alone, nothing
  waits for a serializer.
- `progress_every`: a number of bytes. The sink's `progress` is then told the
  bytes of the streamed source read, and the principal result's events and
  bytes so far, at most once every that many bytes and once at the end. Each
  count only grows. Without it, nothing is counted.

The sink's `complete` is called once per result document, with a `Complete`
holding its href, its `format` name, its method, its event count, and its
bytes (where it was serialized as it was made). Each secondary result is
reported the moment its `xsl:result-document` closes it. The principal is
reported last, after its last byte. A host using plain `run` can still be
told of each secondary result as it closes, with its tree, through
`Dyn::xsl.completed`; and of each message, through `Dyn::xsl.messages`, which is
given the message's tree, or why its content makes none. With no such host
messages are dropped.

`corpus/events` holds stylesheets whose events
(`crates/xpath-ir/tests/events_cl_0730.rs`) are held equal to the CL
engine's, recorded by `tools/event-differential.sh`.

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
`Dyn::meter`, or given to `xquery::run_main_module_limited`; `Limits` in the
Swift and Kotlin binding): a number of steps, a deadline, a memory ceiling. A
limit reached is refused with `XPDY0130` and its name. What `fn:transform` runs
spends from the same quota. The memory ceiling needs the program to install
the counting allocator, `xdm::metered::Counting`; the binding does. It is a
count of one thread's bytes, read between steps and before some large
allocations: a string or a tree that grows is refused, but an input's text is
in memory before it is asked about. The `weft` command does not use it; its
`--max-memory` is an allocator of its own (`crates/xml/src/main.rs`) that
refuses the allocation and ends the process, which a library cannot do for its
host.

- A stylesheet's static expressions are evaluated while it is compiled, before
  there is a `Dyn` to arm: `Resources::quota` answers for them.
- The deadline is read by the evaluator between steps. It does not end a wait
  for input, nor the rest of a compilation. The `weft` command therefore keeps
  a clock of its own and ends the process; a library host can do the same
  only in a process, or a worker, that it may end.
- An evaluation with a quota reads no document as a stream.
- `xdm::host::Host::recursion_bound` is the depth of calls.

There is no limit unless you set one, with one exception: a recursion that
would overflow the stack is refused with the same code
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
