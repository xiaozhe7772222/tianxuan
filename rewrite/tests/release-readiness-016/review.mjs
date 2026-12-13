// Review of two immutable archives. No subprocesses, signing, URL or device handling.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {lstatSync,realpathSync,readFileSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {
  checksums,parseAapt,readEvidence,verifyEvidence,compareLedger,assetBoundary,
} from '../preview-gaps/verify.mjs';

const same=assert.deepEqual;
const sha=b=>createHash('sha256').update(b).digest('hex');
const base=fileURLToPath(new URL('../../',import.meta.url));
const originalCert='df6311da433ecb52767d7c6201530eb21fcba47dbd1e6884af32486596768519';
const currentXml='5378a7a3c946183c1580f7d391afbbc7475667b1d9ed03852c4db6c0d4185145';
const legacyNotes='55c76db205b4a445a53bfcf55c22ca5921bdefb1a5820ae665c51a52da237550';
const read=(file,max=2**20)=>{
  const p=resolve(file), st=lstatSync(p);
  assert(realpathSync(p)===p && st.isFile() && st.size>0 && st.size<=max);
  const b=readFileSync(p);
  assert(b.length===st.size && lstatSync(p).ctimeMs===st.ctimeMs);
  return b;
};

// Only the checked stable x.y.z subset. This is not the Android package manager.
export function identityBlockers(old,next) {
  const tuple=v=>{
    assert(typeof v==='string' && /^[0-9]{1,9}\.[0-9]{1,9}\.[0-9]{1,9}$/.test(v));
    return v.split('.').map(Number);
  };
  for (const app of [old,next]) {
    assert(typeof app.id==='string' && app.id && Number.isSafeInteger(app.code) && app.code>0);
    assert(Array.isArray(app.signers) && app.signers.length===1 &&
      typeof app.signers[0]==='string' && /^[a-f0-9]{64}$/.test(app.signers[0]));
  }
  const a=tuple(old.version), b=tuple(next.version);
  const first=b.findIndex((n,i)=>n!==a[i]);
  return [
    ...(next.id===old.id?[]:['application-id']),
    ...(next.signers[0]===old.signers[0]?[]:['current-signer']),
    ...(next.code>old.code?[]:['non-increasing-code']),
    ...(first>=0 && b[first]>a[first]?[]:['non-newer-version']),
  ];
}

// UpdateManifestParser.kt:30–37. Synthetic ASCII names only; valid URLs assumed.
// Picking an asset does not establish its package, signature, contents or installability.
export function legacyPick(latest,names) {
  assert(typeof latest==='string' && /^\d+\.\d+\.\d+$/.test(latest));
  assert(Array.isArray(names) && names.every(n=>typeof n==='string' && /^[A-Za-z0-9_.-]+$/.test(n)));
  const eligible=names.filter(n=>/\.apk$/i.test(n) && !/unsigned/i.test(n));
  if (eligible.length===1) return eligible[0];
  const preferred=eligible.filter(n=>n.toLowerCase()==='tianxuan-arm64-v'+latest+'.apk');
  return preferred.length===1?preferred[0]:null;
}

function receipt(short,pin) {
  const p=join(base,'build-evidence/ide-preview-'+short), index=read(join(p,'RECEIPTS.sha256'));
  assert.equal(sha(index),pin);
  const files={};
  for (const [name,h] of Object.entries(checksums(index))) {
    assert(/^[a-zA-Z0-9.-]+$/.test(name));
    const bytes=read(join(p,name));assert.equal(sha(bytes),h);files[name]=bytes;
  }
  return {
    apk:JSON.parse(files['apk-checks.json']),delta:JSON.parse(files['apk-delta.json']),
    inputs:checksums(files['aot-inputs.sha256']),source:checksums(files['source.sha256']),
    entries:checksums(files['apk-entries.sha256']),tests:files['test-results.tsv'].toString().trimEnd().split('\n').slice(1),
  };
}

export function comparePair(a,b) {
  const paths=Object.keys(a.entries);
  same(paths.sort(),Object.keys(b.entries).sort());
  assert.equal(paths.length,64);
  same(paths.filter(n=>a.entries[n]!==b.entries[n]),['AndroidManifest.xml','lib/arm64-v8a/libapp.so']);
  same([b.delta.oldApkSha256,b.delta.newApkSha256,b.delta.unchangedCount,b.delta.samePreviewSigner],
    [a.apk.apkSha256,b.apk.apkSha256,62,true]);
  assert.equal(a.apk.signerCertificateSha256,b.apk.signerCertificateSha256);
  assert.notEqual(a.apk.apkSha256,b.apk.apkSha256);
  const protectedPaths=source=>Object.fromEntries(Object.entries(source).filter(([n])=>
    /^(?:tablet_app\/(?:android\/|lib\/|test\/|diagnostics\/|pubspec\.lock$)|rust\/)/.test(n)));
  same(protectedPaths(a.source),protectedPaths(b.source));
  assert.equal(Object.keys(a.source).filter(n=>n.startsWith('tablet_app/android/')).length,21);
  for (const item of a.tests) assert(b.tests.includes(item));
  assert(b.tests.every(item=>item.endsWith('\tpass')));
}

function projected(old) {
  return old.replace('versionCode(0x0101021b)=5','versionCode(0x0101021b)=7')
    .replace('="0.1.4" (Raw: "0.1.4")','="0.1.6" (Raw: "0.1.6")');
}

