// The polyfill's cells in node (cl plan-0635): node js/test.mjs FILE.wasm,
// the module built from crates/xpath-ir/examples/xslt_polyfill.rs (tools/
// green.sh js runs it over the js profile's build). Each cell one behaviour
// a page leans on, held to what Chrome 158's own XSLTProcessor answers for it
// (cl plan-0635 s1-chrome.txt, s2-cells.txt) — the DOM here is js/
// mini-dom.mjs, so the cells read the trees, not a browser's rendering.
// One line per cell; `polyfill: N passed, M failed'; exit 1 on a failure.
import { readFileSync } from 'node:fs';
import { Worker } from 'node:worker_threads';
import { createEngine, makeXSLTProcessor, packColumns, unpackColumns, buildFromColumns, processXmlStylesheet, XSLTError } from './xslt-polyfill.mjs';
import { installMiniDOM, XMLSerializer } from './mini-dom.mjs';
import { RecordSplitter, burst, frame, targetsMarkup } from './xslt-stream.mjs';
import { pageTarget, workerScope, WORKER_RECURSION, writeTargets } from './xslt-polyfill.mjs';

const wasm = readFileSync(process.argv[2]);
const files = {
  'http://127.0.0.1/t/doc.xml': '<doc><x>in doc</x></doc>',
  'http://127.0.0.1/t/inc.xsl': '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template name="inc"><included/></xsl:template></xsl:stylesheet>',
};
const loads = [];
const loader = (kind, url) => { loads.push(`${kind} ${url}`); return files[url] ? new TextEncoder().encode(files[url]) : null; };
const engine = await createEngine(wasm, { loader });
installMiniDOM(engine, globalThis, 'http://127.0.0.1/t/page.html');
const XSLTProcessor = makeXSLTProcessor(engine, { onError: () => {} });
const ser = (n) => new XMLSerializer().serializeToString(n);
const parse = (s) => new DOMParser().parseFromString(s, 'application/xml');
const sheet = (body, attrs = '') => parse(`<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"${attrs}>${body}</xsl:stylesheet>`);

let passed = 0, failed = 0;
async function cell(name, f) {
  try {
    await f();
    passed++;
    console.log(`ok    ${name}`);
  } catch (e) {
    failed++;
    console.log(`FAIL  ${name}: ${e.message}`);
  }
}
const eq = (a, b, what = '') => { if (a !== b) throw new Error(`${what} expected ${JSON.stringify(b)}, got ${JSON.stringify(a)}`); };

await cell('the API: the eight methods', () => {
  const p = new XSLTProcessor();
  for (const m of ['importStylesheet', 'transformToFragment', 'transformToDocument', 'setParameter', 'getParameter', 'removeParameter', 'clearParameters', 'reset']) eq(typeof p[m], 'function', m);
});

await cell("transformToFragment: '*' matches the source's element (WPT document-element)", () => {
  const p = new XSLTProcessor();
  p.importStylesheet(sheet('<xsl:template match="*"><xsl:value-of select="name(.)"/></xsl:template>'));
  const f = p.transformToFragment(parse('<items><item>1</item></items>').documentElement, document);
  eq(f.childNodes.length, 1, 'children');
  eq(f.firstChild.nodeValue, 'items');
});

await cell('parameters: set, get, remove, clear; a string value converts as 1.0 converts', () => {
  const p = new XSLTProcessor();
  p.importStylesheet(sheet('<xsl:param name="n" select="1"/><xsl:output method="text"/><xsl:template match="/"><xsl:value-of select="$n + 1"/></xsl:template>'));
  p.setParameter(null, 'n', '41');
  eq(p.getParameter(null, 'n'), '41');
  eq(p.transformToFragment(parse('<a/>'), document).textContent, '42');
  p.removeParameter(null, 'n');
  eq(p.getParameter(null, 'n'), null);
  eq(p.transformToFragment(parse('<a/>'), document).textContent, '2');
  p.setParameter(null, 'n', '9');
  p.clearParameters();
  eq(p.transformToFragment(parse('<a/>'), document).textContent, '2');
  p.reset();
  let threw = false;
  try { p.transformToFragment(parse('<a/>'), document); } catch { threw = true; }
  eq(threw, true, 'a transform after reset throws');
});

