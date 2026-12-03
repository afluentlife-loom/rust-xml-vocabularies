# docs/ — what is here

## For a user

- [usage.md](usage.md) — how to use the command, the libraries, WebAssembly
  and the browser polyfill.
- [crates.md](crates.md) — every crate, the features and the source layout.
- [performance.md](performance.md) — the comparison with Saxon and the
  Common Lisp engine, stage by stage.

## For someone reading or changing the code

- [techniques/](techniques/README.md) — the techniques the port rests on: the
  prior art, where the code is and what was measured.
- [testing.md](testing.md) — the checks, how to run them and what each needs.
- [`../ADMISSION.md`](../ADMISSION.md) — what the port carries, for which
  host, and what it refuses by name.

## Tables the checks read

- [xslt-ratchet.tsv](xslt-ratchet.tsv) — the floors of the XSLT 3.0 check, by
  feature area.
- [xslt-err-codes.tsv](xslt-err-codes.tsv) — the cases where the port and the
  engine both raise an error, with different codes.
- [citations.tsv](citations.tsv) — every section and quotation the sources
  cite, with a link to it ([the check](testing.md#the-citations)).
- [frozen-inputs.tsv](frozen-inputs.tsv),
  [export-manifest.json](export-manifest.json) — every file that came from
  somewhere else, with its SHA-256.

## Parked: stylesheets compiled ahead of time to Rust

The port has a second way to run XSLT, in which the Common Lisp engine writes
a stylesheet out as a Rust crate. It is **parked** ([`../ADMISSION.md`](../ADMISSION.md)):
the code is kept and its checks are not run. The percentages in these pages
are that route's, at old commits, and say nothing about the `weft` command.

- [aot-user-guide.md](aot-user-guide.md) — compiling a stylesheet that way.
- [destination.md](destination.md), [ratchet.md](ratchet.md),
  [door-census.md](door-census.md) — its measurements.
- [aot-shards.tsv](aot-shards.tsv), [ratchet-cases.tsv](ratchet-cases.tsv),
  [destination-history.tsv](destination-history.tsv) — their data.
