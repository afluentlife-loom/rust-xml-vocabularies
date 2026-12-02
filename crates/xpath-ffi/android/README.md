# xpath-ffi.aar — XPath 3.1 for Kotlin (Android, and the JVM)

The port's xpath-ffi (an XPath 3.1 parser reading the cl engine's IR, over
the port's evaluator) as an Android library: `libxpath_ffi.so` for four
ABIs and `uniffi.xpath_ffi`, the Kotlin binding uniffi generates for it
(cl plan-0213, packaged by cl plan-0221).

| ABI | rustup target | page alignment |
|---|---|---|
| arm64-v8a | aarch64-linux-android | 16 KB |
| armeabi-v7a | armv7-linux-androideabi | 4 KB |
| x86 | i686-linux-android | 4 KB |
| x86_64 | x86_64-linux-android | 16 KB |

Minimum API 24. Each `.so` needs only the system's libc, libm and libdl.

## Building

From the port's root: `crates/xpath-ffi/android/build.sh`. The linkers are
the NDK's clang wrappers, named in the workspace's `.cargo/config.toml`;
the script puts the NDK's `toolchains/llvm/prebuilt/<host>/bin` on PATH
(`ANDROID_NDK_HOME`, default the newest NDK under `~/Library/Android/sdk`).
There is no Gradle build: the AAR is zipped by hand — `AndroidManifest.xml`,
an empty `R.txt`, `classes.jar` (the binding compiled by kotlinc against
JNA) and `jni/<abi>/libxpath_ffi.so` — into `target/android/xpath-ffi.aar`.

The binding is generated with this crate's `uniffi.toml`: in Kotlin the
error variants' `message` field is named `detail`, because an exception's
`message` is Throwable's (`XPathException.Static(code, detail)`).

## Using it

The AAR carries no dependency metadata. An app adds, beside it, the Kotlin
standard library and **JNA's Android AAR** (`net.java.dev.jna:jna:5.17.0@aar`):
JNA's plain jar has no Android `libjnidispatch.so` — its `linux-aarch64` one
is a glibc build that bionic refuses (`library "libc.so.6" not found`).

```kotlin
import uniffi.xpath_ffi.*

val xp = XPath.compile("//a[@id = '2']/string()", StaticContext())
val doc = Document.parse("<doc><a id='2'>two</a></doc>")
val items = xp.evaluateDocument(doc, listOf())
```

On a desktop JVM the same binding runs over the host's library
(`crates/xpath-ffi/kotlin/run.sh`: `-Djna.library.path=target/release`).

## On the emulator

`crates/xpath-ffi/android/emulator.sh` runs the Kotlin harness on ART with
no Gradle and no APK (cl plan-0236): the harness, the binding and the
Kotlin runtime dexed with JNA's classes by the build-tools' `d8`, pushed
with the `.so` for the device's ABI and the `libjnidispatch.so` from JNA's
Android AAR, and run by `app_process -Djava.library.path=…` (JNA loads both
libraries through it; `jna.library.path` is not needed). `emulator.sh api`
runs `tests/api.rs` cross-built; `api-load` and `load` repeat the kernel
lock's load test in Rust and in Kotlin. It boots the AVD
**`xpath-ffi-4core`** (4 cores, 4 GB, android-37.0 arm64-v8a) by default:
a one-vCPU AVD (the Medium_Phone default) cannot see the lock — the load
test passes there with the lock removed — while on xpath-ffi-4core, without
the lock, both load tests abort every run (SIGTRAP in node-name's Rc
count) and with it pass every run (cl plan-0236 S3). So `load` and
`api-load` refuse a device whose `nproc` is not above 1 (exit 3, before
anything is built; cl plan-0308): they are the concurrency check, and on
one core they would be a false green. `android/guard-test.sh` checks the
refusal over a faked device report, with no emulator. The harness's
64-thread check is a **correctness check only** — one handle used from 64
threads gives the right answer each time; its evaluations are too few to
race, and it passes with the lock removed.

## Threads: evaluation is serialized

A compiled `XPath` is plain data and may be shared and used from any thread.
Documents and nodes are not: the evaluator's trees are reference-counted
without atomics, so **every evaluation, and every touch of a `Document` or a
`Node`, runs under one process-wide lock**. Evaluations started from many
threads are correct, and they run one at a time (David's decision 341: the
first native apps accept this). Compiling takes no lock. Do not evaluate on
the main thread what may take long; a coroutine or executor does not make
two evaluations run at once.

The lock is re-entrant on its own thread: a `HostFunction` called from
inside an evaluation may evaluate again and read the nodes it was given. It
must **not** wait for another thread that itself evaluates or touches a
document or node — that thread waits for the lock the host function's
thread holds, and the two deadlock.

Each compile and evaluation runs on a thread of its own with a 64 MB stack
(reserved, not committed), for the parser's and the evaluator's recursion.