await cell('an explicit xml method: the fragment in no namespace (Chrome: <o><b>x</b></o>), d-o-e text parsed', () => {
  const p = new XSLTProcessor();
  p.importStylesheet(sheet('<xsl:output method="xml"/><xsl:template match="/"><o><xsl:text disable-output-escaping="yes">&lt;b&gt;x&lt;/b&gt;</xsl:text></o></xsl:template>'));
  const f = p.transformToFragment(parse('<a/>'), document);
  eq(f.firstChild.namespaceURI, null, 'o\'s namespace');
  eq(ser(f), '<o><b>x</b></o>');
});

await cell('transformToDocument: an XML document in no browsing context, its scripts never connected to one', () => {
  const p = new XSLTProcessor();
  p.importStylesheet(sheet('<xsl:template match="/"><xsl:copy-of select="/*"/></xsl:template>'));
  const d = p.transformToDocument(parse("<svg xmlns='http://www.w3.org/2000/svg'><script>x</script></svg>"));
  eq(d.documentElement.namespaceURI, 'http://www.w3.org/2000/svg');
  eq(d.documentElement.firstChild.localName, 'script');
  eq(d === document, false);
});

await cell('document() through the API: no load asked, an empty node-set (WPT document-function)', () => {
  loads.length = 0;
  const p = new XSLTProcessor();
  p.importStylesheet(sheet('<xsl:template match="/"><r><xsl:value-of select="count(document(\'doc.xml\'))"/></r></xsl:template>'));
  eq(ser(p.transformToFragment(parse('<a/>'), document)), '<r>0</r>');
  eq(loads.length, 0, 'loads');
});

await cell('document() with loads on: one synchronous load through the host loader; a refusal an empty node-set', () => {
  loads.length = 0;
  const r = engine.transform({ text: '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/"><xsl:value-of select="document(\'doc.xml\')/doc/x"/>|<xsl:value-of select="count(document(\'missing.xml\'))"/></xsl:template></xsl:stylesheet>', base: 'http://127.0.0.1/t/s.xsl' }, '<a/>', 'http://127.0.0.1/t/a.xml', new Map(), { text: true, columns: false, documentLoads: true });
  eq(r.text, 'in doc|0');
  eq(loads.join(','), 'document http://127.0.0.1/t/doc.xml,document http://127.0.0.1/t/missing.xml');
});

await cell('xsl:include through the loader; a refused module a compile error', () => {
  const ok = engine.transform({ text: '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:include href="inc.xsl"/><xsl:template match="/"><xsl:call-template name="inc"/></xsl:template></xsl:stylesheet>', base: 'http://127.0.0.1/t/main.xsl' }, '<a/>', 'http://127.0.0.1/t/a.xml', new Map(), { text: true });
  eq(ok.text, '<included/>');
  let code = null;
  try { engine.compile('<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:import href="nowhere.xsl"/></xsl:stylesheet>', 'http://127.0.0.1/t/bad.xsl'); } catch (e) { code = e instanceof XSLTError ? e.code : e.message; }
  eq(code !== null, true, 'a refused import fails the compile');
});

await cell('an xml-stylesheet document: its PI read, its stylesheet loaded, transformed (text method)', () => {
  files['http://127.0.0.1/t/pi.xsl'] = '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/">n=<xsl:value-of select="count(//i)"/></xsl:template></xsl:stylesheet>';
  const r = processXmlStylesheet(engine, '<?xml version="1.0"?>\n<?xml-stylesheet type="text/xsl" href="pi.xsl"?>\n<l><i/><i/></l>', 'http://127.0.0.1/t/l.xml');
  eq(r.mime, 'text/plain');
  eq(r.text, 'n=2');
  eq(processXmlStylesheet(engine, '<?xml-stylesheet type="text/css" href="x.css"?><l/>', 'http://127.0.0.1/t/l.xml'), null, 'a CSS PI');
});

await cell('function-available() at a 1.0 stylesheet: XSLT 1.0\'s set (WPT functions.tentative; cl plan-0692) — abs unavailable, concat and exsl:node-set available; at 3.0 abs available', () => {
  const fa = (version, name) => {
    const p = new XSLTProcessor();
    p.importStylesheet(parse(`<xsl:stylesheet version="${version}" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:exsl="http://exslt.org/common"><xsl:output method="text"/><xsl:template match="/"><xsl:value-of select="function-available('${name}')"/></xsl:template></xsl:stylesheet>`));
    return p.transformToFragment(parse('<x/>'), document).textContent;
  };
  eq(fa('1.0', 'abs'), 'false', '1.0 abs');
  eq(fa('1.0', 'concat'), 'true', '1.0 concat');
  eq(fa('1.0', 'exsl:node-set'), 'true', '1.0 exsl:node-set');
  eq(fa('3.0', 'abs'), 'true', '3.0 abs');
});

