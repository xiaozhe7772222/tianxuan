import { lines } from './kotlin-offline.mjs';
import { domain } from './message-source.mjs';
import { folds } from './folding-source.mjs';

// Collect only pure historical DTOs, accounting, cut-point and pairing logic.
export function boundarySource(root) {
  const { registry, policy, body, tests } = folds(root);
  const dto = domain(root);
  const code = [
    body, lines(policy,64,82), lines(policy,88,88), lines(policy,283,299),
    lines(policy,501,628), lines(policy,884,912), lines(policy,918,953),
  ].join('\n');
  return { prefix: dto.src + '\n' + registry, code, tests, policy };
}
