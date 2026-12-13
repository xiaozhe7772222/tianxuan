import assert from 'node:assert/strict';
import { lines, pinned, pinnedAt } from './kotlin-offline.mjs';
import { domain } from './message-source.mjs';
import { compactSource } from './compact-source.mjs';

export function staleSource(root) {
  const { body, policy, tests } = compactSource(root);
  const { src } = domain(root);
  const assembler = pinned(root, 'session/ApiContextAssembler', '3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
  const chat = pinnedAt(root, 'feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/ChatViewModel.kt',
    '944791e7beac6dab1f6af16c3f848d132c2f58f7');
  for (const line of [153,197]) assert(lines(assembler,line,line).includes('truncateStaleToolResults(msgs, toolCallDetailsOf(msgs))'));
  assert(lines(assembler,159,170).includes('ContextWindowPolicy.computeKeepFromIndex('));
  assert(lines(chat,650,653).includes('messages = compacted?.messages ?: inputs.currentMessages'));
  const code = [body,lines(policy,214,214),lines(policy,232,259),lines(policy,271,280)].join('\n');
  return { src, policy, tests, code, details: lines(assembler,250,253) };
}
