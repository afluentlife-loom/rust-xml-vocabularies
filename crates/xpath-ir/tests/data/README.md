qt3-cases.json — VERSION 3 of the hand list *SETS* (plan-0055 S2, plan-0049
R-R3): the universe's cases in those 75 sets, with their environments and
files — 3,725 cases, 27 environments, 7 documents, corpus
qt3tests-83993587711d — written in cl-xml-vocabularies at 80a8ffa3 (the
revision the Swift port's frozen row names) in a cold image by
`(cl-xml-vocabularies/qt3-export:export-sets :output …)`; parity
4300/4300 (562 not applicable, 13 needing a schema). SHA-256 d70e80ee…,
byte-identical to the Swift port's file. Until plan-0055 it was the retired
version 1 (a bare array, 3,414 cases, no environments; 1bc7dd0c…).
Regenerate rather than edit: tests/wire.rs checks it re-encodes byte for
byte.

qt3-universe.json — version 3 (plan-0021; version 2 was plan-0014 S2,
plan-0018 S1): every QT3 case the CL engine passes on the XPath route that
needs no schema, with the environments and files those cases read, and on
a case the dependencies the CL driver applied and what its literal URIs
read. Generated in cl-xml-vocabularies at cf2bbbee (play/wsl-exp,
plan-0021) by `(cl-xml-vocabularies/qt3-export:export-all DIR)`, corpus
qt3tests-83993587711d: 22502 cases (0 with a named unsupported part);
outside the universe 6328 not applicable, 2389 not passed by CL on the XPath
route, 259 needing a schema; 627 environments, 203 documents; parity
31478/31478. Regenerate rather than edit: tests/universe.rs checks it
re-encodes byte for byte.

qt3-universe-modules.json — the universe's SUPPLEMENT (plan-0034 S1): for
the 51 universe cases whose QT3 test-case declares library modules
(<module uri file>), that table, and the 30 module files' text. Version 3
of the export carries neither (the CL driver reads <module> from the
catalog when fn:load-xquery-module asks), so the port had nothing to load.
Written by `python3 -I tools/emit-universe-modules.py CORPUS
crates/xpath-ir/tests/data/qt3-universe.json`, CORPUS the QT3 tree at the
export's digest (qt3tests-83993587711d); regenerate rather than edit. It
goes when the exporter writes `modules' on universe rows (a version 5).
tests/universe.rs and examples/differential.rs read it beside the export.

qt3-xpath-oracle.json — the XPath parity TARGET since plan-0039 S0 (David,
2026-10-29): the universe read by the CL XPath mode (plan-0035 S1,
WRITE-ORACLE): each case body's IR, its assertion operands' and its
environments' selects' (text and IR), and the parity line against
qt3-universe.json's src/parser IR (22,501 of 22,502 bodies the same; the
one, MapConstructor-025, QT3 accepts either way). Generated in
cl-xml-vocabularies at 80a8ffa3 by
`(cl-xml-vocabularies/qt3-export:export-all DIR :version 4)`, beside a
qt3-universe.json byte-identical to the committed one; regenerate rather
than edit. tests/xpath_parity.rs reads it.

plan-0127/, plan-0142/, plan-0151/ — the CL answers and the cells
tests/plan.rs judges this port's random-number seeds, number casts and
fn:sum against (s1-cl-probes.txt, s1-cl2-probes.txt and s1-floats.tsv CL's
probe logs, cells.tsv each plan's cells), moved here from
docs/investigations/ by cl plan-0675 (cl plan-0662 R3): a test's input
belongs with the test's data, and the development records it came from do
not ship (tools/fresh-snapshot.exclude). The bytes are those plans'.
