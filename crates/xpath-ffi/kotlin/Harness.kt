// cl plan-0221: plan-0213's Swift harness (swift/harness.swift) ported to
// Kotlin check for check — uniffi's generated binding (uniffi.xpath_ffi)
// over the library through JNA, used as an app would use it.
import uniffi.xpath_ffi.*
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicLongArray
import kotlin.system.exitProcess

var failures = 0
fun check(ok: Boolean, what: String) {
    if (ok) println("ok   $what") else { failures += 1; println("FAIL $what") }
}

fun code(e: Throwable): String = when (e) {
    is XPathException.Static -> e.code
    is XPathException.Dynamic -> e.code
    else -> "?"
}

// a Kotlin function as an XPath function
class Upper : HostFunction {
    override fun call(arguments: List<ItemSequence>): List<Item> =
        arguments[0].items.map { item ->
            if (item !is Item.String) throw XPathException.Dynamic("KTLN0001", "a string, please")
            Item.String(item.value.uppercase(), "")
        }
}

// cl plan-0236: the CONCURRENCY CHECK — the port's api.rs
// the_kernel_lock_holds_under_load, ported
// as the XCTest's testKernelLockUnderLoad was (cl plan-0221 R3) — 8 threads
// x 300 evaluations over one document, each 1000 items; node-name() races
// on the document's reference counts unless every evaluation is
// serialized. Its own mode (`load'), so the harness's checks stay 18 and
// a lockless run that kills the process kills only this.
fun load(): Boolean {
    val doc = Document.parse("<doc><a/><b/><c/></doc>")
    val x = XPath.compile("for \$i in 1 to 200 return (node-name(/*), /*/* ! node-name(.), name(/*/*[2]))", StaticContext())
    val totals = AtomicLongArray(8)
    val threads = (0 until 8).map { i ->
        Thread {
            for (k in 0 until 300) {
                val n = try { x.evaluateDocument(doc, listOf()).size.toLong() } catch (e: Throwable) { println("thread $i, evaluation $k: $e"); -1L }
                totals.addAndGet(i, n)
            }
        }.apply { start() }
    }
    threads.forEach { it.join() }
    return (0 until 8).all { totals.get(it) == 300L * 1000 }
}

fun main(args: Array<String>) {
    if (args.firstOrNull() == "load") {
        check(load(), "8 threads x 300 evaluations under the kernel lock")
        println(if (failures == 0) "KOTLIN LOAD TEST GREEN" else "KOTLIN LOAD TEST RED")
        exitProcess(if (failures == 0) 0 else 1)
    }

    // compile once, evaluate: typed results
    val plain = StaticContext()
    val sum = XPath.compile("1 + 2, 'a' || 'b', 2.5, 1e0, true(), xs:date('2026-11-13')", plain)
    val r = sum.evaluate(null, listOf())
    (r[0] as? Item.Integer).let { check(it != null && it.value == 3L && it.typeName == "xs:integer", "1 + 2 is the xs:integer 3") }
    (r[1] as? Item.String).let { check(it != null && it.value == "ab", "a string") }
    (r[2] as? Item.Decimal).let { check(it != null && it.lexical == "2.5", "a decimal by its lexical form") }
    (r[3] as? Item.Double).let { check(it != null && it.value == 1.0, "a double") }
    (r[4] as? Item.Boolean).let { check(it != null && it.value, "a boolean") }
    (r[5] as? Item.Atomic).let { check(it != null && it.typeName == "xs:date" && it.lexical == "2026-11-13", "another atomic type, typed") }

    // errors as the engine's W3C codes
    for ((text, want) in listOf("1 +" to "XPST0003", "p:f()" to "XPST0081", "\$x" to "XPST0008", "nosuch()" to "XPST0017")) {
        try { XPath.compile(text, plain); check(false, "$text compiled") } catch (e: XPathException) { check(code(e) == want, "$text -> $want (${code(e)})") }
    }
    try { XPath.compile("1 idiv 0", plain).evaluate(null, listOf()); check(false, "1 idiv 0") } catch (e: XPathException) { check(code(e) == "FOAR0001", "1 idiv 0 -> FOAR0001") }

    // documents, node handles, variables
    val doc = Document.parse("<doc><a id='1'>one</a><a id='2'>two</a></doc>")
    val ctx = StaticContext()
    ctx.declareVariable("k")
    val find = XPath.compile("//a[@id = \$k]", ctx)
    val nodes = find.evaluateDocument(doc, listOf(Variable("k", listOf(Item.String("2", "")))))
    val first = nodes.firstOrNull()
    if (first is Item.Node) {
        val n = first.node
        check(n.kind() == NodeKind.ELEMENT && n.name()?.local == "a" && n.stringValue() == "two", "a node handle: element a, 'two'")
        check(n.xml() == "<a id=\"2\">two</a>", "the node serialized")
        val next = XPath.compile("preceding-sibling::a/string()", plain).evaluate(Item.Node(n), listOf())
        (next.firstOrNull() as? Item.String).let { check(it != null && it.value == "one", "a node handle as a later context") }
    } else check(false, "a node result")

    // a Kotlin function as an XPath function
    val host = StaticContext()
    host.addNamespace("k", "urn:kotlin")
    host.registerFunction("k:upper", 1u, Upper())
    val up = XPath.compile("string-join(k:upper(('ab', 'cd')), '-')", host)
    (up.evaluate(null, listOf()).firstOrNull() as? Item.String).let { check(it != null && it.value == "AB-CD", "k:upper, a Kotlin function, called from XPath") }
    try { XPath.compile("k:upper(1)", host).evaluate(null, listOf()); check(false, "host error") } catch (e: XPathException) { check(code(e) == "KTLN0001", "the Kotlin error's code through XPath (${code(e)})") }

    // cl plan-0336: XPath 4.0 asked for on the static context; the default
    // reads 3.1, where a hexadecimal literal is XPST0003
    val v40 = StaticContext()
    v40.setLanguageVersion(LanguageVersion.XPATH40)
    val hex = try { XPath.compile("0x1F + 1", v40).evaluate(null, listOf()).firstOrNull() as? Item.Integer } catch (e: XPathException) { null }
    val default31 = try { XPath.compile("0x1F + 1", plain); "compiled" } catch (e: XPathException) { code(e) }
    check(hex != null && hex.value == 32L && default31 == "XPST0003", "0x1F + 1 is 32 under XPath 4.0 asked for, $default31 under the default")

    // one compiled handle used from many threads: a CORRECTNESS check only —
    // each of 64 evaluations from its own thread gives 22. It is not the
    // kernel lock's concurrency check: 64 evaluations this small do not race,
    // and it passes with the lock removed on every platform tried (cl
    // plan-0221 F8, plan-0236 S3). The concurrency check is load() above,
    // the `load' mode (cl plan-0308, David's decision 477).
    val counts = XPath.compile("count(//a) * 10 + count(//a/@id)", plain)
    val results = AtomicLongArray(64)
    val done = CountDownLatch(64)
    repeat(64) { i ->
        Thread {
            try { (counts.evaluateDocument(doc, listOf()).firstOrNull() as? Item.Integer)?.let { results.set(i, it.value) } } finally { done.countDown() }
        }.start()
    }
    done.await()
    check((0 until 64).all { results.get(it) == 22L }, "one handle from 64 threads, each 22 (correctness; the load mode is the concurrency check)")

    println(if (failures == 0) "KOTLIN HARNESS GREEN" else "KOTLIN HARNESS RED: $failures")
    exitProcess(if (failures == 0) 0 else 1)
}
