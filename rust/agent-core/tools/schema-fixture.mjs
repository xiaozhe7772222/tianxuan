// The original catalog is inert input to the legacy estimator, not a tool
// registry for the Rust runtime. Only emit raw public fields on an explicit
// pipe to the pinned differential example. The committed report has no
// prompt text, parameter bodies, tool implementations or environment paths.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { kotlin, lines, pinned } from './kotlin-offline.mjs';
import { unit } from './message-source.mjs';

const [root, lib, flag] = process.argv.slice(2);
assert(root && lib && (!flag || flag === '--catalog'),
  'usage: node tools/schema-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB [--catalog]');
if (flag) assert(!process.stdout.isTTY, 'pipe --catalog to the offline Rust schema audit');
const client = pinned(root, 'ProviderClient', '7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const policy = pinned(root, 'ContextWindowPolicy', '74699144a22016b363ffcd11bd8f8a1ad9803a1e');
const tests = pinned(root, 'ContextWindowPolicyTest', '6cc9e454f8aa152a7835a66109f6fce13d12beb8');
const surface = pinned(root, 'A2uiSurfaceContract', '7d8e06a7764b66a54e8a9fc115c0ee63a990980d');
const router = pinned(root, 'prompt/PromptRouter', 'dc40ddc350dd6dc9c373850023fb4742a5cbb18b');
const responses = pinned(root, 'ResponsesApi', 'da999932f7b633318ba44156f766e12c582767e8');
const anthropic = pinned(root, 'AnthropicApi', '520b35b2fbd94a488668bd8c3a5c352160861878');
const test = unit('class SchemaCases {\n' + lines(tests,872,882) + '}', 'SchemaCases', 1);
const budgets = [
  ['Chat', lines(client,395,400)],
  ['Responses', lines(responses,356,361)],
  ['Anthropic', lines(anthropic,406,411)],
].map(([protocol, body]) => [
  '    run {', body,
  '        println(listOf("budget", "' + protocol + '", pure, mode, toolSchemaTokens).joinToString("\\t"))',
  '    }'
].join('\n')).join('\n');
const source = [
  'import kotlinx.serialization.Serializable', 'import kotlinx.serialization.json.*',
  lines(client,661,661), lines(client,813,824), lines(surface,12,43),
  'object PromptRouter {', lines(router,17,27), lines(router,100,110), '}',
  'object ProviderClient {', lines(client,1388,1607), '}',
  'object ContextWindowPolicy {', lines(policy,18,18), lines(policy,283,299), lines(policy,308,313), '}',
  'fun assertTrue(message: String, ok: Boolean) = check(ok) { message }',
  test.body,
  'data class Flags(val pureChatMode: Boolean, val toolCallMode: ToolCallMode)',
  'fun main() {', test.run,
  String.raw`
    check(Runtime.version().feature() == 21)
    val x = ContextWindowPolicy
    val tools = ProviderClient.TOOLS
    val dynamicTools = tools
    println(listOf("summary", tools.size, x.estimateToolDefinitionTokens(tools), x.TOOL_SCHEMA_RESERVE_TOKENS).joinToString("\t"))
    tools.forEachIndexed { i, d ->
        val f = d.function
        val raw = buildJsonArray {
            add(d.type); add(f.name); add(f.description); add(f.parameters.toString())
        }
        println(listOf("tool", i, f.name, x.estimateTokens(f.name), x.estimateTokens(f.description),
            x.estimateTokens(f.parameters.toString()), x.estimateToolDefinitionTokens(listOf(d)), raw).joinToString("\t"))
    }
    for (pure in listOf(false,true)) for (mode in ToolCallMode.entries) {
        val model = Flags(pure, mode)
`,
  budgets, '    }', '}',
].join('\n');
const data = kotlin(lib, source);
const rows = data.trimEnd().split('\n').map(line => line.split('\t'));
const summary = rows.shift();
assert.equal(summary[0], 'summary');
const tools = rows.filter(r => r[0] === 'tool');
const modes = rows.filter(r => r[0] === 'budget');
assert.equal(tools.length, 25);
assert.equal(tools.length, Number(summary[1]));
assert.equal(new Set(tools.map(r => r[2])).size, tools.length);
assert.equal(modes.length, 18);
const sha = value => createHash('sha256').update(value).digest('hex');
const catalog = tools.map((r, i) => {
  assert.equal(r.length, 8);
  assert.equal(i, Number(r[1]));
  const [type, name, description, parameters] = JSON.parse(r[7]);
  assert.equal(type, 'function');
  assert.equal(name, r[2]);
  assert(description.length > 0 && JSON.parse(parameters).type === 'object');
  return r[7] + '\n';
}).join('');
if (flag === '--catalog') {
  process.stdout.write(catalog);
} else {
  console.log([...summary, sha(catalog)].join('\t'));
  for (const row of tools) console.log([...row.slice(0,7), sha(row[7])].join('\t'));
  for (const row of modes) console.log(row.join('\t'));
}
