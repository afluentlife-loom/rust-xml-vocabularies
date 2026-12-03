// js/xpointer.mjs — XPointer in a page (cl plan-0709, decision 1208):
// hand-written glue over crates/xpointer/examples/xpointer_page.rs's raw
// exports (no binding generator), as js/xslt-polyfill.mjs is over route A's
// XSLT module.
//
//   const xp = await createXPointer(wasm)        // bytes, a Response, a URL or a Module
//   xp.resolveText(text, pointer, { xhtml })     // against route A's tree of TEXT
//   xp.resolve(document, pointer)                // against a live DOM: its nodes
//   native(document, pointer)                    // the browser's own: getElementById,
//                                                // a walk, document.evaluate (XPath 1.0)
//
// AGAINST A LIVE DOM the document is serialized (XMLSerializer), parsed into
// route A's tree, the pointer resolved there, and each answer found again in
// the live tree by its place: an element by its child sequence from the
// document element (element()'s `/1/3/2'), any other node by its parent's
// and its index among the parent's children. XMLSerializer writes the live
// tree as it is, so the places agree whatever parser built it.
//
// AGAINST THE SOURCE (resolveSource): the pointer means the RESOURCE's
// tree (the XPointer Framework addresses the document's infoset), and a
// page served as text/html from XML text is not built as that tree — the
// HTML parser nests an `<a id="x"/>', so child sequences move (cl plan-0709
// S2: 50 of 63 structural links addressed the quote's element in the live
// HTML tree, 63 of 63 in the source). The pointer is then resolved in route
// A's tree of the source text and each element found in the live tree by
// what the HTML parser keeps: its name, its text (white space folded), and
// how many elements of that name and text come before it.
//
// NATIVE (what the browser already has, for the comparison the plan asks
// for): the shorthand by document.getElementById, element() by walking
// element children, and an xpointer() part by document.evaluate — XPath
// 1.0, with the pointer's xmlns() bindings as its namespace resolver. It
// THROWS NativeCannot where XPath 1.0 cannot read the body (`*:NAME', a
// 2.0+ construct) — the cases that need route A's XPath 3.1.

const enc = new TextEncoder();
const dec = new TextDecoder();

export class XPointerError extends Error {
  constructor(cls, message) {
    super(`${cls}: ${message}`);
    this.name = 'XPointerError';
    this.class = cls;
  }
}

export class NativeCannot extends Error {
  constructor(message) {
    super(message);
    this.name = 'NativeCannot';
  }
}

export async function createXPointer(source) {
  let module = source;
  if (!(module instanceof WebAssembly.Module)) {
    if (typeof source === 'string' || source instanceof URL) source = await fetch(source);
    module = typeof Response !== 'undefined' && source instanceof Response
      ? await WebAssembly.compileStreaming(source)
      : await WebAssembly.compile(source);
  }
  return new XPointerEngine(module);
}

export class XPointerEngine {
  constructor(module) {
    this.module = module;
    let staged = new Uint8Array(0);
    let memory;
    const bytes = (p, n) => new Uint8Array(memory.buffer, p, n);
    const text = (p, n) => dec.decode(bytes(p, n));
    const stage = (b) => { staged = b; return b.length; };
    const imports = {
      // the kernel's host (crates/xdm/src/host.rs), answered as
      // js/xslt-polyfill.mjs answers it: a page has no file system
      xdm_host: {
        read: (p, n) => -(stage(enc.encode(`no file system here: ${text(p, n)}`)) + 1),
        canonical: () => -1,
        var: () => -1,
        take: (into) => { bytes(into, staged.length).set(staged); staged = new Uint8Array(0); },
        now_seconds: () => Math.floor(Date.now() / 1000),
        implicit_timezone: () => -new Date().getTimezoneOffset(),
        elapsed_ms: () => performance.now(),
        panicked: (p, n) => console.error(`xpointer: ${text(p, n)}`),
      },
    };
    // a build linked as tools/green.sh's js tier links it imports std's
    // stdout writers from `env' (--wrap): answered as js/xslt-polyfill.mjs does
    for (const i of WebAssembly.Module.imports(module)) {
      if (i.module === 'env' && i.name.startsWith('__wrap_')) {
        imports.env = imports.env ?? {};
        const all = i.name.endsWith('write_all');
        imports.env[i.name] = (result, _self, p, n) => {
          console.log(text(p, n));
          const v = new DataView(memory.buffer);
          v.setUint32(result, 255, true);
          if (!all) v.setUint32(result + 4, n, true);
        };
      }
    }
    this.instance = new WebAssembly.Instance(module, imports);
    this.x = this.instance.exports;
    memory = this.x.memory;
    this.memory = memory;
    this.handles = new WeakMap(); // live document -> handle
    this.sources = new WeakMap(); // live document -> handle of its source text
  }

