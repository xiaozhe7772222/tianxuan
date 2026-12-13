import assert from 'node:assert/strict';
import { kotlin, lines } from './kotlin-offline.mjs';
import { unit } from './message-source.mjs';
import { folds } from './folding-source.mjs';

const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/folding-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { registry, body, tests } = folds(root);
const suite = unit('class FoldingCases {\n' + lines(tests,610,635) + lines(tests,672,743) + '}', 'FoldingCases', 7);
const source = [
  registry, 'object ContextWindowPolicy {', body,
  'fun resolved(r: Retention) = r.resolve()', '}',
  'fun assertTrue(ok: Boolean) = check(ok)',
  'fun assertTrue(message: String, ok: Boolean) = check(ok) { message }',
  'fun assertEquals(a: Any?, b: Any?) = check(a == b)',
  suite.body, 'fun main() {', suite.run, String.raw`
    val x = ContextWindowPolicy
    fun sha() = java.security.MessageDigest.getInstance("SHA-256")
    fun java.security.MessageDigest.hex() = digest().joinToString("") { "%02x".format(it) }
    val amounts = listOf(Int.MIN_VALUE, -1, 0, 1, 10, 99, 100, 101, Int.MAX_VALUE)
    for (n in amounts) {
        val a = x.resolved(ContextWindowPolicy.Retention.Ratio(n))
        val b = x.resolved(ContextWindowPolicy.Retention.Tokens(n))
        println(listOf("retention", n, a.first, a.second, b.first, b.second).joinToString("\t"))
    }
    val retention = x.resolved(ContextWindowPolicy.Retention.Default)
    println(listOf("default", retention.first, retention.second, x.foldingLimitFor(200000)).joinToString("\t"))
    for (pure in listOf(false,true)) for (disabled in listOf(false,true)) {
        val hash = sha()
        var count = 0
        for (skills in amounts) for (mcp in amounts) for (summary in amounts) {
            val r = x.estimateReservedPromptTokens(pure, disabled, skills, mcp, summary)
            hash.update((r.toString() + "\n").toByteArray(Charsets.UTF_8))
            count++
        }
        println(listOf("prompt", pure, disabled, x.toolSchemaReserveTokensFor(pure,disabled),
            x.estimateReservedPromptTokens(pure,disabled), count, hash.hex()).joinToString("\t"))
    }
    val ratios = listOf(Int.MIN_VALUE, -1, 0, 9, 10, 33, 70, 99, 100, 101, Int.MAX_VALUE)
    val costs = listOf(Int.MIN_VALUE, -8, 0, 1, 6700, Int.MAX_VALUE)
    val reserves = listOf(null, Int.MIN_VALUE, -8, 0, 1, 8192, 32000, Int.MAX_VALUE)
    for (window in listOf(Int.MIN_VALUE, -1, 0, 1, 14900, 20000, 128000, 200000, 1000000, 2000000, 2000001, Int.MAX_VALUE)) {
        val hash = sha()
        var count = 0
        for (ratio in ratios) for (system in costs) for (reserve in reserves) for (schema in costs) {
            val r = x.foldingLimitFor(window, ratio, system, reserve, schema)
            hash.update((r.toString() + "\n").toByteArray(Charsets.UTF_8))
            count++
        }
        println(listOf("limit", window, count, hash.hex()).joinToString("\t"))
    }
}
`].join('\n');
const data = kotlin(lib, source);
assert.equal(data.split('\n').filter(row => row.startsWith('limit\t')).length, 12);
process.stdout.write(data);
