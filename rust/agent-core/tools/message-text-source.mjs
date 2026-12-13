import assert from 'node:assert/strict';
import { lines, pinned } from './kotlin-offline.mjs';

// Reuse the same source extracts for the projector differential. No network
// or tool parser functions are required for these history transforms.
export function textDomain(root) {
  const policy = pinned(root, 'ContextWindowPolicy', '74699144a22016b363ffcd11bd8f8a1ad9803a1e');
  const codec = pinned(root, 'JsonTextToolCallCodec', '8ff12bb19ab4c1b8043ad464e18dd438cfa7e238');
  const client = pinned(root, 'ProviderClient', '7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
  const projector = pinned(root, 'session/ApiMessageProjector', '4662ef586cb8efc7bff4ce823f4efc02e82cbbbe');
  assert.equal(projector.match(/ProviderClient.stripThinkTags\(.+?\) \?: /g).length, 2);
  assert.equal(projector.match(/TextToolCallCodec.encodeCall\(/g).length, 1);
  const src = [
    'object ContextWindowPolicy {', lines(policy, 283, 299), lines(policy, 918, 953), '}',
    'object ProviderClient {', lines(client, 1660, 1666), '}',
    'object TextToolCallCodec {', lines(codec, 94, 96), '}',
  ].join('\n');
  return { src, projector };
}
