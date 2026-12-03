// XPointer's page glue and its htmx extension in node (cl plan-0709):
// node js/xpointer-test.mjs FILE.wasm, the module built from
// crates/xpointer/examples/xpointer_page.rs (tools/green.sh js runs it over
// the js profile's build). The resolver itself is held to the CL module by
// the crate's own tests (tests/conformance_0709.rs); these cells hold what
// the glue adds — the module's answers as JSON, the places a live tree is
// searched by, the native path's refusals, and the extension's hook over
// htmx 4's request context — with no htmx and no browser.
// One line per cell; `xpointer: N passed, M failed'; exit 1 on a failure.
import { readFileSync } from 'node:fs';
import { createXPointer, XPointerError, NativeCannot, parts, bySequence, native, byText } from './xpointer.mjs';
import { directiveOf } from './xpointer-fragment.mjs';
import { extension, fragmentPointer, selectFragment } from './htmx-xpointer.mjs';

const engine = await createXPointer(readFileSync(process.argv[2]));
const XHTML = 'http://www.w3.org/1999/xhtml';
const page = `<html xmlns="${XHTML}"><head><title>t</title></head><body>`
  + `<h2><a id="sec"/>Section</h2><div><p>one</p><p>two <b>bold</b></p></div></body></html>`;

let passed = 0, failed = 0;
function cell(name, f) {
  try {
    f();
    passed++;
    console.log(`ok    ${name}`);
  } catch (e) {
    failed++;
    console.log(`FAIL  ${name}: ${e.message}`);
  }
}
const eq = (a, b, what = '') => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what} expected ${JSON.stringify(b)}, got ${JSON.stringify(a)}`); };
const throws = (f, cls) => {
  try { f(); } catch (e) { if (cls && e.class !== cls && e.name !== cls) throw new Error(`threw ${e.class ?? e.name}, not ${cls}`); return e; }
  throw new Error(`did not throw ${cls}`);
};

// ---- the module's answers ----------------------------------------------
cell('a table XPath climbing from an id answers its element by child sequence', () => {
  const r = engine.resolveText(page, "xpointer(//*[@id='sec']/ancestor::*[2]/*:div[1]/*:p[2])");
  eq(r.items, [{ kind: 'element', seq: '/1/2/2/2', name: 'p', ns: XHTML }]);
});
cell('an xmlns() binding reaches the xpointer() body', () => {
  eq(engine.resolveText(page, `xmlns(h=${XHTML})xpointer(//h:b)`).items[0].seq, '/1/2/2/2/1');
});
cell('the shorthand is the XHTML id', () => eq(engine.resolveText(page, 'sec').items[0].name, 'a'));
cell('element() walks a child sequence', () => eq(engine.resolveText(page, 'element(/1/2/2/1)').items[0].seq, '/1/2/2/1'));
cell('a text node is found by its parent and index', () => {
  eq(engine.resolveText(page, 'xpointer(//*:b/text())').items, [{ kind: 'text', parent: '/1/2/2/2/1', index: 1 }]);
});
cell('an atomic value comes back as its string', () => eq(engine.resolveText(page, 'xpointer(count(//*:p))').items, [{ kind: 'atomic', value: '2' }]));
cell('the XHTML serialization of what is addressed', () => {
  eq(engine.resolveText(page, 'xpointer(//*:p[2])', { xhtml: true }).xhtml, `<p xmlns="${XHTML}">two <b>bold</b></p>`);
});
cell('a pointer identifying nothing is XPOINTER-UNRESOLVED', () => throws(() => engine.resolveText(page, 'nosuch'), 'XPOINTER-UNRESOLVED'));
cell('a malformed pointer is XPOINTER-SYNTAX-ERROR', () => throws(() => engine.resolveText(page, 'element(/1'), 'XPOINTER-SYNTAX-ERROR'));
cell('a document that is not well-formed is refused at load', () => throws(() => engine.load('<a><b></a>'), 'XPointerError'));
cell('a loaded document answers many pointers', () => {
  const h = engine.load(page);
  eq(engine.resolveHandle(h, 'element(/1/1/1)').items[0].name, 'title');
  eq(engine.resolveHandle(h, 'sec').items[0].seq, '/1/2/1/1');
  engine.release(h);
  throws(() => engine.resolveHandle(h, 'sec'), 'XPOINTER-NO-DOCUMENT');
});

// ---- a live tree, searched by place (a tree of plain objects) ----------
function tree(spec, parent = null) {
  const n = { nodeType: 1, localName: spec[0], parentNode: parent, childNodes: [] };
  n.childNodes = spec.slice(1).map((c) => (typeof c === 'string' ? { nodeType: 3, data: c, parentNode: n } : tree(c, n)));
  n.children = n.childNodes.filter((c) => c.nodeType === 1);
  return n;
}
cell('a child sequence finds the live element', () => {
  const doc = { documentElement: tree(['html', ['head'], ['body', ['h2'], ['div', ['p', 'one'], ['p', 'two']]]]) };
  eq(bySequence(doc, '/1/2/2/2').childNodes[0].data, 'two');
  eq(bySequence(doc, '/1/9'), null);
  eq(bySequence(doc, '/2'), null);
});
cell('the live DOM: the page serialized, resolved, found again', () => {
  const doc = { documentElement: tree(['html', ['head', ['title']], ['body', ['h2', ['a']], ['div', ['p', 'one'], ['p', 'two ', ['b', 'bold']]]]]), URL: 'http://127.0.0.1/p' };
  globalThis.XMLSerializer = class { serializeToString() { return page; } };
  const r = engine.resolve(doc, "xpointer(//*[@id='sec']/ancestor::*[2]/*:div[1]/*:p[2])");
  eq(r.nodes[0].childNodes[0].data, 'two ');
  eq(engine.resolve(doc, 'xpointer(//*:b/text())').nodes[0].data, 'bold');
});

