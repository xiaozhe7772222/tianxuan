// Explicit, optional local replay of the default finite differential scripts.
// No special output mode (in particular, no --catalog), Gradle, or app launch.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { evidence } from './context-evidence.mjs';

const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/check-context-fixtures.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const path=name=>fileURLToPath(new URL('../'+name,import.meta.url));
let total=0;
for (const {step,script,fixture} of evidence) {
  const output=execFileSync(process.execPath,[path(script),root,lib],{
    env:{PATH:process.env.PATH, LANG:'C.UTF-8'},maxBuffer:32*1024*1024,
  });
  const expected=readFileSync(path(fixture));
  assert(output.equals(expected),'Fixture mismatch: '+fixture);
  total+=output.length;
  console.log('R'+step+'\t'+fixture+'\t'+output.length+' bytes identical');
}
console.log(evidence.length+' fixtures; '+total+' bytes identical');
