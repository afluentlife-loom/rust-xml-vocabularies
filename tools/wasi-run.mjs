// Run a wasm32-wasip1 binary under node's WASI preview 1, as cargo's target
// runner (cl plan-0219 S1, made the tool of tools/green.sh's wasm tier by cl
// plan-0234): node tools/wasi-run.mjs FILE.wasm [ARGS...]. The host's whole
// file system is preopened at `/', so a test reads its data by the absolute
// path cargo gives it; the environment is passed through.
//
// The module runs in a worker thread with a 512 MB stack: V8 runs wasm
// frames on its own native stack, about 1 MB on the main thread, and the
// parser's descent overflows that ("Maximum call stack size exceeded")
// long before the 64 MiB linear-memory stack .cargo/config.toml gives it. A
// Rust panic on this target aborts with `unreachable' and no message, so the
// trace is kept long enough to name the panicking function.
import { readFile } from 'node:fs/promises';
import { WASI } from 'node:wasi';
import { Worker, isMainThread, workerData } from 'node:worker_threads';
import { argv, env, exit } from 'node:process';
if (isMainThread) {
  const worker = new Worker(new URL(import.meta.url), { workerData: argv.slice(2), env, resourceLimits: { stackSizeMb: 512 } });
  worker.on('error', (e) => { console.error(e); exit(1); });
  worker.on('exit', (code) => exit(code));
} else {
  Error.stackTraceLimit = 200;
  const [file, ...args] = workerData;
  const wasi = new WASI({ version: 'preview1', args: [file, ...args], env, preopens: { '/': '/' }, returnOnExit: true });
  const mod = await WebAssembly.compile(await readFile(file));
  const inst = await WebAssembly.instantiate(mod, wasi.getImportObject());
  exit(wasi.start(inst));
}
