import assert from 'node:assert/strict';
import { lines, pinned } from './kotlin-offline.mjs';

// Legacy local context metadata only. No catalog request or network fallback.
export function windowSource(root) {
  const registry = pinned(root, 'ModelContextWindows', 'a4a63c98d14f1228330dfcecbd407bf6927874e3');
  const policy = pinned(root, 'ContextWindowPolicy', '74699144a22016b363ffcd11bd8f8a1ad9803a1e');
  const client = pinned(root, 'ProviderClient', '7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
  const tests = pinned(root, 'ContextWindowPolicyTest', '6cc9e454f8aa152a7835a66109f6fce13d12beb8');
  assert.equal(client.match(/\.withResolvedContextWindow\(\)\.applyGlobalReasoningDepth\(\)/g).length, 2);
  assert(lines(client, 1090, 1094).includes('if (contextTokens != null) return this'));
  return {
    registry: lines(registry, 16, 117), policy, client, tests,
    budget: [lines(policy, 28, 28), lines(policy,372,401)].join('\n'),
  };
}
