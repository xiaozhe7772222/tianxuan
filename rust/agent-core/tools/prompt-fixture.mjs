import assert from 'node:assert/strict';
import { lines, pinned, kotlin } from './kotlin-offline.mjs';
import { windowSource } from './window-source.mjs';
import { units } from './compact-source.mjs';
const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/prompt-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { policy, tests } = windowSource(root);
const assembler = pinned(root, 'session/ApiContextAssembler', '3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const suite = lines(tests,72,103);
const cases = Array.from(suite.matchAll(/@Test\s+fun (\x60.+?\x60)\(\)/g),m=>m[1]);
assert.equal(cases.length,2);
// Short synthetic literals only. No system prompt builder or stored prompts.
const main = String.raw`
    val patterns = listOf("x","系统规则行","😀","a😀","中x😀"," !!? ", "\u3000A", " \u001c\u3000",
        "áé \n б","한글，。","x\u0085","1\r\n\t!- \u3000")
    val lengths = listOf(0,1,10,918,922,923,1279,1280,1282,1283,1436,1450,2001,4031,7001)
    val budgets = listOf(Int.MIN_VALUE,-1,0,1,853,854,855,1001,2000,8000,128000,Int.MAX_VALUE)
    val policy=ContextWindowPolicy
    println("budget\t"+budgets.joinToString("\t"))
    for ((i,pattern) in patterns.withIndex()) {
        println(listOf("pattern",i,JsonPrimitive(pattern)).joinToString("\t"))
        val extra = when(i) { 0 -> listOf(100_000); 1 -> listOf(20_000); else -> emptyList() }
        for (length in lengths+extra) {
            val source = pattern.repeat(length / pattern.length + 1).take(length)
            val digest = java.security.MessageDigest.getInstance("SHA-256")
            val results = budgets.map { budget ->
                val fitted = assembled(source,budget)
                digest.mix(fitted)
                val tag = when {
                    source.isBlank() -> "B"
                    budget <= 0 -> "N"
                    source === fitted -> "F"
                    else -> "C"
                }
                listOf(tag,fitted.length,policy.estimateTokens(fitted)).joinToString(":")
            }
            println((listOf("row",i,length)+results+digest.digest().hex()).joinToString("\t"))
        }
    }
}
`;
const source = ['import kotlinx.serialization.json.JsonPrimitive',units,
  'object ContextWindowPolicy {',lines(policy,19,20),lines(policy,283,299),lines(policy,631,652),'}',
  'fun assembled(rawSystemPrompt:String,budgetTokens:Int):String {',lines(assembler,136,136),'return systemPrompt','}',
  'fun assertTrue(message:String, actual:Boolean) = check(actual) { message }',
  'fun assertTrue(actual:Boolean) = check(actual)',suite.replaceAll('@Test',''),
  'fun main() {', ...cases.map(name=>name+'()'),main].join('\n');
const result = kotlin(lib, source);
assert.equal(result.split('\n').filter(s=>s.startsWith('row\t')).length,182);
process.stdout.write(result);
