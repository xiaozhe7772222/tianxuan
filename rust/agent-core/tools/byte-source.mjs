import assert from 'node:assert/strict';
import { lines, pinned } from './kotlin-offline.mjs';
import { boundarySource } from './boundary-source.mjs';
import { staleSource } from './stale-source.mjs';

// Pinned DTOs, earlier overlays and payload accounting only.
export function byteSource(root) {
  const { prefix,policy,tests,code }=boundarySource(root);
  const stale=staleSource(root);
  const assembler=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
  assert(lines(assembler,219,220).includes('ContextWindowPolicy.enforceRequestByteBudget('));
  assert(lines(assembler,242,246).includes('ContextWindowPolicy.shrinkApiMessagesToByteBudget('));
  const body = [
    code, stale.code, lines(policy,22,24), lines(policy,661,700), lines(policy,866,877),
    lines(policy,33,37), lines(policy,798,831), lines(policy,857,864),
  ].join('\n');
  return { prefix, policy,tests,body };
}