  put(s) {
    const b = enc.encode(s);
    const p = this.x.xp_alloc(b.length);
    new Uint8Array(this.memory.buffer, p, b.length).set(b);
    return [p, b.length];
  }

  out() {
    return JSON.parse(dec.decode(new Uint8Array(this.memory.buffer, this.x.xp_out(), this.x.xp_out_len())));
  }

  // TEXT parsed into route A's tree at URL: a handle
  load(text, url = '') {
    const [p, n] = this.put(text);
    const [b, m] = this.put(url);
    const h = this.x.xp_load(p, n, b, m);
    this.x.xp_free(p, n);
    this.x.xp_free(b, m);
    if (h === 0) {
      const e = this.out();
      throw new XPointerError(e.class, e.message);
    }
    return h;
  }

  release(h) { this.x.xp_release(h); }

  // POINTER against the document at handle H: { items, xhtml? } — each
  // element item with its folded text and ordinal when TEXT
  resolveHandle(h, pointer, { xhtml = false, text = false } = {}) {
    const [p, n] = this.put(pointer);
    const ok = this.x.xp_resolve(h, p, n, (xhtml ? 1 : 0) | (text ? 2 : 0));
    this.x.xp_free(p, n);
    const r = this.out();
    if (!ok) throw new XPointerError(r.class, r.message);
    return r;
  }

  // POINTER against route A's tree of TEXT: { items, xhtml? }
  resolveText(text, pointer, opts = {}) {
    const h = this.load(text, opts.url ?? '');
    try {
      return this.resolveHandle(h, pointer, opts);
    } finally {
      this.release(h);
    }
  }

  // DOC's handle: DOC serialized and loaded once (`fresh' reloads)
  handleOf(doc, { fresh = false } = {}) {
    let h = this.handles.get(doc);
    if (h && !fresh) return h;
    if (h) this.release(h);
    h = this.load(new XMLSerializer().serializeToString(doc), doc.URL ?? '');
    this.handles.set(doc, h);
    return h;
  }

  // POINTER against the live DOC: { nodes, items } — NODES the live nodes
  resolve(doc, pointer, opts = {}) {
    const r = this.resolveHandle(this.handleOf(doc, opts), pointer);
    return { nodes: r.items.map((i) => liveNode(doc, i)), items: r.items };
  }

  // POINTER against SOURCE, DOC's source text, its answers found in the
  // live DOC by name, text and ordinal: { nodes, items }
  resolveSource(doc, source, pointer) {
    let h = this.sources.get(doc);
    if (!h) {
      h = this.load(source, doc.URL ?? '');
      this.sources.set(doc, h);
    }
    const r = this.resolveHandle(h, pointer, { text: true });
    return { nodes: r.items.map((i) => (i.kind === 'element' ? byText(doc, i) : liveNode(doc, i))), items: r.items };
  }
}

const fold = (s) => (s ?? '').split(/\s+/).filter(Boolean).join(' ');

// the element ITEM describes (name, text, ordinal) in the live DOC, or null
export function byText(doc, item) {
  let k = 0;
  for (const e of doc.getElementsByTagNameNS(item.ns || null, item.name)) {
    if (fold(e.textContent) === item.text && k++ === item.ordinal) return e;
  }
  return null;
}

// ---- answers found in a live tree --------------------------------------

export function elementChildren(n) {
  return n.children ? [...n.children] : [...n.childNodes].filter((c) => c.nodeType === 1);
}

// the element at SEQ (`/1/3/2') under DOC's document element, or null
export function bySequence(doc, seq) {
  const steps = seq.split('/').filter(Boolean).map(Number);
  if (steps[0] !== 1) return null;
  let n = doc.documentElement;
  for (const k of steps.slice(1)) {
    n = elementChildren(n)[k - 1];
    if (!n) return null;
  }
  return n;
}

