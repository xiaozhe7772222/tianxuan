import assert from 'node:assert/strict';
import { lines,pinned } from './kotlin-offline.mjs';
import { boundarySource } from './boundary-source.mjs';
import { staleSource } from './stale-source.mjs';

// Only historical text and isolated declarations. The consumer classes,
// summary models, prompts and stores are never constructed.
export function summarySource(root) {
  const { prefix,policy,tests,code }=boundarySource(root);
  const stale=staleSource(root);
  const manager=pinned(root,'compaction/CompactionManager','be2004441405ca5b6104a81a6d92158c1030958c');
  const branch=pinned(root,'compaction/BranchSummarizer','2c8c0f225bc9411c366bbfc254cb436601c8293e');
  for(const excerpt of [lines(policy,445,448),lines(manager,209,214),lines(branch,113,116)]) {
    assert(excerpt.includes('buildHistorySummary('));
  }
  const body=[code,stale.code,lines(policy,955,1026),lines(policy,1072,1076)].join('\n');
  return {prefix,policy,tests,body};
}