export function compareManifest(text,old) {
  // Actual Build Tools 37.0.0 dump of 0.1.6 was measured independently, not saved twice.
  assert.equal(sha(text),currentXml);
  assert.equal(text,projected(old));
  return parseAapt(text).rows;
}

function inspectSource(root,ledger) {
  const names=['app/src/main/AndroidManifest.xml','app/build.gradle.kts','gradle.properties',
    '.github/workflows/release.yml','ops/verify_signed_release.py','ops/gen-manifest.sh',
    'docs/releases/v0.46.0.md','app/src/main/assets/release_notes.md','gradle/libs.versions.toml',
    'gradle/wrapper/gradle-wrapper.properties',
    'build-logic/convention/src/main/kotlin/top/wkbin/tianxuan/buildlogic/KotlinAndroid.kt',
    ...['MainActivity','TianXuanApplication','WorkflowLaunchReceipt'].map(n=>'app/src/main/java/top/wkbin/tianxuan/'+n+'.kt'),
    ...['UpdateApkIdentity','UpdateManifestParser','UpdateTransfer','AppUpdateManager']
      .map(n=>'core/network/src/main/java/top/wkbin/tianxuan/core/network/'+n+'.kt')];
  const tracked=new Map(ledger.files.map(r=>[r.path,r.oid]));
  for (const n of names) {
    const b=read(join(root,n));
    assert.equal(createHash('sha1').update('blob '+b.length+'\0').update(b).digest('hex'),tracked.get(n));
    if (n.endsWith('.md')) assert.equal(sha(b),legacyNotes);
  }
  return names.length;
}

export function verify(args=[]) {
  const options=new Map();
  for (let i=0;i<args.length;i+=2) {
    const [k,v]=args.slice(i,i+2);
    assert(['--legacy-source','--original','--preview','--xml016'].includes(k) && !options.has(k) &&
      typeof v==='string' && v && !v.startsWith('--'));
    options.set(k,v);
  }
  assert.equal(options.has('--original'),options.has('--preview'));
  const previous=readEvidence(), s=previous.snapshot;
  verifyEvidence(previous);
  const ledger=read(join(base,'migration/tracked-paths.json'));
  compareLedger(ledger,s);
  const legacySourceFilesChecked=options.has('--legacy-source')?
    inspectSource(options.get('--legacy-source'),JSON.parse(ledger)):0;
  const p14=receipt('11eac7c','297025ebb759ff771adc0fb6009c5fff32d9423b34befcc945d3d78b00916abb');
  const p15=receipt('dcd02aa','0c33d39fedfcfd1173d08764dff5e9c1e1b5a4ff3a3da12586222cf227278a4f');
  const p16=receipt('a99442f','9660fbe2051c0256bde81993ac9384d81533975d69812ae48abec3ab18b6f5c1');
  comparePair(p14,p15);comparePair(p15,p16);
  same([p14.tests.length,p15.tests.length,p16.tests.length],[148,190,248]);
  assert.equal(p15.apk.apkBytes,p16.apk.apkBytes);
  assetBoundary(p16.entries,s.webchat);
  assert(!Object.hasOwn(p16.entries,'assets/release_notes.md'));
  for (const suffix of ['syntax_lexer','syntax_editing']) {
    const n='flutter/tianxuan_flutter_ui/lib/src/'+suffix+'.dart';
    assert(!p15.inputs['source/'+n] && p16.inputs['source/'+n] && p16.inputs['source/'+n]===p16.source[n]);
  }
  const oldRows=parseAapt(previous.dumps['aapt2-legacy.txt'].toString()).rows;
  const xml14=previous.dumps['aapt2-014.txt'].toString();
  const xml=options.has('--xml016')?read(options.get('--xml016')).toString():projected(xml14);
  const newRows=compareManifest(xml,xml14);
  const identity=(r,cert)=>({id:r.manifest.package,version:r.manifest['android:versionName'],
    code:Number(r.manifest['android:versionCode']),signers:[cert]});
  const old=identity(oldRows,originalCert), current=identity(newRows,p16.apk.signerCertificateSha256);
  const conflicts=identityBlockers(old,current);
  same(conflicts,['application-id','current-signer','non-increasing-code','non-newer-version']);
  assert.equal(oldRows['activity:LAUNCHER']['android:name'],'top.wkbin.tianxuan.MainActivity');
  assert.equal(newRows['activity:LAUNCHER']['android:name'],'io.flutter.embedding.android.FlutterActivity');
  const checks=options.has('--original');
  if (checks) for (const [name,length,digest] of [
    ['--original',s.baseline.apk.bytes,s.baseline.apk.sha256],
    ['--preview',p16.apk.apkBytes,p16.apk.apkSha256],
  ]) {
    const bytes=read(options.get(name),length);
    assert.equal(bytes.length,length);assert.equal(sha(bytes),digest);
  }
  return {status:'not-a-stable-update',conflicts,legacySourceFilesChecked,archiveHashesChecked:checks,
    externalXmlChecked:options.has('--xml016'),signaturesReverifiedByThisProgram:false,
    candidateDeviceChecked:false,stablePromotionApproved:false,fullParity:false};
}

if (import.meta.main) {
  try {console.log(JSON.stringify(verify(process.argv.slice(2))));}
  catch {console.log(JSON.stringify({status:'input-mismatch'}));process.exitCode=1;}
}
