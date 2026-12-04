// Streaming over route A in a service worker (cl plan-0690, decision 1182).
// Route A reads a document whole and writes a result whole; this glue makes a
// stream of it for one shape of stylesheet, BURST: the document element's
// children (the RECORDS) are cut out of the incoming text at depth 1 by a
// small tokenizer, and each batch of them, wrapped in the document element's
// own start and end tags, is transformed alone, its result's middle written to
// the response at once. It is right only for a RECORD-LOCAL stylesheet: the
// document's result is the frame the empty document element gives with every
// record's result in order in its middle, and a record's result reads nothing
// outside the record (no position() or last() across records, no
// accumulator, no preceding or following sibling, no key over the document).
// That is what a server's manifest declares (cl plan-0690 H3); this glue checks
// only what it can see — every batch framed as the first one was — and fails
// the stream otherwise, never writing a wrong page silently.
//
// Secondary results (xsl:result-document href="#id", js/xslt-polyfill.mjs's
// page targets) ride in the same response as <template data-xslt-target>
// blocks, each followed by a script that moves the finished templates into
// their targets and removes itself: a service worker has no page DOM, and the
// page's own parser builds the templates as the bytes arrive.
import { XSLTError } from './xslt-polyfill.mjs';

/** The document element's children cut out of text fed in pieces, at depth 1. */
export class RecordSplitter {
  constructor() {
    this.buf = '';
    this.i = 0; // the scan's position in buf
    this.depth = 0;
    this.rootStart = null; // the document element's start tag, as written
    this.rootName = null;
    this.from = -1; // where the records not yet taken begin in buf
    this.cut = -1; // the last record boundary in buf
    this.cuts = []; // every record boundary in buf not yet taken, in order
    this.ended = false;
  }

  /** TEXT appended and scanned as far as it is complete. */
  feed(text) {
    this.buf += text;
    if (this.ended) return; // what follows the document element is not a record
    const b = this.buf;
    for (;;) {
      const j = b.indexOf('<', this.i);
      if (j < 0) { this.i = b.length; return; }
      let k;
      if (b.startsWith('<!--', j)) {
        k = b.indexOf('-->', j + 4); if (k < 0) break; this.i = k + 3; continue;
      }
      if (b.startsWith('<![CDATA[', j)) {
        k = b.indexOf(']]>', j + 9); if (k < 0) break; this.i = k + 3; continue;
      }
      if (b.length < j + 9 && ('<![CDATA['.startsWith(b.slice(j)) || '<!--'.startsWith(b.slice(j)))) break;
      if (b.startsWith('<?', j)) {
        k = b.indexOf('?>', j + 2); if (k < 0) break; this.i = k + 2; continue;
      }
      if (b.startsWith('<!', j)) { // a document type declaration, its internal subset skipped
        const open = b.indexOf('[', j), close = b.indexOf('>', j);
        if (close < 0) break;
        if (open >= 0 && open < close) { k = b.indexOf(']', open); if (k < 0) break; k = b.indexOf('>', k); if (k < 0) break; } else k = close;
        this.i = k + 1; continue;
      }
      if (b.startsWith('</', j)) {
        k = b.indexOf('>', j + 2); if (k < 0) break;
        this.depth--;
        if (this.depth === 1) this.cuts.push(this.cut = k + 1);
        else if (this.depth === 0) { this.cuts.push(this.cut = j); this.ended = true; this.i = k + 1; return; }
        this.i = k + 1; continue;
      }
      // a start tag: its end, outside attribute values
      let q = null;
      k = -1;
      for (let x = j + 1; x < b.length; x++) {
        const c = b.charCodeAt(x);
        if (q !== null) { if (c === q) q = null; } else if (c === 34 || c === 39) q = c; else if (c === 62) { k = x; break; }
      }
      if (k < 0) break;
      const empty = b.charCodeAt(k - 1) === 47;
      if (this.depth === 0) {
        this.rootStart = empty ? b.slice(j, k - 1) + '>' : b.slice(j, k + 1);
        this.rootName = /^<([^\s/>]+)/.exec(this.rootStart)[1];
        this.from = this.cut = k + 1;
        this.depth = 1;
        if (empty) { this.depth = 0; this.ended = true; this.i = k + 1; return; }
      } else if (!empty) this.depth++;
      else if (this.depth === 1) this.cuts.push(this.cut = k + 1);
      this.i = k + 1;
    }
    this.i = Math.max(this.i, 0);
  }

  /** How many characters of whole records wait to be taken. */
  pending() { return this.from < 0 ? 0 : this.cut - this.from; }

  /** Whole records not yet taken, as many as fit in LIMIT characters (at least one), the text between them kept; the buffer trimmed. */
  take(limit = Infinity) {
    if (this.from < 0 || !this.cuts.length) return '';
    let n = 0;
    while (n + 1 < this.cuts.length && this.cuts[n + 1] - this.from <= limit) n++;
    const at = this.cuts[n];
    const s = this.buf.slice(this.from, at);
    this.buf = this.buf.slice(at);
    this.i -= at;
    this.cuts = this.cuts.slice(n + 1).map((c) => c - at);
    this.cut -= at;
    this.from = 0;
    return s;
  }

  /** A document made of RECORDS: the document element's own tags around them. */
  wrap(records) { return `${this.rootStart}${records}</${this.rootName}>`; }
}

