import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import {
  assetBoundary, checksums, compareLedger, compareSources, options,
  parseAapt, readEvidence, verify, verifyEvidence,
} from './verify.mjs';

const fresh = readEvidence;
const sha = b => createHash('sha256').update(b).digest('hex');
const fail = (name, change) => test(name, () => {
  const bundle = fresh();
  change(bundle.snapshot,bundle);
  assert.throws(() => verifyEvidence(bundle));
});

test('default checks the frozen documents, not unpublished sources, local APKs or devices', () => {
  const summary = verify();
  assert.equal(summary.parityClaim,false);
  assert.equal(summary.deviceChecked,false);
  assert.equal(summary.ledgerBlobsChecked,0);
  assert.deepEqual(Object.values(summary.sourceFilesChecked),[0,0,0]);
  assert.deepEqual(summary.archivesChecked,[]);
  assert.deepEqual(summary.history.map(i=>i.deviceEvidence),
    ['limited-smoke','limited-entry',...Array(3).fill('no-device-proof-in-scope')]);
});

test('all compiled attributes are consumed, not only the primary app manifest', () => {
  const {dumps} = fresh();
  const a = parseAapt(dumps['aapt2-legacy.txt'].toString());
  const b = parseAapt(dumps['aapt2-014.txt'].toString());
  assert.deepEqual([a.elements,a.attributes,b.elements,b.attributes],[105,209,29,54]);
  assert.equal(a.rows['activity:LAUNCHER']['intent-filter[2]/data[1]/android:path'],'/mcp');
  assert.equal(b.rows['activity:LAUNCHER']['intent-filter[2]/data[1]/android:path'],undefined);
  assert.equal(a.rows['uses-permission:android.permission.READ_EXTERNAL_STORAGE']['android:maxSdkVersion'],'29');
  assert.equal(b.rows.application['android:allowBackup'],'false');
});

test('unknown, duplicate and malformed dump lines do not disappear', () => {
  const b = fresh().dumps['aapt2-014.txt'].toString();
  for (const bad of [b+'  BAD\n',b.replace('  E:','  X:'),b.replace('=5\n','=5\n    A: package="other"\n'),
    b.replace('    A:','  A:'),b.replace(' (Raw: "0.1.4")',' (Raw: "0.1.3")')]) {
    assert.throws(()=>parseAapt(bad));
  }
});