// ---- the source-anchored path: name, folded text, ordinal ------------
cell('an element is described by its folded text and its ordinal', () => {
  const src = `<html xmlns="${XHTML}"><body><p>same</p><p> same </p><p>other</p></body></html>`;
  eq(engine.resolveText(src, 'xpointer(//*:p[2])', { text: true }).items, [{ kind: 'element', seq: '/1/1/2', name: 'p', ns: XHTML, text: 'same', ordinal: 1 }]);
});
cell('byText finds that element in a tree another parser built', () => {
  const ps = [{ textContent: 'same' }, { textContent: 'x' }, { textContent: '\n same\t' }, { textContent: 'other' }];
  const doc = { getElementsByTagNameNS: (ns, name) => (ns === XHTML && name === 'p' ? ps : []) };
  eq(byText(doc, { name: 'p', ns: XHTML, text: 'same', ordinal: 1 }), ps[2]);
  eq(byText(doc, { name: 'p', ns: XHTML, text: 'same', ordinal: 2 }), null);
});
cell('the source resolves where the live tree was built otherwise', () => {
  const src = `<html xmlns="${XHTML}"><body><h2><a id="s"/>T</h2><p>one</p><p>two</p></body></html>`;
  const ps = [{ textContent: 'one' }, { textContent: 'two' }];
  const doc = { URL: 'http://127.0.0.1/p', getElementsByTagNameNS: (ns, name) => (name === 'p' ? ps : []) };
  eq(engine.resolveSource(doc, src, "xpointer(//*[@id='s']/ancestor::*[2]/*:p[2])").nodes[0], ps[1]);
});

// ---- the fragment's text directive -------------------------------------
cell('directiveOf: prefix, start, end and suffix', () => {
  eq(directiveOf('http://h/p#xpointer(x):~:text=pre-,a%20b,c,-suf'), { prefix: 'pre', start: 'a b', end: 'c', suffix: 'suf' });
  eq(directiveOf('http://h/p#id:~:text=only'), { prefix: null, start: 'only', end: null, suffix: null });
  eq(directiveOf('http://h/p#id'), null);
});

// ---- the native path's reading of a pointer ----------------------------
cell('parts: escapes and nesting as the crate reads them', () => {
  eq(parts('xmlns(h=u) xpointer(//h:p[.=\'^(x^)\'][f(1)])'), { parts: [{ scheme: 'xmlns', body: 'h=u' }, { scheme: 'xpointer', body: "//h:p[.='(x)'][f(1)]" }] });
  eq(parts('sec'), { shorthand: 'sec' });
});
cell('native: an XPath document.evaluate cannot read is NativeCannot', () => {
  const doc = { evaluate() { throw new Error('The string is not a valid XPath expression.'); } };
  throws(() => native(doc, 'xpointer(//*:p)'), 'NativeCannot');
});

// ---- the htmx extension over htmx 4's request context ------------------
const hook = extension(engine).htmx_after_request;
const element = (attrs = {}) => ({ getAttribute: (n) => attrs[n] ?? null, dispatchEvent(e) { this.events.push(e); }, events: [] });
const ctx = (anchor, src = element()) => ({ sourceElement: src, request: { anchor }, response: { headers: { get: () => 'application/xhtml+xml' } }, text: page });
cell('a scheme-based URL fragment selects, and the anchor is cleared', () => {
  const c = ctx(encodeURIComponent('xpointer(//*:p[2])'));
  eq(hook(c.sourceElement, { ctx: c }), undefined);
  eq(c.text, `<p xmlns="${XHTML}">two <b>bold</b></p>`);
  eq(c.request.anchor, undefined);
});
cell('hx-xpointer selects and leaves the anchor', () => {
  const c = ctx('sec', element({ 'hx-xpointer': 'element(/1/2/2/1)' }));
  hook(c.sourceElement, { ctx: c });
  eq(c.text, `<p xmlns="${XHTML}">one</p>`);
  eq(c.request.anchor, 'sec');
});
cell('a shorthand fragment is htmx\'s own: the text untouched', () => {
  const c = ctx('sec');
  hook(c.sourceElement, { ctx: c });
  eq(c.text, page);
  eq(fragmentPointer('sec'), null);
});
cell('an unresolved pointer cancels the swap and names its class', () => {
  const c = ctx(encodeURIComponent('xpointer(//nomatch)'));
  eq(hook(c.sourceElement, { ctx: c }), false);
  eq(c.text, page);
  eq(c.sourceElement.events[0].type, 'htmx:xpointer:error');
  eq(c.sourceElement.events[0].detail.class, 'XPOINTER-UNRESOLVED');
});
cell('selectFragment reads XML text as it is', () => eq(selectFragment(engine, '<r><x>1</x></r>', 'element(/1/1)'), '<x>1</x>'));

console.log(`xpointer: ${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