await cell('the columns: built in place, the same tree as the text parsed (namespaces, attributes, comment, PI)', () => {
  const s = { text: '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:p="urn:p"><xsl:output method="xml"/><xsl:template match="/"><p:r a="1" xmlns:q="urn:q"><e q:b="2">t &amp; u</e><!--c--><?pi d?><f xmlns="urn:d"><g/></f></p:r></xsl:template></xsl:stylesheet>', base: 'http://127.0.0.1/t/c.xsl' };
  const r = engine.transform(s, '<a/>', 'http://127.0.0.1/t/a.xml', new Map(), { text: true, columns: true });
  const host = document.createElementNS(null, 'host');
  buildFromColumns(document, r.columns, host, {});
  eq(ser(host.firstChild), ser(parse(r.text).documentElement));
});

await cell('the columns packed into one ArrayBuffer, transferred to a worker and back: the sender detached, the tree the same', async () => {
  const r = engine.transform({ text: '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><r><xsl:copy-of select="//i"/></r></xsl:template></xsl:stylesheet>', base: 'http://127.0.0.1/t/w.xsl' }, '<l><i n="1">a</i><i n="2">b</i></l>', 'http://127.0.0.1/t/a.xml', new Map(), { text: true, columns: true });
  const buf = packColumns(r.columns);
  const w = new Worker('const { parentPort } = require("node:worker_threads"); parentPort.on("message", (b) => parentPort.postMessage(b, [b]));', { eval: true });
  const back = await new Promise((res) => { w.once('message', res); w.postMessage(buf, [buf]); });
  await w.terminate();
  eq(buf.byteLength, 0, 'the sender\'s buffer');
  const host = document.createElementNS(null, 'host');
  buildFromColumns(document, unpackColumns(back), host, {});
  eq(ser(host.firstChild), '<r><i n="1">a</i><i n="2">b</i></r>');
});

const deep = (n) => [`<xsl:stylesheet xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:f='urn:f' xmlns:xs='http://www.w3.org/2001/XMLSchema' exclude-result-prefixes='f xs' version='3.0'><xsl:function name='f:down' as='xs:integer'><xsl:param name='n' as='xs:integer'/><xsl:sequence select='if ($n le 0) then 0 else f:down($n - 1) + 1'/></xsl:function><xsl:template name='xsl:initial-template'><out><xsl:value-of select='f:down(${n})'/></out></xsl:template></xsl:stylesheet>`, null];

await cell('the recursion bound: the kernel\'s (PAGE_RECURSION) refuses 10,000 xsl:function levels by name; 100 answer', () => {
  const e = new engine.constructor(engine.module, { loader: null });
  const [x] = deep(10000);
  let code = null;
  try { e.transform({ text: x, base: 'http://127.0.0.1/t/d.xsl' }, null, '', new Map(), { text: true }); } catch (err) { code = err.code; }
  eq(code, 'XPDY0130');
  eq(e.transform({ text: deep(100)[0], base: 'http://127.0.0.1/t/d.xsl' }, null, '', new Map(), { text: true }).text, '<out>100</out>');
});

await cell('the page\'s own bound: 50 refuses 60 levels; lifted (0) the stack traps, and the engine answers its next call', () => {
  const e = new engine.constructor(engine.module, { loader: null });
  e.setRecursionBound(50);
  let code = null;
  try { e.transform({ text: deep(60)[0], base: 'http://127.0.0.1/t/d.xsl' }, null, '', new Map(), { text: true }); } catch (err) { code = err.code; }
  eq(code, 'XPDY0130', 'at the page\'s 50');
  e.setRecursionBound(0);
  code = null;
  try { e.transform({ text: deep(100000)[0], base: 'http://127.0.0.1/t/d.xsl' }, null, '', new Map(), { text: true }); } catch (err) { code = err.code; }
  eq(code, 'TRAP', 'unbounded');
  e.setRecursionBound(-1);
  eq(e.transform({ text: deep(10)[0], base: 'http://127.0.0.1/t/d.xsl' }, null, '', new Map(), { text: true }).text, '<out>10</out>', 'after the trap');
});