fail('cannot replace a source field with a merged literal',(s) => {
  s.android.rows.find(r=>r.id==='activity:LAUNCHER').legacySource[0].fields['android:launchMode']='2';
});
fail('cannot count debug or profile INTERNET as release',(s) => {
  s.android.rows.find(r=>r.id.endsWith(':android.permission.INTERNET')).previewApk={'android:name':'android.permission.INTERNET'};
});
fail('cannot drop a nested declaration or redundant device check',(s) => {
  delete s.android.rows.find(r=>r.id==='provider:androidx.startup.InitializationProvider').legacyApk['meta-data[1]/android:name'];
});
fail('cannot reseal a modified launchMode against the frozen review',(s,b) => {
  const p = 'aapt2-014.txt';
  b.dumps[p]=Buffer.from(b.dumps[p].toString().replace('launchMode(0x0101001d)=1','launchMode(0x0101001d)=2'));
  s.android.previewDump.dumpSha256=sha(b.dumps[p]);
});
fail('static parity cannot be promoted into a repository-wide completion percentage',(s) => {
  s.scope.coveragePercentage=100;
  s.scope.parityClaim=true;
});
fail('launcher role is not full host recovery',(s) => {
  s.startup.rows.find(r=>r.id==='interrupted-session').claim='passed';
});
fail('cannot drop a conditional launch path',(s) => {
  s.startup.rows = s.startup.rows.filter(r=>r.id!=='oauth-callback');
});
fail('an explicit SDK minor version is not a decoded package result',(s) => {
  s.buildAxes.find(a=>a.field==='compileSdkMinor').evidenceScope='source-and-both-manifests';
});
fail('two 4 KiB LOAD segments stay visible on the original side',(s) => {
  s.abi.release.find(r=>r.path.endsWith('/libtermux.so')).loadAlignmentBytes=[16384,16384];
});
fail('a static JNI short-name difference cannot become successful runtime binding',(s) => {
  s.abi.jni.checks[0].match=true;
});
fail('pre-strip input is not the final native APK digest',(s) => {
  const n=s.abi.preview014['libtianxuan_android_bridge.so'];
  n.apkSha256=n.sourceSha256;
});
fail('task policy cannot be substituted for PTY exports',(s) => {
  s.abi.preview014['libtianxuan_android_bridge.so'].bridgeExports.push('openAndExec');
});
fail('two startup checks do not replace 64 source policy edges',(s) => {
  delete s.policy.states[7].allows.RUNNING;
});
fail('no hidden changes to policy expectations',(s) => {
  s.policy.states[6].allows.RUNNING=1;
});
fail('Node staging scripts are not Flutter AOT inputs',(s) => {
  s.target.selected['tablet_app/tool/stage-native.mjs'].role='aot-input';
});
fail('standalone TypeScript changes are not a preview route receipt',(s) => {
  s.webchat.routes[1].previewProof='passed';
});
fail('client maxChars must not be attributed to the ignored server field',(s) => {
  s.webchat.routes.find(x=>x.clientMethod==='GET' && x.path.endsWith('/workspaces/file')).legacyHandlerFields.push('query:maxChars');
});
fail('cannot insert optional workspace into the earlier Conversation declaration',(s) => {
  s.webchat.dto.legacy.interfaces.Conversation.workspace={type:'string',optional:true};
});
test('rejects legacy assets, branch assets, renamed bytes and extra web assets', () => {
  const w=fresh().snapshot.webchat;
  for (const a of w.assets) for (const x of [a.legacyApk,a.separateBundle]) {
    assert.throws(()=>assetBoundary({[x.path]:'0'.repeat(64)},w));
    assert.throws(()=>assetBoundary({'res/other':x.sha256},w));
  }
  for (const p of ['assets/webchat/data','elsewhere/client.MJS','custom.HTML']) {
    assert.throws(()=>assetBoundary({[p]:'1'.repeat(64)},w));
  }
});
fail('0.1.1 does not inherit an older save or an actual quick-open selection',(s) => {
  s.history[1].device.observed.push('quick-open-selection','fixture-edit-save-close-reopen-same-process');
});
fail('no synthetic or preflight result becomes an observed 0.1.4 interaction',(s) => {
  s.device014.observedSteps=[...s.device014.requiredSteps];
});
fail('no input after losing safe focus',(s) => {
  s.device014.noInputIf=s.device014.noInputIf.filter(x=>x!=='other-app-foreground');
});
fail('sample counters are not privileges',(s) => {
  s.device014.counterScope='host-authorization';
});
fail('two same-size packages still have different identities',(s) => {
  assert.equal(s.history[2].bytes,s.history[3].bytes);
  [s.history[2].sha256,s.history[3].sha256]=[s.history[3].sha256,s.history[2].sha256];
});
test('every referenced receipt, manifest and contract byte seal is required', () => {
  const bundle=fresh();
  const buffers=[bundle.contract,...Object.values(bundle.dumps),...bundle.receipts.flatMap(Object.values)];
  assert.equal(buffers.length,24);
  for (const b of buffers) {
    b[0]^=1;
    try { assert.throws(()=>verifyEvidence(bundle)); } finally { b[0]^=1; }
  }
  verifyEvidence(bundle);
});
test('duplicate rows, non-relative paths and unknown versions are not accepted', () => {
  const h='1'.repeat(64);
  for (const p of ['../x','a/../b','/root','a//b','a\\b','a:b','a\tb']) {
    assert.throws(()=>checksums(Buffer.from(h+'  '+p+'\n')));
  }
  assert.throws(()=>checksums(Buffer.from((h+'  a\n').repeat(2))));
  for (const a of [['--apk','0.1.5','x'],['--apk','0.1.4'],['--apk','0.1.4','x','--apk','0.1.4','y'],
    ['--ledger','a','--ledger','b'],['--device','actual'],['--preview-source','--ledger']]) {
    assert.throws(()=>options(a));
  }
});
test('optional local sources require bytes and Git blob, optional APK requires the right size and digest', () => {
  const {snapshot:s,dumps}=fresh();
  const name='aapt2-014.txt';
  const b=dumps[name];
  const row={bytes:b.length,sha256:sha(b),
    oid:createHash('sha1').update('blob '+b.length+'\0').update(b).digest('hex')};
  const dir=fileURLToPath(new URL('.',import.meta.url));
  assert.equal(compareSources(dir,{[name]:row}),1);
  assert.throws(()=>compareSources(dir,{[name]:{...row,oid:'0'.repeat(40)}}));
  assert.throws(()=>compareSources(dir,{[name]:{...row,sha256:'0'.repeat(64)}}));
  assert.throws(()=>compareSources(dir,{'../preview-gaps/aapt2-014.txt':row}));
  assert.throws(()=>compareLedger(b,s));
  assert.throws(()=>verify(['--apk','0.1.4',dir+name]));
});
