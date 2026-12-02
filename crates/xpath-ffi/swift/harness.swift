// plan-0213 S3: the Swift binding proved on macOS — uniffi's generated
// module (XPathFFI) over libxpath_ffi.dylib, used as an app would use it.
import Foundation
import XPathFFI

var failures = 0
func check(_ ok: Bool, _ what: String, file: String = #file, line: Int = #line) {
    if ok { print("ok   \(what)") } else { failures += 1; print("FAIL \(what) (line \(line))") }
}

func code(_ e: Error) -> String {
    switch e as? XPathError {
    case .some(.Static(let c, _)): return c
    case .some(.Dynamic(let c, _)): return c
    default: return "?"
    }
}

// compile once, evaluate: typed results
let plain = StaticContext()
let sum = try XPath.compile(text: "1 + 2, 'a' || 'b', 2.5, 1e0, true(), xs:date('2026-11-13')", context: plain)
let r = try sum.evaluate(context: nil, variables: [])
if case .integer(let v, let t) = r[0] { check(v == 3 && t == "xs:integer", "1 + 2 is the xs:integer 3") } else { check(false, "integer") }
if case .string(let v, _) = r[1] { check(v == "ab", "a string") } else { check(false, "string") }
if case .decimal(let v) = r[2] { check(v == "2.5", "a decimal by its lexical form") } else { check(false, "decimal") }
if case .double(let v) = r[3] { check(v == 1.0, "a double") } else { check(false, "double") }
if case .boolean(let v) = r[4] { check(v, "a boolean") } else { check(false, "boolean") }
if case .atomic(let t, let l) = r[5] { check(t == "xs:date" && l == "2026-11-13", "another atomic type, typed") } else { check(false, "date") }

// errors as the engine's W3C codes
for (text, want) in [("1 +", "XPST0003"), ("p:f()", "XPST0081"), ("$x", "XPST0008"), ("nosuch()", "XPST0017")] {
    do { _ = try XPath.compile(text: text, context: plain); check(false, "\(text) compiled") } catch { check(code(error) == want, "\(text) -> \(want) (\(code(error)))") }
}
do { _ = try XPath.compile(text: "1 idiv 0", context: plain).evaluate(context: nil, variables: []); check(false, "1 idiv 0") } catch { check(code(error) == "FOAR0001", "1 idiv 0 -> FOAR0001") }

// documents, node handles, variables
let doc = try Document.parse(text: "<doc><a id='1'>one</a><a id='2'>two</a></doc>")
let ctx = StaticContext()
try ctx.declareVariable(name: "k")
let find = try XPath.compile(text: "//a[@id = $k]", context: ctx)
let nodes = try find.evaluateDocument(document: doc, variables: [Variable(name: "k", value: [.string(value: "2", typeName: "")])])
if case .node(let n) = nodes.first {
    check(n.kind() == .element && n.name()?.local == "a" && n.stringValue() == "two", "a node handle: element a, 'two'")
    check(try n.xml() == "<a id=\"2\">two</a>", "the node serialized")
    let next = try XPath.compile(text: "preceding-sibling::a/string()", context: plain).evaluate(context: .node(node: n), variables: [])
    if case .string(let v, _) = next.first { check(v == "one", "a node handle as a later context") } else { check(false, "context node") }
} else { check(false, "a node result") }

// a Swift closure as an XPath function
final class Upper: HostFunction, @unchecked Sendable {
    func call(arguments: [ItemSequence]) throws -> [Item] {
        try arguments[0].items.map { item in
            guard case .string(let v, _) = item else { throw XPathError.Dynamic(code: "SWFT0001", message: "a string, please") }
            return .string(value: v.uppercased(), typeName: "")
        }
    }
}
let host = StaticContext()
host.addNamespace(prefix: "s", uri: "urn:swift")
try host.registerFunction(name: "s:upper", arity: 1, function: Upper())
let up = try XPath.compile(text: "string-join(s:upper(('ab', 'cd')), '-')", context: host)
if case .string(let v, _) = try up.evaluate(context: nil, variables: []).first { check(v == "AB-CD", "s:upper, a Swift closure, called from XPath") } else { check(false, "host") }
do { _ = try XPath.compile(text: "s:upper(1)", context: host).evaluate(context: nil, variables: []); check(false, "host error") } catch { check(code(error) == "SWFT0001", "the Swift error's code through XPath (\(code(error)))") }

// one compiled handle used from many threads: a CORRECTNESS check only —
// each of 64 evaluations gives 22. It is not the kernel lock's concurrency
// check: 64 evaluations this small do not race, and it passes with the lock
// removed (plan-0213 S3, cl plan-0221 F8). The concurrency check is
// tests/api.rs's the_kernel_lock_holds_under_load, and the XCTest's
// testKernelLockUnderLoad (cl plan-0308, David's decision 477).
let counts = try XPath.compile(text: "count(//a) * 10 + count(//a/@id)", context: plain)
var results = [Int64](repeating: 0, count: 64)
let lock = NSLock()
DispatchQueue.concurrentPerform(iterations: 64) { i in
    let v = try? counts.evaluateDocument(document: doc, variables: [])
    if case .some(.integer(let n, _)) = v?.first { lock.lock(); results[i] = n; lock.unlock() }
}
check(results.allSatisfy { $0 == 22 }, "one handle from 64 threads, each 22 (correctness; the load test is the concurrency check)")

print(failures == 0 ? "SWIFT HARNESS GREEN" : "SWIFT HARNESS RED: \(failures)")
exit(failures == 0 ? 0 : 1)
