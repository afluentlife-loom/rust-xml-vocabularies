// An XSLT polyfill over route A (cl plan-0635; decisions 1056, 1104): the
// run-time XSLT compiler built for wasm32-unknown-unknown
// (crates/xpath-ir/examples/xslt_polyfill.rs) behind a JavaScript API shaped
// like the browsers' XSLTProcessor, and an xml-stylesheet processor. Written
// by hand over the module's raw imports and exports, as tools/js-run.mjs is —
// no binding generator, no package.
//
// TEXT IN, AS BLINK AND WEBKIT HAND LIBXSLT TEXT: the source and stylesheet
// nodes serialized (cl plan-0619 s1-surface.txt, part 3), compiled and run under
// route A's browser profile (cl plan-0628). THE RESULT COMES BACK AS COLUMNS
// (the browser embassy): the module lays the result tree out in its own
// memory as the CL engine's piece document does — one record per node in
// document order, kind / parent / name / content slice — and this glue reads
// those arrays in place through typed-array views, decoding the strings once,
// and builds the DOM with createElementNS and createTextNode, no text
// re-parsed. The html method's result is handed to the page's HTML parser as
// text instead (its fix-ups — implied head and body, tbody — are the
// parser's, and Blink and WebKit re-parse html text too).
//
// LOADS: xsl:import, xsl:include and document() go through ONE synchronous
// host callback, `loader(kind, url)' — kind 'module' or 'document', or
// 'entity', an external entity or DTD subset one of them names, by its
// absolute URL (cl plan-0699; until then refused, DocBook's modules with it) —
// answering a Uint8Array, or null (or a throw) to refuse. In a page the
// default loader is a same-origin synchronous request; elsewhere there is
// none. A refused document() gives no node (XSLT 1.0 §12.1's recovery, as
// libxslt's and route A's browser profile); a refused module fails the
// compile. Transforms through the XSLTProcessor API load NO document() by
// default (Firefox's mDisableLoads; WPT xml/xslt/document-function); an
// xml-stylesheet document's transform loads same-origin documents.
//
// A TRAP (V8's stack exhausted below the module's own recursion bound, an
// out-of-bounds access) leaves the instance unusable: the engine discards it
// and instantiates afresh from the compiled module at its next call.
//
// THE RECURSION BOUND (cl plan-0692, decision 1191): the kernel's
// PAGE_RECURSION, 350, unless the host sets its own — except in a WORKER,
// whose V8 stack is about half a page's main thread's (about 490 KB against
// 960 KB in Chrome 158: cl plan-0635 s2-depth.txt, where an xsl:function
// trapped at 221 levels in a worker), so there the engine takes
// WORKER_RECURSION, 175, a fifth under that door's answer.

const enc = new TextEncoder();
const dec = new TextDecoder();
const XMLNS = 'http://www.w3.org/2000/xmlns/';
const XHTML = 'http://www.w3.org/1999/xhtml';
const XSLT_NS = 'http://www.w3.org/1999/XSL/Transform';

const LOAD_KINDS = { 1: 'module', 2: 'document', 3: 'entity' };
const WANT_TEXT = 1, WANT_COLUMNS = 2, ALLOW_DOCUMENT_LOADS = 4, WANT_SECONDARY = 8;
/** The kernel's page bound (xdm::host::PAGE_RECURSION), and the one a worker takes. */
export const PAGE_RECURSION = 350, WORKER_RECURSION = 175;

/** Is SCOPE a worker's global (dedicated, shared or service): the platform's WorkerGlobalScope, not a guess? */
export function workerScope(scope = globalThis) {
  return typeof WorkerGlobalScope !== 'undefined' && scope instanceof WorkerGlobalScope;
}
const K_ELEMENT = 1, K_ATTRIBUTE = 2, K_TEXT = 3, K_PI = 7, K_COMMENT = 8, K_NAMESPACE = 13, K_RAW = 14;

/** A route A error: its code (an XSLT / XPath error code) and message. */
export class XSLTError extends Error {
  constructor(code, message) {
    super(`${code} ${message}`);
    this.name = 'XSLTError';
    this.code = code;
    this.detail = message;
  }
}

