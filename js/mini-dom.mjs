// A minimal DOM for node (cl plan-0635): what the polyfill's glue and the
// cells call, nothing more — node has no DOM, and no DOM package is
// installed (none approved). NOT a browser DOM: no HTML parser (a text/html
// parse is refused), no events, no scripts, no CSS selectors beyond a tag
// name; XMLSerializer writes namespace declarations where a name needs one.
// Its figures are never compared with a browser's. DOMParser parses XML
// with route A's own reader (the engine's `parse'), building the tree from
// its columns.

import { buildFromColumns } from './xslt-polyfill.mjs';

const XMLNS = 'http://www.w3.org/2000/xmlns/';
const XML = 'http://www.w3.org/XML/1998/namespace';
const XHTML = 'http://www.w3.org/1999/xhtml';

class Node {
  constructor(doc, type) {
    this.ownerDocument = doc;
    this.nodeType = type;
    this.parentNode = null;
    this.childNodes = [];
  }
  get firstChild() { return this.childNodes[0] ?? null; }
  get lastChild() { return this.childNodes[this.childNodes.length - 1] ?? null; }
  get nextSibling() { const p = this.parentNode; if (!p) return null; return p.childNodes[p.childNodes.indexOf(this) + 1] ?? null; }
  get previousSibling() { const p = this.parentNode; if (!p) return null; return p.childNodes[p.childNodes.indexOf(this) - 1] ?? null; }
  appendChild(c) { return this.insertBefore(c, null); }
  insertBefore(c, ref) {
    if (c.nodeType === 11) { for (const k of [...c.childNodes]) this.insertBefore(k, ref); return c; }
    if (c.parentNode) c.parentNode.removeChild(c);
    if (this.nodeType === 9 && (c.nodeType === 3 || (c.nodeType === 1 && this.documentElement))) throw new Error('HierarchyRequestError');
    const at = ref ? this.childNodes.indexOf(ref) : this.childNodes.length;
    this.childNodes.splice(at < 0 ? this.childNodes.length : at, 0, c);
    c.parentNode = this;
    c.adopt(this.nodeType === 9 ? this : this.ownerDocument);
    return c;
  }
  removeChild(c) { const i = this.childNodes.indexOf(c); if (i >= 0) this.childNodes.splice(i, 1); c.parentNode = null; return c; }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
  adopt(doc) { this.ownerDocument = doc; for (const c of this.childNodes) c.adopt(doc); }
  get textContent() {
    if (this.nodeType === 3 || this.nodeType === 8 || this.nodeType === 7) return this.data;
    return this.childNodes.map((c) => (c.nodeType === 8 || c.nodeType === 7 ? '' : c.textContent)).join('');
  }
  set textContent(v) { this.childNodes = []; if (v) this.appendChild(this.doc().createTextNode(String(v))); }
  get nodeValue() { return this.nodeType === 3 || this.nodeType === 8 || this.nodeType === 7 ? this.data : null; }
  doc() { return this.nodeType === 9 ? this : this.ownerDocument; }
  *elements() { for (const c of this.childNodes) if (c.nodeType === 1) { yield c; yield* c.elements(); } }
  getElementsByTagName(n) { return [...this.elements()].filter((e) => n === '*' || e.tagName === n || e.localName === n); }
  getElementsByTagNameNS(ns, n) { return [...this.elements()].filter((e) => (ns === '*' || e.namespaceURI === ns) && (n === '*' || e.localName === n)); }
  querySelector(sel) { return this.getElementsByTagName(sel.trim())[0] ?? null; }
  querySelectorAll(sel) { return this.getElementsByTagName(sel.trim()); }
  lookupNamespaceURI(prefix) {
    for (let e = this.nodeType === 9 ? this.documentElement : this; e && e.nodeType === 1; e = e.parentNode) {
      if ((e.prefix ?? null) === (prefix ?? null) && e.namespaceURI) return e.namespaceURI;
      for (const a of e.attributes) {
        if (a.namespaceURI === XMLNS && ((prefix == null && a.localName === 'xmlns') || a.localName === prefix && a.prefix === 'xmlns')) return a.value || null;
      }
    }
    return null;
  }
  cloneNode(deep) {
    const d = this.doc();
    let c;
    switch (this.nodeType) {
      case 1: c = d.createElementNS(this.namespaceURI, this.tagName); for (const a of this.attributes) c.setAttributeNS(a.namespaceURI, a.name, a.value); break;
      case 3: c = d.createTextNode(this.data); break;
      case 8: c = d.createComment(this.data); break;
      case 7: c = d.createProcessingInstruction(this.target, this.data); break;
      case 11: c = d.createDocumentFragment(); break;
      default: throw new Error('cloneNode: not here');
    }
    if (deep) for (const k of this.childNodes) c.appendChild(k.cloneNode(true));
    return c;
  }
}

class Attr {
  constructor(ns, qname, value) {
    const i = qname.indexOf(':');
    this.namespaceURI = ns ?? null;
    this.prefix = i < 0 ? null : qname.slice(0, i);
    this.localName = i < 0 ? qname : qname.slice(i + 1);
    this.name = qname;
    this.value = String(value);
  }
}

class Element extends Node {
  constructor(doc, ns, qname) {
    super(doc, 1);
    const i = qname.indexOf(':');
    this.namespaceURI = ns ?? null;
    this.prefix = i < 0 ? null : qname.slice(0, i);
    this.localName = i < 0 ? qname : qname.slice(i + 1);
    this.tagName = qname;
    this.attributes = [];
  }
  get nodeName() { return this.tagName; }
  setAttributeNS(ns, qname, value) {
    const a = new Attr(ns, qname, value);
    const i = this.attributes.findIndex((b) => b.namespaceURI === a.namespaceURI && b.localName === a.localName);
    if (i >= 0) this.attributes[i] = a; else this.attributes.push(a);
  }
  setAttribute(n, v) { this.setAttributeNS(null, n, v); }
  getAttributeNS(ns, local) { const a = this.attributes.find((b) => b.namespaceURI === (ns ?? null) && b.localName === local); return a ? a.value : null; }
  getAttribute(n) { const a = this.attributes.find((b) => b.name === n); return a ? a.value : null; }
  hasAttribute(n) { return this.getAttribute(n) !== null; }
  get id() { return this.getAttribute('id') ?? ''; }
}