// a node's child sequence in a live tree (an element), as the module writes it
export function sequenceOf(el) {
  const steps = [];
  for (let n = el; n.parentNode && n.parentNode.nodeType === 1; n = n.parentNode) {
    steps.unshift(elementChildren(n.parentNode).indexOf(n) + 1);
  }
  return '/' + [1, ...steps].join('/');
}

function liveNode(doc, item) {
  if (item.kind === 'atomic' || item.kind === 'function') return item.value ?? null;
  if (item.kind === 'element') return bySequence(doc, item.seq);
  if (item.kind === 'document') return doc;
  const parent = item.parent ? bySequence(doc, item.parent) : null;
  if (!parent) return null;
  if (item.kind === 'attribute') return parent.getAttributeNodeNS(item.ns || null, item.name);
  return parent.childNodes[item.index - 1] ?? null;
}

// ---- the pointer's parts, for the native path --------------------------
// The XPointer Framework's grammar as the crate reads it (crates/xpointer/
// src/parser.rs): a shorthand NCName, or SchemeName(SchemeData) parts with
// nested parentheses and ^-escapes. Only what the native path needs: it
// leaves every judgement of validity to the module.

export function parts(pointer) {
  const s = pointer.replace(/^[ \t\n\r]+/, '');
  if (!s.includes('(')) return { shorthand: s };
  const out = [];
  let i = 0;
  while (i < s.length) {
    const m = /^[^\s()^]+/.exec(s.slice(i));
    if (!m || s[i + m[0].length] !== '(') throw new NativeCannot(`not a scheme-based pointer: ${pointer}`);
    let j = i + m[0].length + 1, depth = 1, body = '';
    for (; j < s.length; j++) {
      const c = s[j];
      if (c === '^') { body += s[++j]; continue; }
      if (c === '(') depth++;
      if (c === ')' && --depth === 0) break;
      body += c;
    }
    out.push({ scheme: m[0], body });
    i = j + 1;
    while (/[ \t\n\r]/.test(s[i] ?? '')) i++;
  }
  return { parts: out };
}

const XHTML = 'http://www.w3.org/1999/xhtml';
const XML_NS = 'http://www.w3.org/XML/1998/namespace';

function byId(doc, id) {
  return doc.getElementById(id)
    ?? doc.evaluate(`//*[@xml:id='${id}']`, doc, (p) => (p === 'xml' ? XML_NS : null), 9, null).singleNodeValue;
}

// POINTER resolved by what DOC's browser has: { nodes, how }
export function native(doc, pointer) {
  const p = parts(pointer);
  if (p.shorthand !== undefined) {
    const e = byId(doc, p.shorthand);
    if (!e) throw new XPointerError('XPOINTER-UNRESOLVED', `shorthand pointer ${p.shorthand} identifies nothing`);
    return { nodes: [e], how: 'getElementById' };
  }
  const ns = {};
  for (const part of p.parts) {
    if (part.scheme === 'xmlns') {
      const [prefix, uri] = part.body.split('=').map((x) => x.trim());
      ns[prefix] = uri;
    } else if (part.scheme === 'element') {
      const [anchor, ...steps] = part.body.trim().split('/');
      let n = anchor === '' ? null : byId(doc, anchor);
      let rest = steps.map(Number);
      if (anchor === '') { if (rest[0] === 1) { n = doc.documentElement; rest = rest.slice(1); } }
      for (const k of rest) n = n && elementChildren(n)[k - 1];
      if (n) return { nodes: [n], how: 'element walk' };
    } else if (part.scheme === 'xpointer') {
      let r;
      try {
        r = doc.evaluate(part.body, doc, (pre) => ns[pre] ?? (pre === 'xml' ? XML_NS : null), 7, null);
      } catch (e) {
        throw new NativeCannot(`document.evaluate cannot read ${part.body}: ${e.message}`);
      }
      const nodes = [];
      for (let i = 0; i < r.snapshotLength; i++) nodes.push(r.snapshotItem(i));
      if (nodes.length) return { nodes, how: 'document.evaluate' };
    }
  }
  throw new XPointerError('XPOINTER-UNRESOLVED', 'no pointer part identified any subresource');
}

export { XHTML };
