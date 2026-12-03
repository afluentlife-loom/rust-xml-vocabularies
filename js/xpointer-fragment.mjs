// js/xpointer-fragment.mjs — a fragment identifier by XPointer (cl
// plan-0709, decision 1208): a page that loads this module, given
// url#xpointer(…) or #element(…) (with xmlns() parts as needed), scrolls to
// and outlines the addressed node(s). A shorthand (#id) is the browser's own.
//
//   <script data-xpointer-wasm="/wasm/xpointer_page.wasm">import("/js/xpointer-fragment.mjs")</script>
//
// (a classic script importing the module: Chrome 158 does not run a
// parser-inserted type="module" script in a document its XML parser built,
// an XHTML page served as application/xhtml+xml — cl plan-0709 S2.)
//
// ONE URL CAN CARRY BOTH LAYERS: #xpointer(…):~:text=… — the browser takes
// the text directive (URL Fragment Text Directives) out of location.hash and
// highlights its text itself; this module reads what is left. The two fail
// differently (cl plan-0708 R2, decision 1218): a structural pointer whose
// page changed shape SILENTLY addresses some other node, a text directive
// whose text changed VISIBLY highlights nothing. So when the page knows the
// quote the link is about, it says which layer failed: STRUCTURE MOVED (the
// addressed node does not hold the quote the page holds elsewhere), LANDED,
// UNVERIFIED (the quote is nowhere: the structure cannot be checked by it),
// TEXT NOT FOUND (the page's text
// does not), TEXT NOT AT A WORD BOUNDARY (the page glues a word to it, so
// the browser draws nothing), TEXT ELSEWHERE (the quote's words first occur
// outside the addressed node, where the browser highlights them), or both
// landed. The quote is the directive's own (its start,
// and its end when it has one): Chrome 158 strips the directive from
// location but keeps it in the navigation's timing entry; `?expect=QUOTE'
// overrides it.
//
// The addressed elements get the class `xpointer-target' (an outline);
// the report is window.xpointerReport and a `xpointer' event on document.

import { createXPointer, native, NativeCannot } from './xpointer.mjs';

const fold = (s) => (s ?? '').replace(/[\s ]+/g, ' ').trim().toLowerCase();
const holds = (text, d) => [d.start, d.end].filter(Boolean).every((q) => fold(text).includes(fold(q)));

// the text directive of URL (its first), as { prefix, start, end, suffix }
// (absent parts null), or null
export function directiveOf(url) {
  const at = (url ?? '').indexOf(':~:');
  if (at < 0) return null;
  const m = /(?:^|&)text=([^&]*)/.exec(url.slice(at + 3));
  if (!m) return null;
  const parts = m[1].split(',').map((p) => decodeURIComponent(p));
  let prefix = null, suffix = null;
  if (parts.length > 1 && parts[0].endsWith('-')) prefix = parts.shift().slice(0, -1);
  if (parts.length > 1 && parts[parts.length - 1].startsWith('-')) suffix = parts.pop().slice(1);
  return { prefix, start: parts[0], end: parts[1] ?? null, suffix };
}

// where DIRECTIVE's text first occurs in DOC's body, its prefix and suffix
// around it (folded, case ignored, as the browser matches): { node, bounded
// } — NODE the text node its start is in, BOUNDED whether it begins and
// ends at word boundaries, without which the browser draws nothing (cl
// plan-0708 F3, the :mid-word rows) — or null. Where Chrome draws it, which
// on a page whose words repeat is not always the cited place (cl plan-0709
// S2: 8 of 63).
export function firstOccurrence(doc, d) {
  const walker = doc.createTreeWalker(doc.body ?? doc.documentElement, 4 /* SHOW_TEXT */);
  let text = '', last = ' ';
  const map = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    for (const ch of n.data) {
      const c = /\s/.test(ch) ? ' ' : ch.toLowerCase();
      if (c === ' ' && last === ' ') continue;
      text += c; map.push(n); last = c;
    }
  }
  const f = (s) => fold(s ?? '');
  const word = (i) => i >= 0 && i < text.length && /[\p{L}\p{N}]/u.test(text[i]);
  for (const p of d.prefix ? [`${f(d.prefix)} `, f(d.prefix)] : ['']) {
    for (const x of d.suffix ? [` ${f(d.suffix)}`, f(d.suffix)] : ['']) {
      const at = text.indexOf(p + f(d.start) + x);
      if (at < 0) continue;
      const s0 = at + p.length;
      let e0 = s0 + f(d.start).length;
      if (d.end) {
        const ae = text.indexOf(f(d.end), e0);
        if (ae < 0) continue;
        e0 = ae + f(d.end).length;
      }
      return { node: map[s0], bounded: !word(s0 - 1) && !word(e0) };
    }
  }
  return null;
}

