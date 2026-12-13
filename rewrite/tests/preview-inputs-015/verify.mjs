// Narrow, read-only input check for dcd02aa. No checkout, fetch, package or device action.
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {lstatSync, realpathSync} from 'node:fs';
import {resolve} from 'node:path';
import {REVIEW as previous, inspectSource, parseTree} from '../preview-inputs/verify-inputs.mjs';

const UI = 'flutter/tianxuan_flutter_ui';
const ROOTS = [UI, 'tablet_app', 'rust/agent-core', 'rust/android-bridge'];
const APP = ['tablet_app/lib', 'tablet_app/test', 'tablet_app/diagnostics'];
const NOTE = 'tablet_app/PREVIEW_0.1.5.zh-CN.md';
const PUB = 'tablet_app/pubspec.yaml';
export const REVIEW = Object.freeze({
  commit:'dcd02aa81b62c27e18b6c8481f6bd4b52a484100',
  ui:'46e338dd21976bee1b270bd7c69d202c9e6a2440',
  workspace:'b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa',
  version:'0.1.5+6',
});
const TREES = new Map([
  [previous.commit,'41eb218392eb16b46877aba20e9af62a05aff8fbaa24fead5b3d7b48fbfb0ccd'],
  [REVIEW.commit,'dfd440f8cebfb19a8806bed35fc92ec13f200466a08710550ed66ab4eb97a6fd'],
]);
const MODIFIED = ['README.md','docs/ide-state-audit.md','lib/src/editor_viewport.dart',
  'lib/src/ide_shell.dart','lib/src/workspace_views.dart'];
const ADDED = ['lib/src/file_matches.dart','lib/src/in_file_search.dart',
  'lib/src/line_navigation.dart','lib/src/source_lines.dart','test/file_matches_test.dart',
  'test/in_file_search_state_test.dart','test/in_file_search_test.dart','test/lf_coordinates_test.dart',
  'test/line_navigation_state_test.dart','test/line_navigation_test.dart','test/source_lines_test.dart'];
const uiChanges = [...MODIFIED,...ADDED].map(p => UI+'/'+p).sort();
const sha = b => createHash('sha256').update(b).digest('hex');
const under = (p,roots) => roots.some(r => p.startsWith(r+'/'));
const same = (a,b) => a?.mode === b?.mode && a?.oid === b?.oid;
class Blocked extends Error {}
function check(ok,reason) { if (!ok) throw new Blocked(reason); }

function readTree(repo,commit,roots) {
  const git = (...args) => execFileSync('git', [
    '--no-optional-locks','--no-lazy-fetch','--no-replace-objects',
    '-c','protocol.allow=never','-c','core.hooksPath=/dev/null','-c','core.fsmonitor=false',
    '-C',repo,...args,
  ], {
    timeout:15000, maxBuffer:4*1024*1024, stdio:['ignore','pipe','pipe'],
    env:{PATH:process.env.PATH, LC_ALL:'C', GIT_NO_LAZY_FETCH:'1', GIT_ALLOW_PROTOCOL:'none',
      GIT_CONFIG_GLOBAL:'/dev/null', GIT_CONFIG_NOSYSTEM:'1', GIT_OPTIONAL_LOCKS:'0',
      GIT_NO_REPLACE_OBJECTS:'1', GIT_TERMINAL_PROMPT:'0'},
  });
  check(git('cat-file','-t',commit).equals(Buffer.from('commit\n')),'not-commit');
  const raw = git('ls-tree','-rz','--full-tree',commit,'--',...roots);
  if (TREES.has(commit)) check(sha(raw) === TREES.get(commit), 'pinned-tree');
  return parseTree(raw,roots);
}

export function composition(base,now,ui,workspace) {
  for (const [approved,roots] of [[ui,[UI]],[workspace,APP]]) {
    for (const p of new Set([...now.keys(),...approved.keys()])) {
      if (under(p,roots)) check(same(now.get(p),approved.get(p)),'review-drift');
    }
  }
  const expected = new Set([...uiChanges,PUB,NOTE]);
  const additions = new Set([...ADDED.map(p => UI+'/'+p),NOTE]);
  for (const p of new Set([...base.keys(),...now.keys()])) {
    const a = base.get(p), b = now.get(p);
    if (same(a,b)) continue;
    check(expected.delete(p) && b?.mode === '100644','protected-change');
    check(additions.has(p) === !a,'wrong-change-kind');
  }
  check(expected.size===0,'missing-change');
  return {ui:[...uiChanges], workspace:[], notes:[NOTE]};
}

export function options(args) {
  check(args.length===4,'arguments');
  const paths = {};
  for (let i=0; i<4; i+=2) {
    const flag = args[i], value = args[i+1];
    check(['--repo','--source'].includes(flag) && !Object.hasOwn(paths,flag)
      && value && !value.startsWith('--') && !value.includes('\0'),'arguments');
    paths[flag] = resolve(value);
  }
  return {repo:paths['--repo'],source:paths['--source']};
}

export function inspect(args) {
  const {repo,source} = options(args);
  check(realpathSync(repo)===repo && lstatSync(repo).isDirectory(),'repository');
  const base = readTree(repo,previous.commit,ROOTS);
  const now = readTree(repo,REVIEW.commit,ROOTS);
  const changes = composition(base,now,readTree(repo,REVIEW.ui,[UI]),readTree(repo,REVIEW.workspace,APP));
  const checked = inspectSource(source,now,REVIEW.version);
  const value = {status:'candidate-source-consistent',commit:REVIEW.commit,version:REVIEW.version,
    ui:REVIEW.ui,workspace:REVIEW.workspace,files:now.size,...checked,changes,
    testsExecuted:false,apkBuilt:false,deviceVerified:false};
  check(sha(JSON.stringify(value)+'\n') === '7505c8a86376fb8a9c3cbd02df612f5fc417da5f71dcc80ddefe2fdc6800ed80',
    'not-the-reviewed-input-record');
  return value;
}

if (import.meta.main) {
  try { console.log(JSON.stringify(inspect(process.argv.slice(2)))); }
  catch (error) {
    console.log(JSON.stringify({status:'blocked',reason:error instanceof Blocked ? error.message : 'invalid-local-input'}));
    process.exitCode = 1;
  }
}