class CharacterData extends Node {
  constructor(doc, type, data) { super(doc, type); this.data = String(data); }
}

class PI extends CharacterData {
  constructor(doc, target, data) { super(doc, 7, data); this.target = target; }
  get nodeName() { return this.target; }
}

class Fragment extends Node {
  constructor(doc) { super(doc, 11); }
}

export class Document extends Node {
  constructor(contentType = 'application/xml', url = '') {
    super(null, 9);
    this.contentType = contentType;
    this.URL = this.documentURI = url;
    this.implementation = {
      createDocument: (ns, qname) => { const d = new Document('application/xml'); if (qname) d.appendChild(d.createElementNS(ns, qname)); return d; },
      createHTMLDocument: (title = '') => htmlDocument(title),
    };
  }
  get documentElement() { return this.childNodes.find((c) => c.nodeType === 1) ?? null; }
  get body() { return this.documentElement?.getElementsByTagName('body')[0] ?? null; }
  createElementNS(ns, qname) { return new Element(this, ns, qname); }
  createElement(n) { return new Element(this, this.contentType === 'text/html' ? XHTML : null, this.contentType === 'text/html' ? n.toLowerCase() : n); }
  createTextNode(t) { return new CharacterData(this, 3, t); }
  createComment(t) { return new CharacterData(this, 8, t); }
  createProcessingInstruction(t, d) { return new PI(this, t, d); }
  createDocumentFragment() { return new Fragment(this); }
  importNode(n, deep) { const c = n.cloneNode(deep); c.adopt(this); return c; }
  adoptNode(n) { n.remove(); n.adopt(this); return n; }
}

export function htmlDocument(title = '') {
  const d = new Document('text/html', 'about:blank');
  const html = d.createElementNS(XHTML, 'html');
  const head = d.createElementNS(XHTML, 'head');
  const t = d.createElementNS(XHTML, 'title');
  t.textContent = title;
  head.appendChild(t);
  html.appendChild(head);
  html.appendChild(d.createElementNS(XHTML, 'body'));
  d.appendChild(html);
  return d;
}

const esc = (s, attr) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(attr ? /"/g : /$^/, '&quot;');

export class XMLSerializer {
  serializeToString(node) {
    const out = [];
    const walk = (n, scope) => {
      switch (n.nodeType) {
        case 9: case 11: for (const c of n.childNodes) walk(c, scope); return;
        case 3: out.push(esc(n.data, false)); return;
        case 8: out.push(`<!--${n.data}-->`); return;
        case 7: out.push(`<?${n.target}${n.data ? ' ' + n.data : ''}?>`); return;
        case 1: {
          const s = new Map(scope);
          const decls = [];
          const need = (prefix, ns) => {
            const p = prefix ?? '';
            if (p === 'xml' || p === 'xmlns') return;
            if ((s.get(p) ?? null) !== (ns ?? null)) { s.set(p, ns ?? null); decls.push(p ? ` xmlns:${p}="${esc(ns ?? '', true)}"` : ` xmlns="${esc(ns ?? '', true)}"`); }
          };
          for (const a of n.attributes) if (a.namespaceURI === XMLNS) s.set(a.prefix === 'xmlns' ? a.localName : '', a.value || null);
          need(n.prefix, n.namespaceURI);
          for (const a of n.attributes) if (a.namespaceURI && a.namespaceURI !== XMLNS && a.namespaceURI !== XML) need(a.prefix, a.namespaceURI);
          const attrs = n.attributes.map((a) => ` ${a.name}="${esc(a.value, true)}"`).join('');
          out.push(`<${n.tagName}${attrs}${decls.join('')}`);
          if (!n.childNodes.length) { out.push('/>'); return; }
          out.push('>');
          for (const c of n.childNodes) walk(c, s);
          out.push(`</${n.tagName}>`);
          return;
        }
      }
    };
    // a node is written as a document of its own would be: no default in scope
    walk(node, new Map([['', null]]));
    return out.join('');
  }
}

/** DOMParser over ENGINE's reader. */
export function makeDOMParser(engine) {
  return class DOMParser {
    parseFromString(text, type) {
      if (type === 'text/html') throw new Error('mini-dom: no HTML parser');
      const d = new Document(type || 'application/xml', globalThis.location?.href ?? '');
      try {
        buildFromColumns(d, engine.parse(text, d.URL), d);
      } catch (e) {
        const err = new Document('application/xml');
        const p = err.createElementNS('http://www.mozilla.org/newlayout/xml/parsererror.xml', 'parsererror');
        p.textContent = e.message;
        err.appendChild(p);
        return err;
      }
      return d;
    }
  };
}

/** GLOBAL given a page-like document and the DOM's constructors over ENGINE. */
export function installMiniDOM(engine, global = globalThis, url = 'http://127.0.0.1/') {
  const doc = htmlDocument('');
  doc.URL = doc.documentURI = url;
  global.document = doc;
  global.XMLSerializer = XMLSerializer;
  global.DOMParser = makeDOMParser(engine);
  global.location = global.location ?? { href: url, origin: new URL(url).origin };
  if (typeof global.DOMException === 'undefined') global.DOMException = class extends Error {};
  return doc;
}
