// cl plan-0221: plan-0213's Swift harness (swift/harness.swift) as an
// XCTest, check for check, so it runs where an executable cannot — in the
// iOS simulator (xcodebuild test). Each check is an assertion and prints
// its line as the harness does.
import Foundation
import XCTest
import XPathFFI

final class HarnessTests: XCTestCase {
    func check(_ ok: Bool, _ what: String, file: StaticString = #filePath, line: UInt = #line) {
        print(ok ? "ok   \(what)" : "FAIL \(what)")
        XCTAssertTrue(ok, what, file: file, line: line)
    }

    func code(_ e: Error) -> String {
        switch e as? XPathError {
        case .some(.Static(let c, _)): return c
        case .some(.Dynamic(let c, _)): return c
        default: return "?"
        }
    }

    // compile once, evaluate: typed results
    func testTypedResults() throws {
        let plain = StaticContext()
        let sum = try XPath.compile(text: "1 + 2, 'a' || 'b', 2.5, 1e0, true(), xs:date('2026-11-13')", context: plain)
        let r = try sum.evaluate(context: nil, variables: [])
        if case .integer(let v, let t) = r[0] { check(v == 3 && t == "xs:integer", "1 + 2 is the xs:integer 3") } else { check(false, "integer") }
        if case .string(let v, _) = r[1] { check(v == "ab", "a string") } else { check(false, "string") }
        if case .decimal(let v) = r[2] { check(v == "2.5", "a decimal by its lexical form") } else { check(false, "decimal") }
        if case .double(let v) = r[3] { check(v == 1.0, "a double") } else { check(false, "double") }
        if case .boolean(let v) = r[4] { check(v, "a boolean") } else { check(false, "boolean") }
        if case .atomic(let t, let l) = r[5] { check(t == "xs:date" && l == "2026-11-13", "another atomic type, typed") } else { check(false, "date") }
    }

    // errors as the engine's W3C codes
    func testErrorCodes() throws {
        let plain = StaticContext()
        for (text, want) in [("1 +", "XPST0003"), ("p:f()", "XPST0081"), ("$x", "XPST0008"), ("nosuch()", "XPST0017")] {
            do { _ = try XPath.compile(text: text, context: plain); check(false, "\(text) compiled") } catch { check(code(error) == want, "\(text) -> \(want) (\(code(error)))") }
        }
        do { _ = try XPath.compile(text: "1 idiv 0", context: plain).evaluate(context: nil, variables: []); check(false, "1 idiv 0") } catch { check(code(error) == "FOAR0001", "1 idiv 0 -> FOAR0001") }
    }

    // documents, node handles, variables
    func testDocumentsAndNodes() throws {
        let plain = StaticContext()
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
    }

    // a Swift closure as an XPath function
    final class Upper: HostFunction, @unchecked Sendable {
        func call(arguments: [ItemSequence]) throws -> [Item] {
            try arguments[0].items.map { item in
                guard case .string(let v, _) = item else { throw XPathError.Dynamic(code: "SWFT0001", message: "a string, please") }
                return .string(value: v.uppercased(), typeName: "")
            }
        }
    }

    func testHostFunction() throws {
        let host = StaticContext()
        host.addNamespace(prefix: "s", uri: "urn:swift")
        try host.registerFunction(name: "s:upper", arity: 1, function: Upper())
        let up = try XPath.compile(text: "string-join(s:upper(('ab', 'cd')), '-')", context: host)
        if case .string(let v, _) = try up.evaluate(context: nil, variables: []).first { check(v == "AB-CD", "s:upper, a Swift closure, called from XPath") } else { check(false, "host") }
        do { _ = try XPath.compile(text: "s:upper(1)", context: host).evaluate(context: nil, variables: []); check(false, "host error") } catch { check(code(error) == "SWFT0001", "the Swift error's code through XPath (\(code(error)))") }
    }

    // cl plan-0336: XPath 4.0 asked for on the static context; the default
    // reads 3.1, where a hexadecimal literal is XPST0003
    func testXPath40AskedFor() throws {
        let v40 = StaticContext()
        v40.setLanguageVersion(version: .xpath40)
        let r = try XPath.compile(text: "0x1F + 1", context: v40).evaluate(context: nil, variables: [])
        var default31 = "compiled"
        do { _ = try XPath.compile(text: "0x1F + 1", context: StaticContext()) } catch { default31 = code(error) }
        if case .integer(let v, _) = r.first { check(v == 32 && default31 == "XPST0003", "0x1F + 1 is 32 under XPath 4.0 asked for, \(default31) under the default") } else { check(false, "XPath 4.0") }
    }

    // the 64 results, written from concurrently executing closures
    final class Results: @unchecked Sendable {
        private let lock = NSLock()
        private var values = [Int64](repeating: 0, count: 64)
        func set(_ i: Int, _ v: Int64) { lock.lock(); values[i] = v; lock.unlock() }
        var all: [Int64] { lock.lock(); defer { lock.unlock() }; return values }
    }

    // one compiled handle used from many threads: a CORRECTNESS check only —
    // each of 64 evaluations gives 22; it passes with the kernel lock removed
    // (cl plan-0221 F8), so testKernelLockUnderLoad below is the concurrency
    // check (cl plan-0308, David's decision 477)
    func testSharedHandleCorrectness() throws {
        let plain = StaticContext()
        let doc = try Document.parse(text: "<doc><a id='1'>one</a><a id='2'>two</a></doc>")
        let counts = try XPath.compile(text: "count(//a) * 10 + count(//a/@id)", context: plain)
        let results = Results()
        DispatchQueue.concurrentPerform(iterations: 64) { i in
            let v = try? counts.evaluateDocument(document: doc, variables: [])
            if case .some(.integer(let n, _)) = v?.first { results.set(i, n) }
        }
        check(results.all.allSatisfy { $0 == 22 }, "one handle from 64 threads, each 22 (correctness; the load test is the concurrency check)")
    }

    // the CONCURRENCY CHECK, not plan-0213's harness: tests/api.rs's
    // the_kernel_lock_holds_under_load, which the 64 evaluations above are too
    // few to be (without the kernel lock they pass; this aborts the process)
    func testKernelLockUnderLoad() throws {
        let doc = try Document.parse(text: "<doc><a/><b/><c/></doc>")
        let x = try XPath.compile(text: "for $i in 1 to 200 return (node-name(/*), /*/* ! node-name(.), name(/*/*[2]))", context: StaticContext())
        let results = Results()
        DispatchQueue.concurrentPerform(iterations: 8) { i in
            var n: Int64 = 0
            for _ in 0..<300 { n += Int64((try? x.evaluateDocument(document: doc, variables: []))?.count ?? -1) }
            results.set(i, n)
        }
        check(results.all.prefix(8).allSatisfy { $0 == 300 * 1000 }, "8 threads x 300 evaluations under the kernel lock")
    }
}
