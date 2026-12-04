# js/ — an XSLT polyfill prototype over route A

cl plan-0635 (decisions 1056, 1104). Route A — xpath-ir's run-time XSLT
compiler — built for `wasm32-unknown-unknown` as one module
(`crates/xpath-ir/examples/xslt_polyfill.rs`, a cdylib) behind hand-written
glue: no binding generator, no package, nothing published.

- `xslt-polyfill.mjs` — the glue: `createEngine` / `Engine` (compile,
  transform, parse; one synchronous host `loader(kind, url)` for
  xsl:import, xsl:include and document(); the page's recursion bound;
  a linear-memory ceiling), `makeXSLTProcessor` (the browsers'
  XSLTProcessor shape: importStylesheet, transformToFragment,
  transformToDocument, setParameter, getParameter, removeParameter,
  clearParameters, reset), `processXmlStylesheet` (an
  `<?xml-stylesheet type="text/xsl"?>` document), and the result as
  COLUMNS read in place from the module's memory (`buildFromColumns`,
  `packColumns` / `unpackColumns` for a worker by transfer).
- `xslt-stream.mjs` — streaming over route A in a service worker (cl
  plan-0690): BURST, a TransformStream transformer that cuts the document
  element's children out of the incoming text at depth 1 and transforms
  them in growing batches, each batch's result written at once — right
  only for a RECORD-LOCAL stylesheet, which a server's manifest declares
  (the glue refuses a batch whose frame moved, and cannot see position());
  secondary results ride in the stream as `<template data-xslt-target>`
  blocks placed by a small page script.
- page targets (cl plan-0690): `Engine.transform(…, {secondary: true})`
  reads xsl:result-document's results back; `writeTargets` writes each
  whose href is `#id`, `#id?append` or `#id?prepend` (optionally
  `&anything`, XSLT's one-result-per-URI rule) into that page element.
- what a consumer is told (cl plan-0730): text that is never taken back (a
  BURST error after some batches leaves them given);
  `Engine.transform(…, {onResultComplete})` and `writeTargets(doc,
  secondary, onComplete)` report each result document complete (the
  latter once its page target is written); BURST's `onComplete` reports
  each one once its template block is enqueued and the principal after
  its last characters, and its `progress` reports the characters read and
  enqueued, which only grow.
- `mini-dom.mjs` — a minimal DOM for node (node has none): what the glue
  and the cells call, not a browser DOM.
- `test.mjs` — the polyfill's cells in node; `tools/green.sh js` runs them.

Build the module (release, as a page would ship it):

    cargo build --release -p weft-xpath-ir --features xslt \
      --example xslt_polyfill --target wasm32-unknown-unknown
    node js/test.mjs target/wasm32-unknown-unknown/release/examples/xslt_polyfill.wasm

What a page still needs beyond this prototype, and the measurements in
Chrome 158 beside its own XSLTProcessor, are cl
docs/investigations/plan-0635-xslt-polyfill-prototype.xml's.