await cell('the worker\'s bound (cl plan-0692): in a WorkerGlobalScope 175 — 173 levels answer, 174 refused by name; node\'s own global the kernel\'s; a host\'s own bound wins', () => {
  const at = (e, n) => { try { return e.transform({ text: deep(n)[0], base: 'http://127.0.0.1/t/d.xsl' }, null, '', new Map(), { text: true }).text; } catch (err) { return err.code; } };
  eq(workerScope(), false, 'node\'s own global a worker');
  const main = new engine.constructor(engine.module, { loader: null });
  eq(main.bound, -1, 'off a worker');
  eq(at(main, 348), '<out>348</out>', 'the kernel\'s, 348');
  eq(at(main, 349), 'XPDY0130', 'the kernel\'s, 349');
  // a worker's global as the platform makes one: node's global put under a WorkerGlobalScope for this cell
  globalThis.WorkerGlobalScope = function WorkerGlobalScope() {};
  globalThis.WorkerGlobalScope.prototype = Object.getPrototypeOf(globalThis);
  try {
    eq(workerScope(), true, 'a worker');
    const w = new engine.constructor(engine.module, { loader: null });
    eq(w.bound, WORKER_RECURSION, 'in a worker');
    eq(at(w, 173), '<out>173</out>', 'the worker\'s, 173');
    eq(at(w, 174), 'XPDY0130', 'the worker\'s, 174');
    const h = new engine.constructor(engine.module, { loader: null, recursionBound: 350 });
    eq(h.bound, 350, 'the host\'s');
    eq(at(h, 348), '<out>348</out>', 'the host\'s 350, 348');
  } finally {
    delete globalThis.WorkerGlobalScope;
  }
});

await cell('the memory ceiling: an instance left above it is dropped after the call, the next call answers', async () => {
  const e = new engine.constructor(engine.module, { loader: null });
  e.live();
  // the ceiling 8 MB above what an instance starts with (the linear stack the link sets is in it)
  e.memoryCeiling = e.memory.buffer.byteLength + (8 << 20);
  const src = `<t>${'<i>x</i>'.repeat(100000)}</t>`;
  const r = e.transform({ text: '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><r><xsl:copy-of select="//i"/></r></xsl:template></xsl:stylesheet>', base: 'http://127.0.0.1/t/m.xsl' }, src, 'http://127.0.0.1/t/m.xml', new Map(), { columns: true });
  const n = r.columns.kinds.length;
  await Promise.resolve();
  eq(e.shedCount, 1, 'dropped');
  eq(n, 200001, 'the views read before the drop');
  eq(e.transform({ text: deep(3)[0], base: 'http://127.0.0.1/t/d.xsl' }, null, '', new Map(), { text: true }).text, '<out>3</out>');
});

// cl plan-0690: secondary results, page targets, and the BURST stream
const html = (body, mode = '') => ({ base: 'http://127.0.0.1/t/s.xsl', text: `<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">${mode}<xsl:output method="html"/>${body}</xsl:stylesheet>` });
const seat = html('<xsl:template match="/"><html><body><h1>t</h1><div id="items"><xsl:apply-templates select="*/item"/></div><ul id="side"/></body></html></xsl:template>'
  + '<xsl:template match="item"><div class="item" id="{@id}"><xsl:apply-templates select="*"/></div><xsl:if test="@flag"><xsl:result-document href="#side?append&amp;{@id}"><li><xsl:value-of select="@id"/></li></xsl:result-document></xsl:if></xsl:template>'
  + '<xsl:template match="name"><b><xsl:value-of select="."/></b></xsl:template>', '<xsl:mode streamable="yes"/>');
const recs = (n) => Array.from({ length: n }, (_, i) => `<item id="i${i}"${i % 50 === 7 ? ' flag="1"' : ''}><name>N&amp;${i} <![CDATA[<c>]]></name><!-- c > --><?p x?></item>\n`).join('');
const docText = (n) => `<?xml version="1.0"?>\n<!DOCTYPE cat [<!ENTITY e "x">]>\n<cat a="1>2">\n${recs(n)}</cat>\n`;
async function pipe(t, text, piece) {
  const parts = [];
  const ts = new TransformStream(t);
  const w = ts.writable.getWriter();
  const reading = (async () => { for await (const c of ts.readable) parts.push(c); })();
  for (let i = 0; i < text.length; i += piece) await w.write(text.slice(i, i + piece));
  await w.close();
  await reading;
  return parts.join('');
}