// EXPECT: the link's text directive (directiveOf), or none
export async function applyFragment({ doc = document, hash = location.hash, expect, wasm, prefer = 'auto' } = {}) {
  const t0 = performance.now();
  const pointer = decodeURIComponent(hash.replace(/^#/, ''));
  const report = { pointer, structural: 'NO POINTER', text: null, how: null, nodes: 0, ms: {} };
  if (!pointer || !pointer.includes('(')) return finish(doc, report, expect);
  let found;
  try {
    // an XML-parsed page is its source's tree; an HTML-parsed one whose
    // source is XML is resolved in the source (xpointer.mjs, resolveSource)
    const xml = doc.contentType !== 'text/html';
    let source = null;
    if (!xml) {
      const text = await (await fetch(doc.URL.split('#')[0])).text();
      source = /^\s*(<\?xml|<!--|<html[^>]*xmlns=)/.test(text) ? text : null;
    }
    if (prefer !== 'wasm' && (xml || !source)) {
      try {
        found = native(doc, pointer);
      } catch (e) {
        if (!(e instanceof NativeCannot)) throw e;
        report.native = e.message;
      }
    }
    if (!found) {
      const t1 = performance.now();
      const engine = await createXPointer(wasm);
      const t2 = performance.now();
      const r = source ? engine.resolveSource(doc, source, pointer) : engine.resolve(doc, pointer);
      report.against = source ? 'source' : 'live';
      const t3 = performance.now();
      report.ms.compile = t2 - t1;
      report.ms.resolve = t3 - t2; // serialize, parse, evaluate, map back
      found = { nodes: r.nodes, how: source ? 'wasm (source)' : 'wasm' };
    }
  } catch (e) {
    report.structural = 'UNRESOLVED';
    report.error = e.class ?? e.name;
    report.message = e.message;
    return finish(doc, report, expect);
  }
  report.how = found.how;
  const els = found.nodes.map((n) => (n && n.nodeType === 1 ? n : n?.parentElement ?? n?.ownerElement)).filter(Boolean);
  report.nodes = els.length;
  report.seq = els.map((e) => seqOf(e));
  for (const e of els) e.classList.add('xpointer-target');
  // TEXT ELSEWHERE: the directive's text first occurs outside the addressed
  // element, so the browser highlights another place than the cited one
  const first = expect ? firstOccurrence(doc, expect) : null;
  report.textInTarget = first ? els.some((e) => e.contains(first.node)) : null;
  report.textBounded = first ? first.bounded : null;
  // the browser has scrolled to the text: where that is inside the
  // addressed element, scrolling again would take a tall element's quote
  // off the screen; elsewhere, the element is the place to show
  const browserScrolled = report.textInTarget && report.textBounded;
  report.scrolled = browserScrolled ? 'by the browser, to the text' : 'to the element';
  if (els[0] && !browserScrolled) els[0].scrollIntoView({ block: 'center' });
  report.structural = 'LANDED';
  // the quote checks the structure only where the page still holds it:
  // a quote nowhere on the page is the text's failure, not the structure's
  if (expect && !els.some((e) => holds(e.textContent, expect))) {
    report.structural = holds(doc.documentElement.textContent, expect) ? 'STRUCTURE MOVED' : 'LANDED, UNVERIFIED';
  }
  report.ms.total = performance.now() - t0;
  return finish(doc, report, expect);
}

function seqOf(el) {
  const steps = [];
  for (let n = el; n.parentElement; n = n.parentElement) steps.unshift([...n.parentElement.children].indexOf(n) + 1);
  return '/' + [1, ...steps].join('/');
}

function finish(doc, report, expect) {
  if (expect) {
    report.text = !holds(doc.documentElement.textContent, expect) ? 'TEXT NOT FOUND'
      : report.textBounded === false ? 'TEXT NOT AT A WORD BOUNDARY'
      : report.textInTarget === false ? 'TEXT ELSEWHERE' : 'TEXT FOUND';
  }
  if (typeof window !== 'undefined') window.xpointerReport = report;
  doc.dispatchEvent(new CustomEvent('xpointer', { detail: report }));
  return report;
}

// run as the page's own script: the outline's style, then the fragment
const me = typeof document !== 'undefined' && document.querySelector('script[data-xpointer-wasm]');
if (me) {
  const style = document.createElementNS('http://www.w3.org/1999/xhtml', 'style');
  style.textContent = '.xpointer-target { outline: 4px solid rgb(0, 255, 0) !important; outline-offset: 2px; }';
  document.documentElement.firstElementChild?.appendChild(style);
  const given = new URLSearchParams(location.search).get('expect');
  const expect = given ? { start: given } : directiveOf(performance.getEntriesByType('navigation')[0]?.name) ?? undefined;
  const go = () => applyFragment({ wasm: me.dataset.xpointerWasm, expect, prefer: me.dataset.xpointerPrefer ?? 'auto' });
  addEventListener('hashchange', go);
  go();
}