/** The page's default loader: a same-origin synchronous request, its body's bytes. */
export function sameOriginLoader(kind, url) {
  if (typeof XMLHttpRequest === 'undefined' || typeof location === 'undefined') return null;
  let u;
  try { u = new URL(url, location.href); } catch { return null; }
  if (u.origin !== location.origin) return null;
  const x = new XMLHttpRequest();
  x.open('GET', u.href, false);
  // a synchronous request in a window can only answer text: one byte per char
  x.overrideMimeType('text/plain; charset=x-user-defined');
  try { x.send(); } catch { return null; }
  if (x.status < 200 || x.status > 299) return null;
  const s = x.responseText;
  const b = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i) & 0xff;
  return b;
}

/**
 * The engine: route A's module instantiated, its calls wrapped.
 * SOURCE a WebAssembly.Module, or bytes / a Response / a URL to compile.
 * OPTIONS.loader the host's loader (default: same-origin in a page, none elsewhere).
 * OPTIONS.recursionBound the host's recursion bound (default: WORKER_RECURSION in a worker, the kernel's elsewhere).
 */
export async function createEngine(source, options = {}) {
  let module = source;
  if (!(module instanceof WebAssembly.Module)) {
    if (typeof source === 'string' || source instanceof URL) source = await fetch(source);
    module = (typeof Response !== 'undefined' && source instanceof Response)
      ? await WebAssembly.compileStreaming(source)
      : await WebAssembly.compile(source);
  }
  return new Engine(module, options);
}

export class Engine {
  constructor(module, options = {}) {
    this.module = module;
    this.loader = options.loader ?? (typeof window !== 'undefined' || typeof WorkerGlobalScope !== 'undefined' ? sameOriginLoader : null);
    // the host's bound, or a worker's, or -1: the kernel's
    this.bound = options.recursionBound ?? (workerScope() ? WORKER_RECURSION : -1);
    // linear memory never shrinks: after a call that left the instance's
    // memory above this ceiling the instance is dropped (its memory freed
    // when no view holds it) and the next call instantiates afresh — a
    // 100,000-element result had grown it from 18 to 250 MB (cl plan-0635)
    this.memoryCeiling = options.memoryCeiling ?? 64 << 20;
    this.instances = 0;
    this.sheets = new Map(); // stylesheet text + base -> handle, in this instance
    this.instance = null;
  }

