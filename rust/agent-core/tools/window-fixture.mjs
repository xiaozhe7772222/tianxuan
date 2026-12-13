import assert from 'node:assert/strict';
import { kotlin, lines } from './kotlin-offline.mjs';
import { unit } from './message-source.mjs';
import { windowSource } from './window-source.mjs';
const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/window-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { registry, budget, tests } = windowSource(root);
const suite = unit('class BudgetCases {\n' + lines(tests,325,343) + lines(tests,555,572) + '}', 'BudgetCases', 4);
// Leave the actual resolver unmodified. Add accessors for rule selection and
// a parallel copy of the provider conditions returning only the branch index.
let groups = 0;
const provider = registry.slice(registry.indexOf('    private fun providerDefault('),
  registry.indexOf('    const val DEFAULT_FALLBACK_TOKENS'))
  .replace('private fun providerDefault', 'fun fixtureProvider')
  .replace(/-> [0-9_]+/g, () => '-> ' + groups++);
assert.equal(groups, 13);
const names = Array.from(provider.matchAll(/provider\.contains\("([a-z]+)"\)/g), x => x[1]);
assert.equal(names.length, 25);
const exposed = registry.trimEnd().slice(0,-1) + provider + String.raw`
    fun fixtureModel(model: String?) = normalize(model)?.let { id ->
        rules.indexOfFirst { it.pattern.containsMatchIn(id) }.takeIf { it >= 0 }
    }
    fun fixtureNormalized(model: String?) = normalize(model)
    fun fixtureRules() = rules.map { listOf(it.label, it.pattern.pattern, it.tokens) }
}
`;
const main = String.raw`
    val registry = ModelContextWindows
    val policy = ContextWindowPolicy
    registry.fixtureRules().forEachIndexed { i, row ->
        println(listOf("rule", i, row[0], row[1], row[2]).joinToString("\t"))
    }
    val ids = listOf(
        "deepseek-v4", "deepseek-v3", "deepseek-r1", "deepseek-chat", "deepseek-reasoner", "deepseek",
        "gpt-4.1", "gpt-4o", "gpt-5", "o1", "o3", "o4", "gpt-oss", "gpt-4", "gpt",
        "claude", "gemini", "glm-5", "glm-4.6", "glm", "doubao-seed-32k", "doubao-seed", "doubao",
        "qwen3-coder-max", "qwen3-max", "qwen3", "qwen2.5", "qwen", "kimi-k3", "kimi-k2", "moonshot",
        "minimax-m3", "minimax-m2", "minimax", "grok", "llama-4", "llama-3",
        "mistral-large", "mistral-medium", "mistral", "mixtral"
    )
    val models = buildList<String?> {
        for (id in ids) {
            add(id); add(" \u00a0router/org/ " + id.uppercase() + "-v:free,claude \t")
            add("other-" + id)
        }
        addAll(listOf(null, "", "   ", "unknown", "x/", "vendor/:free", ",gpt-4", "one:tag/gemini:two",
            "gpt-4x1", "glm-4x6", "qwen2x5", "llama-2", "o2", "gpt-4.10", "doubao32k",
            "qwen3max", "QWEN3-a🌙max", "\u001cgpt\u001d", "Kimi-k3", "KİMI-k2", "x/ / :tag"))
        for (line in listOf("\n", "\r", "\u0085", "\u2028", "\u2029")) {
            add("doubao-seed" + line + "32k"); add("qwen3" + line + "max")
        }
    }
    val providers = buildList<String?> {
        for (alias in aliases) { add(alias); add("  org_" + alias.uppercase() + "_api \t") }
        addAll(listOf(null, "", "unknown", "qwen-anthropic", "openai-google",
            "mistral-minimax", "grok-groq-zhipu", "openrouter-xai", "KIMI"))
    }
    check(models.mapNotNull { registry.fixtureModel(it) }.toSet().size == 34)
    check(providers.mapNotNull { registry.fixtureProvider(it) }.toSet().size == 13)
    models.forEach { m ->
        println(listOf("model", JsonPrimitive(m), JsonPrimitive(registry.fixtureNormalized(m)), registry.fixtureModel(m),
            registry.resolve(m), registry.resolveOrDefault(m)).joinToString("\t"))
    }
    providers.forEach { p ->
        println(listOf("provider", JsonPrimitive(p), registry.fixtureProvider(p), registry.resolve(null, p)).joinToString("\t"))
    }
    for ((declared, global) in listOf<Pair<Int?,Int>>(
        null to 250938, null to Int.MIN_VALUE, null to Int.MAX_VALUE, 0 to 128000, -1 to 128000,
        1 to 0, 2000000 to -1, 2000001 to 3, Int.MAX_VALUE to 128000
    )) {
        val hash = java.security.MessageDigest.getInstance("SHA-256")
        var count = 0
        for (m in models) for (p in providers) {
            val fields = listOf(
                registry.resolveOrDefault(m, p, global),
                policy.resolveContextWindow(declared, m, p),
                policy.resolveBudget(declared, global, m, p),
                policy.clampedBudget(declared, global, m, p)
            )
            hash.update((fields.joinToString("\t") + "\n").toByteArray(Charsets.UTF_8))
            count++
        }
        val hex = hash.digest().joinToString("") { "%02x".format(it) }
        println(listOf("matrix", declared, global, count, hex).joinToString("\t"))
    }
}
`;
const source = ['import kotlinx.serialization.json.JsonPrimitive', exposed,
  'object ContextWindowPolicy {', budget, '}', 'fun assertEquals(x: Any?, y: Any?) = check(x == y)',
  suite.body, 'fun main() {', suite.run, 'val aliases = listOf(' + names.map(n => JSON.stringify(n)).join(',') + ')',
  main].join('\n');
const data = kotlin(lib, source);
assert.equal(data.split('\n').filter(row => row.startsWith('rule\t')).length, 34);
assert.equal(data.split('\n').filter(row => row.startsWith('matrix\t')).length, 9);
process.stdout.write(data);
