// js/htmx-xpointer.mjs — an htmx extension: address a fragment of a fetched
// document by XPointer (XPath 3.1 inside xpointer()) instead of a CSS
// selector (cl plan-0709, David's suggestion with decision 1208).
//
//   <script src="htmx.min.js"></script>                       (htmx 4)
//   <script type="module">
//     import { registerXPointerExtension } from '/js/htmx-xpointer.mjs';
//     await registerXPointerExtension(htmx, '/wasm/xpointer_page.wasm');
//   </script>
//   <button hx-get="/spec.xml#xpointer(//*[@id='x']/ancestor::*[2]/*:p[3])"
//           hx-target="#here">…</button>
//   <button hx-get="/spec.xml" hx-xpointer="element(sec-intro/2)" …>…</button>
//
// Written to htmx 4's extension API (its Extension Authoring Guide:
// htmx.registerExtension, event hooks named for the events with `_' for
// `:'): the htmx:after:request hook sees the response's text after it is
// read and before the swap parses it, so the extension REPLACES that text
// by the XHTML serialization (XSLT and XQuery Serialization 3.1 §7) of the
// node(s) the pointer addresses in the document — hx-select's CSS selector,
// when there is one too, then narrows what the extension left. The
// pointer: the element's `hx-xpointer' (inherited, as htmx reads its own
// attributes), else the request URL's fragment when it is scheme-based
// (htmx 4 keeps it apart as the request's anchor, which it would otherwise
// scroll to by id after the swap). A shorthand fragment (#id) stays
// htmx's own.
//
// A pointer that identifies nothing, or is malformed, swaps nothing: the
// hook cancels the request's remaining steps and an htmx:xpointer:error
// event carries the error's class (XPOINTER-UNRESOLVED or
// XPOINTER-SYNTAX-ERROR) and message.

import { createXPointer } from './xpointer.mjs';

export const NAME = 'hx-xpointer';

// the scheme-based pointer a URL fragment carries, or null
export function fragmentPointer(anchor) {
  if (!anchor) return null;
  let f;
  try { f = decodeURIComponent(anchor); } catch { f = anchor; }
  return /^\s*[^\s()]+\(/.test(f) ? f : null;
}

// TEXT (a document's, of CONTENT-TYPE) with POINTER resolved in route A's
// tree: the addressed nodes' XHTML serialization. An HTML document is read
// by the page's DOMParser and serialized as XML first, where there is one.
export function selectFragment(engine, text, pointer, contentType = '') {
  if (/html/.test(contentType) && !/xhtml|xml/.test(contentType) && typeof DOMParser !== 'undefined') {
    text = new XMLSerializer().serializeToString(new DOMParser().parseFromString(text, 'text/html'));
  }
  const r = engine.resolveText(text, pointer, { xhtml: true });
  return r.xhtml;
}

export function extension(engine) {
  let api;
  return {
    init(internal) { api = internal; },
    htmx_after_request(elt, detail) {
      const ctx = detail.ctx;
      const source = ctx.sourceElement ?? elt;
      const attribute = api?.attributeValue(source, 'hx-xpointer') ?? source.getAttribute?.('hx-xpointer');
      const pointer = attribute || fragmentPointer(ctx.request?.anchor);
      if (!pointer) return;
      try {
        ctx.text = selectFragment(engine, ctx.text ?? '', pointer, ctx.response?.headers?.get?.('content-type') ?? '');
        if (!attribute) ctx.request.anchor = undefined;
      } catch (e) {
        const error = { class: e.class ?? e.name, message: e.message, pointer };
        if (api?.triggerHtmxEvent) api.triggerHtmxEvent(source, 'htmx:xpointer:error', error);
        else source.dispatchEvent(new CustomEvent('htmx:xpointer:error', { bubbles: true, detail: error }));
        return false;
      }
    },
  };
}

export async function registerXPointerExtension(htmx, wasm) {
  const engine = await createXPointer(wasm);
  htmx.registerExtension(NAME, extension(engine));
  return engine;
}