  // the instance, made at first use and after a trap
  live() {
    if (this.instance) return this.instance;
    let staged = new Uint8Array(0);
    const stage = (b) => { staged = b; return b.length; };
    const refuse = (why) => -(stage(enc.encode(why)) + 1);
    const self = this;
    let memory;
    const bytes = (p, n) => new Uint8Array(memory.buffer, p, n);
    const text = (p, n) => dec.decode(bytes(p, n));
    const take = (into) => { bytes(into, staged.length).set(staged); staged = new Uint8Array(0); };
    const imports = {
      xdm_host: {
        // a page has no file system: the kernel's own resolver refuses
        read: (p, n) => refuse(`no file system here: ${text(p, n)}`),
        canonical: () => -1,
        var: () => -1,
        take,
        now_seconds: () => Math.floor(Date.now() / 1000),
        implicit_timezone: () => -new Date().getTimezoneOffset(),
        elapsed_ms: () => performance.now(),
        panicked: (p, n) => console.error(`xslt-polyfill: ${text(p, n)}`),
      },
      xslt_polyfill: {
        load(kind, p, n) {
          const url = text(p, n);
          const k = LOAD_KINDS[kind] ?? 'document';
          if (k === 'document' && !self.documentLoads) return refuse(`document() loads are off: ${url}`);
          if (!self.loader) return refuse(`no loader: ${url}`);
          let b;
          try { b = self.loader(k, url); } catch (e) { return refuse(String(e && e.message || e)); }
          if (!b) return refuse(`refused: ${url}`);
          return stage(b instanceof Uint8Array ? b : new Uint8Array(b));
        },
        load_take: take,
      },
    };
    // a build linked as tools/green.sh's js tier links it imports std's
    // stdout writers from `env' (--wrap): answered Ok as tools/js-run.mjs
    // answers them, the bytes to the console; the release build has none
    for (const i of WebAssembly.Module.imports(this.module)) {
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
    const inst = new WebAssembly.Instance(this.module, imports);
    memory = inst.exports.memory;
    this.instance = inst;
    this.exports = inst.exports;
    this.memory = memory;
    this.sheets = new Map();
    this.instances++;
    if (this.bound !== -1) this.exports.pf_set_recursion_bound(this.bound);
    return inst;
  }

  // CALL run on the live instance; a trap discards it
  guard(call) {
    this.live();
    try {
      return call(this.exports);
    } catch (e) {
      if (e instanceof WebAssembly.RuntimeError || e instanceof RangeError) {
        this.instance = null;
        const err = new XSLTError('TRAP', `${e.name}: ${e.message}`);
        err.trap = e;
        throw err;
      }
      throw e;
    }
  }

  // S written into the module's memory: [pointer, length] (freed by the caller)
  put(x, s) {
    const b = enc.encode(s);
    const p = x.pf_alloc(b.length);
    new Uint8Array(this.memory.buffer, p, b.length).set(b);
    return [p, b.length];
  }

  out(x, which) {
    return [x.pf_out(which), x.pf_out_len(which)];
  }

  outText(x, which) {
    const [p, n] = this.out(x, which);
    return n ? dec.decode(new Uint8Array(this.memory.buffer, p, n)) : '';
  }

  error(x) {
    const t = this.outText(x, 0);
    const tab = t.indexOf('\t');
    return new XSLTError(t.slice(0, tab), t.slice(tab + 1));
  }

  /** The instance dropped if its memory is above the ceiling (after the caller has read the views). */
  shed() {
    if (this.instance && this.memory.buffer.byteLength > this.memoryCeiling) { this.instance = null; this.shedCount = (this.shedCount ?? 0) + 1; }
  }

  /** The page's recursion bound: N calls deep, 0 none (the stack alone), -1 the kernel's. */
  setRecursionBound(n) {
    this.bound = n;
    if (this.instance) this.exports.pf_set_recursion_bound(n);
  }

  /** TEXT compiled at BASE: a handle, cached per text and base in this instance. */
  compile(text, base) {
    return this.guard((x) => {
      const key = `${base}\u0000${text}`;
      const have = this.sheets.get(key);
      if (have) return have;
      const [p, n] = this.put(x, text);
      const [b, m] = this.put(x, base);
      const h = x.pf_compile(p, n, b, m);
      x.pf_free(p, n); x.pf_free(b, m);
      if (!h) throw this.error(x);
      this.sheets.set(key, h);
      return h;
    });
  }

  /**
   * The stylesheet SHEET ({text, base}) run over SOURCE (text, or null) at BASE
   * with PARAMS (a Map of name to string). OPTS: text, columns (what to read
   * back), documentLoads, secondary (xsl:result-document's results read back),
   * onResultComplete (cl plan-0730: called with {href, method, chars} for each
   * secondary result read back, in the order the run closed them, then for
   * the principal, href '' — after the run, which hands them over whole: a
   * completion is never before its result's last character, and nothing told
   * is taken back).
   * The result: {method, encoding, mediaType, text?, columns?, secondary?} — the columns VIEWS onto the module's memory, valid until the
   * engine's next call (copy them to keep them).
   */
  transform(sheet, source, base, params = new Map(), opts = {}) {
    const flags = (opts.text ? WANT_TEXT : 0) | (opts.columns !== false ? WANT_COLUMNS : 0) | (opts.documentLoads ? ALLOW_DOCUMENT_LOADS : 0) | (opts.secondary ? WANT_SECONDARY : 0);
    const h = this.compile(sheet.text, sheet.base);
    return this.guard((x) => {
      let q = '';
      for (const [k, v] of params) q += `${k}\u0000${v}\u0000`;
      const [p, n] = source == null ? [0, 0] : this.put(x, source);
      const [b, m] = this.put(x, base ?? '');
      const [qp, qn] = this.put(x, q);
      this.documentLoads = !!opts.documentLoads;
      let ok;
      try {
        ok = x.pf_transform(h, p, n, b, m, qp, qn, flags);
      } finally {
        this.documentLoads = false;
        if (n) x.pf_free(p, n);
        x.pf_free(b, m); x.pf_free(qp, qn);
      }
      if (!ok) throw this.error(x);
      if (this.memory.buffer.byteLength > this.memoryCeiling) queueMicrotask(() => this.shed());
      const r = { method: this.outText(x, 2), encoding: this.outText(x, 3), mediaType: this.outText(x, 4), methodByDefault: this.outText(x, 12) === '1' };
      // one trailing newline stripped, as Blink's and WebKit's glue strips it
      if (flags & WANT_TEXT) r.text = this.outText(x, 1).replace(/\n$/, '');
      if (flags & WANT_COLUMNS) r.columns = this.columns(x);
      if (flags & WANT_SECONDARY) {
        // cl plan-0690: xsl:result-document's results, `href NUL method NUL text NUL' each
        const parts = this.outText(x, 13).split('\0');
        r.secondary = [];
        for (let i = 0; i + 2 < parts.length; i += 3) r.secondary.push({ href: parts[i], method: parts[i + 1], text: parts[i + 2] });
      }
      if (opts.onResultComplete) {
        for (const { href, method, text } of r.secondary ?? []) opts.onResultComplete({ href, method, chars: text.length });
        opts.onResultComplete({ href: '', method: r.method, chars: r.text?.length ?? null });
      }
      return r;
    });
  }

  /** TEXT parsed at BASE by the kernel's reader, as columns (views, as transform's). */
  parse(text, base = '') {
    return this.guard((x) => {
      const [p, n] = this.put(x, text);
      const [b, m] = this.put(x, base);
      const ok = x.pf_parse(p, n, b, m);
      x.pf_free(p, n); x.pf_free(b, m);
      if (!ok) throw this.error(x);
      return this.columns(x);
    });
  }

  // the columns, viewed in place: typed arrays over the module's memory
  columns(x) {
    const buf = this.memory.buffer;
    const view = (which, T) => { const [p, n] = this.out(x, which); return new T(buf, p, n / T.BYTES_PER_ELEMENT); };
    return {
      kinds: view(5, Uint8Array),
      parents: view(6, Int32Array),
      names: view(7, Int32Array),
      offs: view(8, Int32Array),
      lens: view(9, Int32Array),
      strings: view(10, Uint8Array),
      nameTable: view(11, Int32Array),
    };
  }
}

/** COLUMNS copied out of the module's memory into ONE ArrayBuffer (transferable). */
export function packColumns(c) {
  const parts = [c.kinds, c.parents, c.names, c.offs, c.lens, c.strings, c.nameTable];
  let size = 14 * 4;
  const at = parts.map((a) => { size = (size + 3) & ~3; const o = size; size += a.byteLength; return o; });
  const buf = new ArrayBuffer((size + 3) & ~3);
  const h = new Int32Array(buf, 0, 14);
  parts.forEach((a, i) => {
    h[i] = at[i];
    h[7 + i] = a.byteLength;
    new Uint8Array(buf, at[i], a.byteLength).set(new Uint8Array(a.buffer, a.byteOffset, a.byteLength));
  });
  return buf;
}

/** The columns packed by packColumns, viewed in place. */
export function unpackColumns(buf) {
  const h = new Int32Array(buf, 0, 14);
  const T = [Uint8Array, Int32Array, Int32Array, Int32Array, Int32Array, Uint8Array, Int32Array];
  const v = T.map((C, i) => new C(buf, h[i], h[7 + i] / C.BYTES_PER_ELEMENT));
  return { kinds: v[0], parents: v[1], names: v[2], offs: v[3], lens: v[4], strings: v[5], nameTable: v[6] };
}

/**
 * THE DOM FROM THE COLUMNS (build (a)): each record a node made by DOC's
 * factory methods and appended under its parent record, top-level records
 * under TARGET (a Document, a DocumentFragment or an Element). OPTS.contextNS
 * the namespace an unprefixed element in no namespace takes when no element
 * above it in the result set a default (Blink's fragment parse in the owner
 * document's context: XHTML in an HTML document). Raw (d-o-e) text is parsed
 * by OPTS.parseRaw(text, parentNode) when given, else written as text.
 * Answers the number of records.
 */
export function buildFromColumns(doc, cols, target, opts = {}) {
  const { kinds, parents, names, offs, lens, strings, nameTable } = cols;
  const all = dec.decode(strings);
  const str = (o, l) => (o < 0 ? null : all.substring(o, o + l));
  const nameCache = [];
  const nameOf = (id) => {
    let q = nameCache[id];
    if (!q) {
      const t = id * 6;
      const prefix = str(nameTable[t], nameTable[t + 1]);
      const local = str(nameTable[t + 2], nameTable[t + 3]);
      const ns = str(nameTable[t + 4], nameTable[t + 5]);
      q = nameCache[id] = { prefix, local, ns: ns === '' ? null : ns, qname: prefix ? `${prefix}:${local}` : local };
    }
    return q;
  };
  const contextNS = opts.contextNS ?? null;
  const n = kinds.length;
  const nodes = new Array(n);
  const defaulted = new Uint8Array(n); // an element at or above set a default namespace
  for (let i = 0; i < n; i++) {
    const p = parents[i];
    const parent = p < 0 ? target : nodes[p];
    switch (kinds[i]) {
      case K_ELEMENT: {
        const q = nameOf(names[i]);
        let ns = q.ns;
        const above = p >= 0 && defaulted[p];
        if (!q.prefix) {
          if (ns !== null) defaulted[i] = 1;
          else if (!above) ns = contextNS;
        }
        if (above) defaulted[i] = 1;
        const el = doc.createElementNS(ns, q.qname);
        parent.appendChild(el);
        nodes[i] = el;
        break;
      }
      case K_ATTRIBUTE: {
        const q = nameOf(names[i]);
        parent.setAttributeNS(q.ns, q.qname, str(offs[i], lens[i]));
        break;
      }
      case K_NAMESPACE: {
        const prefix = nameOf(names[i]).local;
        const uri = str(offs[i], lens[i]);
        // a declaration the element's own name already makes is implied
        if (opts.declarations !== false && !(prefix === '' && uri === parent.namespaceURI)) {
          try { parent.setAttributeNS(XMLNS, prefix ? `xmlns:${prefix}` : 'xmlns', uri); } catch { /* the DOM refused it */ }
        }
        break;
      }
      case K_TEXT:
        parent.appendChild(doc.createTextNode(str(offs[i], lens[i])));
        break;
      case K_RAW:
        if (opts.parseRaw) opts.parseRaw(str(offs[i], lens[i]), parent);
        else parent.appendChild(doc.createTextNode(str(offs[i], lens[i])));
        break;
      case K_COMMENT:
        parent.appendChild(doc.createComment(str(offs[i], lens[i])));
        break;
      case K_PI:
        parent.appendChild(doc.createProcessingInstruction(nameOf(names[i]).local, str(offs[i], lens[i])));
        break;
    }
  }
  return n;
}

// the stylesheet's or source's text and URL, from a node (Blink serializes it)
function nodeText(node) {
  if (typeof node === 'string') return node;
  return new XMLSerializer().serializeToString(node);
}

function nodeURL(node) {
  const d = node.nodeType === 9 ? node : node.ownerDocument;
  return (d && (d.URL || d.documentURI)) || (typeof location !== 'undefined' ? location.href : '');
}

// the media type a result is parsed as, by its output method (Blink's ResultMIMEType)
function mimeOf(method) {
  return method === 'html' ? 'text/html' : method === 'text' ? 'text/plain' : 'application/xml';
}

/**
 * The XSLTProcessor class over ENGINE. OPTIONS.build: 'columns' (the
 * default: build (a), the html method by its parser) or 'text' (every result
 * through DOMParser, build (b)). OPTIONS.documentLoads (false).
 */
export function makeXSLTProcessor(engine, options = {}) {
  const build = options.build ?? 'columns';
  return class XSLTProcessor {
    #sheet = null;
    #params = new Map();

    importStylesheet(node) {
      if (!node || (node.nodeType !== 9 && node.nodeType !== 1)) throw new TypeError('importStylesheet: a Document or an Element');
      this.#sheet = { text: nodeText(node), base: nodeURL(node) };
    }

    #run(source, want) {
      if (!this.#sheet) throw new DOMException('no stylesheet imported', 'InvalidStateError');
      try {
        return engine.transform(this.#sheet, nodeText(source), nodeURL(source), this.#params, { ...want, documentLoads: !!options.documentLoads });
      } catch (e) {
        if (options.onError) options.onError(e);
        else console.error(`XSLTProcessor: ${e.message}`);
        return null;
      }
    }

    transformToFragment(source, output) {
      const r = this.#run(source, { text: true, columns: build === 'columns' });
      if (!r) return null;
      return resultFragment(r, output, build);
    }

    transformToDocument(source) {
      const r = this.#run(source, { text: true, columns: build === 'columns' });
      if (!r) return null;
      return resultDocument(r, build);
    }

    setParameter(_ns, name, value) { this.#params.set(String(name), String(value)); }
    getParameter(_ns, name) { const v = this.#params.get(String(name)); return v === undefined ? null : v; }
    removeParameter(_ns, name) { this.#params.delete(String(name)); }
    clearParameters() { this.#params.clear(); }
    reset() { this.#sheet = null; this.#params.clear(); }
  };
}

// raw (d-o-e) text parsed in place, as the browsers' re-parse of libxslt's text makes it
function rawParser(doc, html) {
  return (text, parent) => {
    if (html && doc.createRange) {
      const r = doc.createRange();
      r.selectNodeContents(parent);
      parent.appendChild(r.createContextualFragment(text));
      return;
    }
    const p = new DOMParser().parseFromString(`<r>${text}</r>`, 'application/xml');
    if (p.getElementsByTagName('parsererror').length) { parent.appendChild(doc.createTextNode(text)); return; }
    for (const c of Array.from(p.documentElement.childNodes)) parent.appendChild(doc.importNode(c, true));
  };
}

/**
 * A result R as a DocumentFragment of OUTPUT (transformToFragment's answer),
 * parsed as Blink parses libxslt's text: as html when the method is html, or
 * when OUTPUT is an html document and no xsl:output declared a method; text
 * as a text node; else as XML in no context (no default namespace) — which
 * build (a) makes from the columns.
 */
export function resultFragment(r, output, build = 'columns') {
  const frag = output.createDocumentFragment();
  if (r.method === 'text') {
    frag.appendChild(output.createTextNode(r.text));
    return frag;
  }
  const htmlOwner = output.contentType === 'text/html';
  if (r.method === 'html' || (htmlOwner && r.methodByDefault)) {
    if (output.createRange) {
      const range = output.createRange();
      range.selectNodeContents(output.body || output.documentElement);
      frag.appendChild(range.createContextualFragment(r.text));
      return frag;
    }
  }
  if (build === 'text') {
    const p = new DOMParser().parseFromString(`<polyfill-root>${r.text.replace(/^<\?xml[^>]*\?>/, '')}</polyfill-root>`, 'application/xml');
    for (const c of Array.from(p.documentElement.childNodes)) frag.appendChild(output.importNode(c, true));
    return frag;
  }
  buildFromColumns(output, r.columns, frag, { parseRaw: rawParser(output, false) });
  return frag;
}

/** A result R as a new Document (transformToDocument's answer). */
export function resultDocument(r, build = 'columns') {
  if (r.method === 'text') {
    const d = document.implementation.createHTMLDocument('');
    const pre = d.createElementNS(XHTML, 'pre');
    pre.textContent = r.text;
    d.body.appendChild(pre);
    return d;
  }
  if (r.method === 'html' || build === 'text') {
    return new DOMParser().parseFromString(r.text, mimeOf(r.method));
  }
  // built detached, then connected: a document with no browsing context
  // marks a script element already started as it is inserted (HTML's
  // `prepare the script element'), so a result's scripts never run
  const d = document.implementation.createDocument(null, null, null);
  const frag = d.createDocumentFragment();
  buildFromColumns(d, r.columns, frag, { parseRaw: rawParser(d, false) });
  d.appendChild(frag);
  return d;
}

/**
 * An `<?xml-stylesheet type="text/xsl" href=…?>` in XMLTEXT's prolog: its
 * href, or null. (XSLT 1.0 §2.7 and the xml-stylesheet PI's pseudo-attributes.)
 */
export function xmlStylesheetHref(xmlText) {
  const prolog = xmlText.split(/<[A-Za-z_]/)[0];
  for (const m of prolog.matchAll(/<\?xml-stylesheet\s+([^?]*)\?>/g)) {
    const attrs = {};
    for (const a of m[1].matchAll(/([A-Za-z-]+)\s*=\s*("([^"]*)"|'([^']*)')/g)) attrs[a[1]] = a[3] ?? a[4];
    const type = (attrs.type || '').trim().toLowerCase();
    if (['text/xsl', 'text/xml', 'application/xml', 'application/xslt+xml'].includes(type) && attrs.href && attrs.alternate !== 'yes') return attrs.href;
  }
  return null;
}

/**
 * An xml-stylesheet document processed: XMLTEXT at URL, its stylesheet loaded
 * through the engine's loader (an `#id' href: the element in this document
 * with that id or xml:id, serialized by PARSE's DOM). The result {method,
 * mime, text, columns} — a page commits it as its document — or null when
 * the document names no XSLT stylesheet.
 */
export function processXmlStylesheet(engine, xmlText, url, opts = {}) {
  const href = xmlStylesheetHref(xmlText);
  if (!href) return null;
  const sheetURL = new URL(href, url).href;
  let sheet;
  if (href.startsWith('#')) {
    const id = href.slice(1);
    const d = (opts.parse ?? ((t) => new DOMParser().parseFromString(t, 'application/xml')))(xmlText);
    const all = d.getElementsByTagName('*');
    let el = null;
    for (let i = 0; i < all.length && !el; i++) {
      const e = all[i];
      if (e.getAttribute('id') === id || e.getAttributeNS('http://www.w3.org/XML/1998/namespace', 'id') === id) el = e;
    }
    if (!el) throw new XSLTError('XTSE0165', `no element with id ${id} in ${url}`);
    sheet = { text: el === d.documentElement ? xmlText : new XMLSerializer().serializeToString(el), base: url };
  } else {
    const b = engine.loader ? engine.loader('module', sheetURL) : null;
    if (!b) throw new XSLTError('XTSE0165', `the stylesheet ${sheetURL} could not be loaded`);
    sheet = { text: dec.decode(b), base: sheetURL };
  }
  const r = engine.transform(sheet, xmlText, url, opts.params ?? new Map(), { text: true, columns: opts.columns !== false, documentLoads: opts.documentLoads ?? true });
  r.mime = mimeOf(r.method);
  return r;
}

/**
 * The polyfill installed on GLOBAL (a window or worker scope) when it has no
 * XSLTProcessor of its own (or always, OPTIONS.force): the engine compiled
 * from WASM. Answers the engine.
 */
export async function install(wasm, options = {}, global = globalThis) {
  const engine = await createEngine(wasm, options);
  if (options.force || typeof global.XSLTProcessor === 'undefined') {
    global.XSLTProcessor = makeXSLTProcessor(engine, options);
    global.XSLTProcessor.polyfill = true;
  }
  return engine;
}

export { XSLT_NS, XHTML };

// PAGE TARGETS (cl plan-0690): an xsl:result-document whose href is `#ID'
// names the page element with that id, its result written into it — as
// Saxon-JS addresses page elements by id (decision 1182). The operation is
// the fragment's own query, `#ID' (replace the content), `#ID?append',
// `#ID?prepend': route A, as any processor, refuses an output method it does
// not implement (XTSE0020), so it cannot be a method QName here, while an
// href passes through every processor untouched. The result's method says
// how its text becomes nodes: html parsed in the target's context, text as
// one text node, xml (or xhtml) parsed as XML and imported. XSLT 3.0's
// XTDE1490 forbids two results at one URI in a transform, so a stylesheet
// appending to one target more than once makes each href its own:
// `#ID?append&ANYTHING' (the part after `&' is the stylesheet's, ignored).

/** HREF (`#id', `#id?append', `#id?prepend', each optionally `&anything') as {id, op}, or null when it names no page target. */
export function pageTarget(href) {
  const m = /^#([^?]+)(?:\?(replace|append|prepend)(?:&.*)?)?$/.exec(href);
  return m ? { id: decodeURIComponent(m[1]), op: m[2] ?? 'replace' } : null;
}

/**
 * SECONDARY (Engine.transform's) written into DOC's targets: [{href, id, op, written}] — written false for an absent id or a non-page href.
 * ONCOMPLETE (cl plan-0730), when given, is called with {href, method, chars, target: {id, op}} as each result's page target has been written.
 */
export function writeTargets(doc, secondary, onComplete) {
  const report = [];
  for (const { href, method, text } of secondary) {
    const t = pageTarget(href);
    const el = t && doc.getElementById(t.id);
    if (!el) { report.push({ href, written: false }); continue; }
    let nodes;
    if (method === 'text') nodes = doc.createTextNode(text);
    else if (method === 'xml' || method === 'xhtml') {
      const parsed = new DOMParser().parseFromString(`<wrap>${text}</wrap>`, 'application/xml');
      nodes = doc.createDocumentFragment();
      for (const c of [...parsed.documentElement.childNodes]) nodes.append(doc.importNode(c, true));
    } else {
      const range = doc.createRange();
      range.selectNodeContents(el);
      nodes = range.createContextualFragment(text);
    }
    if (t.op === 'replace') el.replaceChildren(nodes);
    else if (t.op === 'prepend') el.prepend(nodes);
    else el.append(nodes);
    report.push({ href, id: t.id, op: t.op, written: true });
    if (onComplete) onComplete({ href, method, chars: text.length, target: { id: t.id, op: t.op } });
  }
  return report;
}
