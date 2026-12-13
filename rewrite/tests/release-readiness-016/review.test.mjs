import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {checksums} from '../preview-gaps/verify.mjs';
import {verify,identityBlockers,legacyPick,compareManifest,comparePair} from './review.mjs';

const file=n=>readFileSync(new URL(n,import.meta.url));
const old={id:'top.wkbin.tianxuan',version:'0.46.0',code:62,
  signers:['df6311da433ecb52767d7c6201530eb21fcba47dbd1e6884af32486596768519']};
// The following higher version/code are test values, not a release proposal.
const example={...old,version:'0.46.1',code:63};
const fakeCert='12'.repeat(32);
const pair=()=>['dcd02aa','a99442f'].map(id=>{
  const load=n=>file('../../build-evidence/ide-preview-'+id+'/'+n);
  return {apk:JSON.parse(load('apk-checks.json')),delta:JSON.parse(load('apk-delta.json')),
    inputs:checksums(load('aot-inputs.sha256')),source:checksums(load('source.sha256')),
    entries:checksums(load('apk-entries.sha256')),tests:load('test-results.tsv').toString().trimEnd().split('\n').slice(1)};
});

test('reconciled evidence is a negative upgrade verdict, not a new device or signing result',()=>{
  assert.deepEqual(verify(),{status:'not-a-stable-update',conflicts:[
    'application-id','current-signer','non-increasing-code','non-newer-version'],
    legacySourceFilesChecked:0,archiveHashesChecked:false,externalXmlChecked:false,
    signaturesReverifiedByThisProgram:false,candidateDeviceChecked:false,stablePromotionApproved:false,fullParity:false});
});

test('same id, same certificate, higher code and newer version are independent conditions',()=>{
  assert.deepEqual(identityBlockers(old,example),[]);
  for (const [delta,reason] of [
    [{id:old.id+'.rewrite'},'application-id'],[{signers:[fakeCert]},'current-signer'],
    [{code:62},'non-increasing-code'],[{code:7},'non-increasing-code'],
    [{version:'0.1.6'},'non-newer-version'],[{version:old.version},'non-newer-version'],
  ]) assert.deepEqual(identityBlockers(old,{...example,...delta}),[reason]);
  assert.deepEqual(identityBlockers({...old,version:'0.9.0'},{...example,version:'0.10.0'}),[]);
  assert.deepEqual(identityBlockers(old,{...example,version:'1.0.0'}),[]);
});

test('the two-archive comparison does not guess other channels or missing signer identities',()=>{
  for (const delta of [{signers:[]},{signers:[fakeCert,...old.signers]},{signers:['']},{signers:[null]},
    {code:'63'},{code:0},{code:1.1},{version:'v0.46.1'},{version:'0.46.1-workbench'},{version:null}])
    assert.throws(()=>identityBlockers(old,{...example,...delta}));
});

test('a single eligible asset is chosen by the legacy name stage, not approved for installation',()=>{
  const stable='TianXuan-v0.46.0-arm64.apk', preview='TianXuan-rewrite-0.1.6.apk';
  assert.equal(legacyPick('0.46.0',[stable,stable+'.sha256','unsigned.apk']),stable);
  assert.equal(legacyPick('0.46.0',[preview]),preview);
  assert.equal(legacyPick('0.46.0',['unsigned.apk','notes.md']),null);
  assert.equal(legacyPick('0.46.0',[]),null);
});

test('stable CI filename and older multi-asset preference differ; fallback has no direct APK',()=>{
  const stable='TianXuan-v0.46.0-arm64.apk', preview='TianXuan-rewrite-0.1.6.apk';
  const preferred='TianXuan-arm64-v0.46.0.apk';
  for (const names of [[stable,preview],[preview,stable],[stable,stable]]) assert.equal(legacyPick('0.46.0',names),null);
  assert.equal(legacyPick('0.46.0',[stable,preferred,preview]),preferred);
  assert.equal(legacyPick('0.46.0',[preview,preferred.toUpperCase()]),preferred.toUpperCase());
  assert.equal(legacyPick('0.46.0',[preferred,preferred]),null);
  assert.equal(legacyPick('0.46.1',[preview,preferred]),null);
});

test('name model refuses URLs, paths and release claims outside this synthetic scope',()=>{
  for (const entries of [['https://example.invalid/a.apk'],['../a.apk'],['a.apk?x'],[''],[null]])
    assert.throws(()=>legacyPick('0.46.0',entries));
});

test('version-only manifest projection rejects a changed launcher, permissions, flags or earlier binary',()=>{
  const raw=file('../preview-gaps/aapt2-014.txt').toString();
  const actual=raw.replace('1b)=5','1b)=7').replaceAll('"0.1.4"','"0.1.6"');
  const rows=compareManifest(actual,raw);
  assert.equal(rows['activity:LAUNCHER']['android:launchMode'],'1');
  assert.equal(rows['uses-permission:android.permission.INTERNET'],undefined);
  for (const f of [raw,actual.replaceAll('FlutterActivity','MainActivity'),
    actual.replaceAll('NOT_EXPORTED_PERMISSION','INTERNET'),actual.replace('10280)=false','10280)=true')])
    assert.throws(()=>compareManifest(f,raw));
  assert.throws(()=>compareManifest(actual,raw.replaceAll('FlutterActivity','MainActivity')));
});

test('unchanged launch, workspace adapter, Android and Rust evidence must not drift',()=>{
  const [a,b]=pair();comparePair(a,b);
  for (const [name,d] of Object.entries(b.source)) {
    if (!/^(?:tablet_app\/(?:android\/|lib\/|test\/|diagnostics\/|pubspec\.lock$)|rust\/)/.test(name)) continue;
    b.source[name]='drift';assert.throws(()=>comparePair(a,b));b.source[name]=d;
  }
});

test('identical apk length does not erase the actual archive and ZIP boundary',()=>{
  const [a,b]=pair();
  assert.equal(a.apk.apkBytes,b.apk.apkBytes);
  assert.notEqual(a.apk.apkSha256,b.apk.apkSha256);
  for (const key of Object.keys(b.entries)) {
    const copy=structuredClone(b);
    copy.entries[key]=key==='AndroidManifest.xml'||key.endsWith('/libapp.so')?a.entries[key]:'new';
    assert.throws(()=>comparePair(a,copy));
  }
  for (const patch of [{signerCertificateSha256:fakeCert},{apkSha256:a.apk.apkSha256}])
    assert.throws(()=>comparePair(a,{...b,apk:{...b.apk,...patch}}));
  assert.throws(()=>comparePair(a,{...b,entries:{...b.entries,'assets/webchat/index.html':'addition'}}));
});

test('no prior checks disappear, no non-pass row can be counted',()=>{
  const [a,b]=pair();
  assert.equal(new Set(b.tests).size,248);
  for (const key of a.tests) assert.throws(()=>comparePair(a,{...b,tests:b.tests.filter(k=>k!==key)}));
  assert.throws(()=>comparePair(a,{...b,tests:[...b.tests,'not-tested']}));
});

test('explicit pair only; no channel override, publishing, tool execution or implicit device',()=>{
  const path=fileURLToPath(new URL('./review.mjs',import.meta.url));
  for (const flags of [['--preview',path],['--original',path],['--original',path,'--preview',path],
    ['--xml016',path],['--legacy-source',path],['--xml016',path,'--xml016',path],
    ['--promote','yes'],['--device','auto'],['--tools',path],['--force',path],['--original']])
    assert.throws(()=>verify(flags));
});