await cell('xsl:result-document read back: href, method and text of each secondary result (cl plan-0690)', () => {
  const r = engine.transform(html('<xsl:template match="/"><p>main</p><xsl:result-document href="#side"><li>a</li></xsl:result-document><xsl:result-document href="#log?append" method="text">t&lt;</xsl:result-document></xsl:template>'), '<r/>', 'http://127.0.0.1/t/s.xml', new Map(), { text: true, columns: false, secondary: true });
  eq(r.text, '<p>main</p>');
  eq(JSON.stringify(r.secondary), JSON.stringify([{ href: '#side', method: 'html', text: '<li>a</li>' }, { href: '#log?append', method: 'text', text: 't<' }]));
  eq(JSON.stringify([pageTarget('#side'), pageTarget('#log?append'), pageTarget('#log?append&2'), pageTarget('out.html')]), JSON.stringify([{ id: 'side', op: 'replace' }, { id: 'log', op: 'append' }, { id: 'log', op: 'append' }, null]));
  eq(targetsMarkup(r.secondary), '<template data-xslt-target="#side"><li>a</li></template><template data-xslt-target="#log?append">t&lt;</template><script>__xsltTargets();document.currentScript.remove();</script>');
});

await cell('the record splitter: the same records whatever the pieces (comments, CDATA, PIs, a DOCTYPE, a quoted >)', () => {
  const text = docText(40);
  const want = (() => { const s = new RecordSplitter(); s.feed(text); return [s.rootStart, s.take(), s.ended]; })();
  eq(want[0], '<cat a="1>2">');
  eq(want[2], true);
  for (let piece = 1; piece <= 97; piece += 3) {
    const s = new RecordSplitter();
    let got = '';
    for (let i = 0; i < text.length; i += piece) { s.feed(text.slice(i, i + piece)); got += s.take(); }
    eq(got, want[1], `pieces of ${piece}`);
    eq(s.ended, true);
  }
});

await cell('BURST: the same page as one whole transform, in batches, at every piece size; the targets in order', async () => {
  const text = docText(300);
  const whole = engine.transform(seat, text, 'http://127.0.0.1/t/c.xml', new Map(), { text: true, columns: false, secondary: true });
  for (const piece of [7, 1000, 65536]) {
    let stats;
    const out = await pipe(burst(engine, seat, 'http://127.0.0.1/t/c.xml', { first: 512, max: 4096, end: (s) => { stats = s; return ''; } }), text, piece);
    const body = out.replace(/<script>.*?<\/script>/g, '').replace(/<template[^>]*>.*?<\/template>/g, '');
    eq(body, whole.text, `pieces of ${piece}`);
    if (stats.transforms < 4) throw new Error(`${stats.transforms} transforms: not batched`);
    eq([...out.matchAll(/<template data-xslt-target="#side\?append&amp;i\d+"><li>(i\d+)<\/li>/g)].map((m) => m[1]).join(), whole.secondary.map((r) => r.text.slice(4, -5)).join());
    if (whole.secondary.length !== 6) throw new Error(`${whole.secondary.length} secondary results`);
  }
});

await cell('BURST refuses a stylesheet whose frame moves with the records; position() across records it CANNOT see (the manifest must say)', async () => {
  const moving = html('<xsl:template match="/"><h1><xsl:value-of select="count(*/item)"/></h1><div id="items"><xsl:apply-templates select="*/item"/></div></xsl:template><xsl:template match="item"><p><xsl:value-of select="@id"/></p></xsl:template>');
  let err = null;
  try { await pipe(burst(engine, moving, 'http://127.0.0.1/t/c.xml', { first: 64, max: 64, targets: false }), docText(30), 100); } catch (e) { err = e; }
  eq(err?.code, 'BURST');
  const counted = html('<xsl:template match="/"><div id="items"><xsl:apply-templates select="*/item"/></div></xsl:template><xsl:template match="item"><p><xsl:value-of select="position()"/></p></xsl:template>');
  const out = await pipe(burst(engine, counted, 'http://127.0.0.1/t/c.xml', { first: 64, max: 64, targets: false }), docText(30), 100);
  const whole = engine.transform(counted, docText(30), 'http://127.0.0.1/t/c.xml', new Map(), { text: true, columns: false }).text;
  if (out === whole) throw new Error('position() survived the batches: the cell no longer shows the limit');
  eq(JSON.stringify(frame('<a><b></b></a>', '<a><b><i/></b></a>')), JSON.stringify(['<a><b>', '</b></a>']));
});

