// Run a wasm32-unknown-unknown binary in node as a page would run the
// kernel, as cargo's target runner (cl plan-0559, decision 916; the tier
// `tools/green.sh js'): node tools/js-run.mjs FILE.wasm. Written by hand
// over the module's raw imports and exports — no binding generator.
//
// It answers two import modules. `xdm_host' is the kernel's host
// (crates/xdm/src/host.rs, the JavaScript host): the resolver reads the
// file system, the clock is Date and performance.now in UTC, the
// environment is node's; a string or bytes answered are STAGED here and
// copied into the module's memory by `take'; a panic's message is printed
// before the abort that follows it. `env.__wrap_*' are std's four
// stdout writers (<Stdout as Write>::write and ::write_all, <StdoutLock as
// Write>::write and ::write_all), which tools/green.sh's js tier links with
// `--wrap' and `--allow-undefined': on this target std's stdout discards,
// so libtest's own report reaches node only through them. Each answers Ok
// as std writes it on wasm32 — the u32 255 at the result, the length after
// it for `write' — and the tier counts only a binary whose libtest report
// says `test result', so a layout std changes reads RED, never green.
//
// The binary's `main' runs on node's MAIN thread with its DEFAULT stack
// (no worker, no --stack-size): what a page's main thread has. A Rust
// panic on this target aborts (`unreachable'); the trap is reported with
// its frames and the run exits 101, as a failing libtest binary does.
import { readFileSync, realpathSync, writeSync } from 'node:fs';
import { argv, env, exit } from 'node:process';
import { performance } from 'node:perf_hooks';

Error.stackTraceLimit = 60;
const file = argv[2];
const mod = new WebAssembly.Module(readFileSync(file));
let memory;
const bytes = (p, n) => new Uint8Array(memory.buffer, p, n);
const text = (p, n) => new TextDecoder().decode(bytes(p, n));
let staged = new Uint8Array(0);
const stage = (b) => { staged = b; return b.length; };
const refuse = (why) => -(stage(new TextEncoder().encode(why)) + 1);

const xdm_host = {
  read(p, n) {
    try { return stage(readFileSync(text(p, n))); } catch (e) { return refuse(e.message); }
  },
  canonical(p, n) {
    try { return stage(new TextEncoder().encode(realpathSync(text(p, n)))); } catch { return -1; }
  },
  var(p, n) {
    const v = env[text(p, n)];
    return v === undefined ? -1 : stage(new TextEncoder().encode(v));
  },
  take(into) { bytes(into, staged.length).set(staged); staged = new Uint8Array(0); },
  now_seconds() { return Math.floor(Date.now() / 1000); },
  implicit_timezone() { return 0; },
  elapsed_ms() { return performance.now(); },
  panicked(p, n) { writeSync(1, `\njs-run: ${text(p, n)}\n`); },
};

const wrapped = {};
for (const i of WebAssembly.Module.imports(mod)) {
  if (i.module === 'env' && i.name.startsWith('__wrap_')) {
    const all = i.name.endsWith('write_all');
    wrapped[i.name] = (result, _self, p, n) => {
      writeSync(1, bytes(p, n));
      const v = new DataView(memory.buffer);
      v.setUint32(result, 255, true);
      if (!all) v.setUint32(result + 4, n, true);
    };
  } else if (!(i.module === 'xdm_host' && i.name in xdm_host)) {
    writeSync(2, `js-run: ${file}: an import this host does not answer: ${i.module}.${i.name}\n`);
    exit(101);
  }
}
const inst = new WebAssembly.Instance(mod, { xdm_host, env: wrapped });
memory = inst.exports.memory;
let rc;
try {
  rc = inst.exports.main(0, 0);
} catch (e) {
  const frames = (e.stack || '').split('\n').slice(1, 40).map((s) => s.trim().replace(/ \(wasm:.*$/, ''));
  writeSync(1, `\njs-run: TRAPPED ${e.name}: ${e.message}\n${frames.join('\n')}\n`);
  exit(101);
}
exit(rc);
