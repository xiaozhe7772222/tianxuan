import assert from 'node:assert/strict';
import { lines, pinned } from './kotlin-offline.mjs';
import { windowSource } from './window-source.mjs';

export function folds(root) {
  const { registry, policy, budget, tests } = windowSource(root);
  const switcher = pinned(root, 'session/SessionModelSwitcher', 'cf9f80e70dc551c754f1afc7258e88fb1afb2f86');
  const assembler = pinned(root, 'session/ApiContextAssembler', '3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
  const runner = pinned(root, 'HarnessProviderRunner', 'da1c51d425db47b4443b9b4e2faecb7a89e3f108');
  for (const snippet of [lines(switcher,109,112), lines(assembler,73,76), lines(runner,419,422)]) {
    assert(snippet.includes('ContextWindowPolicy.toolSchemaReserveTokensFor('));
  }
  assert(lines(switcher,96,100).includes('ContextWindowPolicy.estimateReservedPromptTokens('));
  const body = [
    lines(policy,9,9), lines(policy,18,18), lines(policy,43,63),
    lines(policy,99,127), lines(policy,363,366), lines(policy,403,415), budget,
  ].join('\n');
  return { registry, policy, body, tests };
}