// cl plan-0730: what a consumer is told — completions after the last character, progress monotone, nothing taken back
await cell('Engine.transform tells each result complete, the secondaries in order, then the principal (cl plan-0730)', () => {
  const told = [];
  const r = engine.transform(html('<xsl:template match="/"><p>main</p><xsl:result-document href="#side"><li>a</li></xsl:result-document><xsl:result-document href="#log?append" method="text">t&lt;</xsl:result-document></xsl:template>'), '<r/>', 'http://127.0.0.1/t/s.xml', new Map(), { text: true, columns: false, secondary: true, onResultComplete: (e) => told.push(e) });
  eq(JSON.stringify(told), JSON.stringify([{ href: '#side', method: 'html', chars: 10 }, { href: '#log?append', method: 'text', chars: 2 }, { href: '', method: 'html', chars: r.text.length }]));
  const none = engine.transform(html('<xsl:template match="/"><p/></xsl:template>'), '<r/>', 'http://127.0.0.1/t/s.xml', new Map(), { text: true, columns: false });
  eq(none.secondary, undefined, 'without the option nothing changes');
});

await cell('writeTargets tells each result complete once its page target is written (cl plan-0730)', () => {
  // the page: two targets, text results (mini-dom has no getElementById; the write is what is pinned)
  const el = (text) => ({ text, replaceChildren(n) { this.text = n; }, append(n) { this.text += n; }, prepend(n) { this.text = n + this.text; } });
  const els = { side: el(''), log: el('x') };
  const page = { getElementById: (id) => els[id] ?? null, createTextNode: (t) => t };
  const told = [];
  const r = engine.transform(html('<xsl:template match="/"><xsl:result-document href="#side" method="text">a</xsl:result-document><xsl:result-document href="#log?append" method="text">t</xsl:result-document><xsl:result-document href="#nowhere" method="text">i</xsl:result-document></xsl:template>'), '<r/>', 'http://127.0.0.1/t/s.xml', new Map(), { text: true, columns: false, secondary: true });
  writeTargets(page, r.secondary, (e) => told.push(`${e.href} ${e.target.id} ${e.target.op} ${els[e.target.id].text}`));
  eq(told.join('|'), '#side side replace a|#log?append log append xt', 'told after each write, the absent target not told');
});

await cell('BURST tells each secondary complete after its block, the principal after its last characters, and progress monotone (cl plan-0730)', async () => {
  const text = docText(300);
  const log = [];
  let out = '';
  const t = burst(engine, seat, 'http://127.0.0.1/t/c.xml', { first: 512, max: 4096,
    onComplete: (e) => log.push({ kind: 'C', e, at: out.length }),
    progress: (p) => log.push({ kind: 'G', p, at: out.length }) });
  const ts = new TransformStream(t);
  const w = ts.writable.getWriter();
  const reading = (async () => { for await (const c of ts.readable) out += c; })();
  for (let i = 0; i < text.length; i += 1000) await w.write(text.slice(i, i + 1000));
  await w.close();
  await reading;
  const c = log.filter((l) => l.kind === 'C');
  eq(c.length, 7, 'six secondaries and the principal');
  for (const { e } of c.slice(0, 6)) {
    const block = `<template data-xslt-target="${e.href.replace(/&/g, '&amp;')}">`;
    if (!out.includes(block)) throw new Error(`${e.href}: no block`);
  }
  const last = c[6].e;
  eq(last.href, '');
  eq(last.chars, out.length - 0, 'the principal: every character enqueued, END adds none here');
  const g = log.filter((l) => l.kind === 'G').map((l) => l.p);
  for (let i = 1; i < g.length; i++) if (g[i].input < g[i - 1].input || g[i].output < g[i - 1].output) throw new Error('progress went back');
  eq(g.at(-1).final, true);
  eq(g.at(-1).input, text.length);
});

console.log(`polyfill: ${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
