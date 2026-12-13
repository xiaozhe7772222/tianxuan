import assert from 'node:assert/strict';
import { lines,pinnedAt } from './kotlin-offline.mjs';
import { summarySource } from './summary-source.mjs';

export function usageSource(root) {
  const {prefix,policy,tests,body}=summarySource(root);
  const chat=pinnedAt(root,'feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/ChatViewModel.kt',
    '944791e7beac6dab1f6af16c3f848d132c2f58f7');
  assert(lines(chat,668,681).includes('systemTokens = foldingOverheadTokens'));
  assert(lines(chat,697,705).includes('usedTokens = foldedBreakdown.totalTokens'));
  return {
    prefix,policy,tests,chat,
    code:[body,lines(policy,418,499)].join('\n'),
    types:lines(policy,1082,1109),
  };
}

export const usageSignature=String.raw`
fun signature(u:EffectiveContextUsage):String{
    val b=u.breakdown
    return listOf(u.keepFromIndex,u.conversationTokens,u.toolTokens,u.totalTokens,
        b.systemPromptTokens,b.toolDefinitionTokens,b.rulesTokens,b.skillsTokens,
        b.mcpTokens,b.subagentTokens,b.summarizedTokens,b.conversationTokens,b.totalTokens).joinToString(",")
}
`;
