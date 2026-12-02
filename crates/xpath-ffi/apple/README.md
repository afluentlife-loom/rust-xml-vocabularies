# XPathFFI — XPath 3.1 for Swift (macOS, iOS)

The port's xpath-ffi (an XPath 3.1 parser reading the cl engine's IR, over
the port's evaluator) as a SwiftPM package: `xpath_ffiFFI.xcframework`, the
Rust library as a static library for each platform with uniffi's C header,
and `XPathFFI`, the Swift binding uniffi generates for it (cl plan-0213,
packaged by cl plan-0221).

| slice | platform | architecture |
|---|---|---|
| macos-arm64 | macOS 12+ | arm64 |
| ios-arm64 | iOS 15+ | arm64 |
| ios-arm64-simulator | iOS simulator | arm64 |

There is no Intel slice (macOS or simulator): those rustup targets are not
installed on the building host.

## Building

From the port's root: `crates/xpath-ffi/apple/build.sh` builds the three
static libraries (cargo, release), generates the binding, and assembles this
package in `target/apple/XPathFFI`. `build.sh test` then runs plan-0213's
harness on macOS (`swift run Harness`) and the same checks as an XCTest in
an iOS simulator (`xcodebuild test`, `SIM=<udid>` to choose one).

An app adds the assembled directory as a local package (or copies it) and
depends on the `XPathFFI` product:

```swift
import XPathFFI

let ctx = StaticContext()
let xp = try XPath.compile(text: "//a[@id = '2']/string()", context: ctx)
let doc = try Document.parse(text: "<doc><a id='2'>two</a></doc>")
let items = try xp.evaluateDocument(document: doc, variables: [])
```

The binding (uniffi's generated code) compiles in the Swift 6 language mode
with no diagnostics, and so does the XCTest; plan-0213's harness, a script
whose top-level variable is mutated from a concurrently executing closure, is
compiled in Swift 5 mode.

## Threads: evaluation is serialized

A compiled `XPath` is plain data and may be shared and used from any thread.
Documents and nodes are not: the evaluator's trees are reference-counted
without atomics, so **every evaluation, and every touch of a `Document` or a
`Node`, runs under one process-wide lock**. Evaluations started from many
threads are correct, and they run one at a time (David's decision 341: the
first native apps accept this). Compiling takes no lock. The XCTest's
`testSharedHandleCorrectness` (one handle from 64 threads) checks
correctness only and passes without the lock; `testKernelLockUnderLoad` is
the concurrency check (cl plan-0308).

The lock is re-entrant on its own thread: a `HostFunction` called from
inside an evaluation may evaluate again and read the nodes it was given. It
must **not** wait for another thread that itself evaluates or touches a
document or node — that thread waits for the lock the host function's
thread holds, and the two deadlock.

Each compile and evaluation runs on a thread of its own with a 64 MB stack
(reserved, not committed), for the parser's and the evaluator's recursion.