/** The page side of the targets: defines __xsltTargets() once, before any block. */
export const TARGETS_BOOT = '<script>window.__xsltTargets=()=>{for(const t of document.querySelectorAll("template[data-xslt-target]")){'
  + 'const m=/^#([^?]+)(?:\\?(replace|append|prepend)(?:&.*)?)?$/.exec(t.dataset.xsltTarget);const el=m&&document.getElementById(decodeURIComponent(m[1]));'
  + 'if(el){const op=m[2]||"replace";if(op==="replace")el.replaceChildren(t.content);else if(op==="prepend")el.prepend(t.content);else el.append(t.content);}'
  + 'else console.warn("xslt target not found: "+t.dataset.xsltTarget);t.remove();}};document.currentScript.remove();</script>';

const escText = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
const escAttr = (s) => escText(s).replace(/"/g, '&quot;');

/** SECONDARY results (Engine.transform's) as template blocks and the script that places them; '' when none names a page target. */
export function targetsMarkup(secondary) {
  const blocks = (secondary ?? []).filter((r) => r.href.startsWith('#'))
    .map((r) => `<template data-xslt-target="${escAttr(r.href)}">${r.method === 'text' ? escText(r.text) : r.text}</template>`);
  return blocks.length ? `${blocks.join('')}<script>__xsltTargets();document.currentScript.remove();</script>` : '';
}

/** The frame two results share: [prefix, suffix], cut at markup boundaries. */
export function frame(a, b) {
  let p = 0;
  const n = Math.min(a.length, b.length);
  while (p < n && a.charCodeAt(p) === b.charCodeAt(p)) p++;
  p = a.lastIndexOf('>', p - 1) + 1;
  let s = 0;
  while (s < a.length - p && s < b.length - p && a.charCodeAt(a.length - 1 - s) === b.charCodeAt(b.length - 1 - s)) s++;
  const at = a.indexOf('<', a.length - s);
  s = at < 0 ? 0 : a.length - at;
  return [a.slice(0, p), a.slice(a.length - s)];
}

/**
 * A TransformStream transformer (text in, text out) running SHEET over the
 * document as it arrives, BURST: batches of records, the first FIRST
 * characters long and each next twice the last up to MAX. END(stats) is the
 * text written last (the caller's). TARGETS writes the secondary results as
 * template blocks (TARGETS_BOOT first). Throws XSLTError BURST when a batch's
 * result is not framed as the first batch's — a stylesheet that is not
 * record-local.
 *
 * What the reader is told (cl plan-0730): the text, in order, never taken
 * back — a BURST error after some batches leaves them given. ONCOMPLETE,
 * when given, is called with {href, method, chars, batch} for each
 * secondary result once its template block has been enqueued, and with
 * {href: '', method, chars} for the principal — chars every character
 * enqueued for the page — once its last (the frame's suffix) are, before
 * END's text. PROGRESS, when given, is called
 * after each batch and once at the end with {input, output, transforms,
 * final}: the characters read and enqueued so far, each only growing.
 * Neither costs anything when absent.
 */
export function burst(engine, sheet, base, { end = () => '', first = 16384, max = 1 << 20, targets = true, onComplete = null, progress = null } = {}) {
  const sp = new RecordSplitter();
  let threshold = first;
  let prefix = null, suffix = null;
  const stats = { mode: 'burst', transforms: 0, ms: 0, records: 0, firstAt: null, memory: 0, peakMemory: 0 };
  let input = 0, output = 0, method = null;
  const give = (ctl, text) => { output += text.length; ctl.enqueue(text); };
  const tell = (final = false) => { if (progress) progress({ input, output, transforms: stats.transforms, final }); };
  const run = (records) => {
    const t0 = performance.now();
    const r = engine.transform(sheet, sp.wrap(records), base, new Map(), { text: true, columns: false, secondary: targets || !!onComplete });
    stats.ms += performance.now() - t0;
    stats.transforms++;
    stats.memory = engine.memory.buffer.byteLength;
    stats.peakMemory = Math.max(stats.peakMemory, stats.memory);
    return r;
  };
  const emit = (ctl, records) => {
    const r = run(records);
    if (prefix === null) {
      const empty = run('');
      [prefix, suffix] = frame(empty.text, r.text);
      if (prefix + suffix !== empty.text) throw new XSLTError('BURST', 'the empty document\'s result is not a frame: the stylesheet is not record-local');
      if (targets) give(ctl, TARGETS_BOOT);
      give(ctl, prefix);
      stats.firstAt = performance.now();
      method = r.method;
    } else if (!r.text.startsWith(prefix) || !r.text.endsWith(suffix) || r.text.length < prefix.length + suffix.length) {
      throw new XSLTError('BURST', 'a batch\'s result is not framed as the first batch\'s: the stylesheet is not record-local');
    }
    give(ctl, r.text.slice(prefix.length, r.text.length - suffix.length));
    if (targets) give(ctl, targetsMarkup(r.secondary));
    if (onComplete) for (const { href, method: m, text } of r.secondary ?? []) onComplete({ href, method: m, chars: text.length, batch: stats.transforms });
    tell();
  };
  return {
    transform(chunk, ctl) {
      input += chunk.length;
      sp.feed(chunk);
      while (sp.pending() >= threshold) {
        emit(ctl, sp.take(threshold));
        threshold = Math.min(max, threshold * 2);
      }
    },
    flush(ctl) {
      if (!sp.ended) throw new XSLTError('BURST', 'the document ended before its document element did');
      for (let rest = sp.take(threshold); ; rest = sp.take(threshold)) {
        if (rest.length || prefix === null) emit(ctl, rest);
        if (!sp.pending()) break;
        threshold = Math.min(max, threshold * 2);
      }
      give(ctl, suffix);
      if (onComplete) onComplete({ href: '', method, chars: output });
      tell(true);
      ctl.enqueue(end(stats));
    },
  };
}
