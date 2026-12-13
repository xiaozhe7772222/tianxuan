// Node.js 24+, standard library only. Records are not executable instructions.
// Anchors are reviewed commits, not replacement production-signing guarantees.
import {createHash} from 'node:crypto';
import {lstatSync, readFileSync, readdirSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {isDeepStrictEqual as equal} from 'node:util';

const product = 'top.wkbin.tianxuan.rewrite';
const certificate = '82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250';
const rust = 'libtianxuan_android_bridge.so';
const jni = 'tablet_app/android/app/src/main/jniLibs/arm64-v8a/' + rust;
const anchors = [
  ['0.1.0', 1, 'a2a50c66750283a10e0cba3739885bec6ba24db6', '2b3a54034bd9e1d0509847575529a835d573a384f466543a963ab6647cb7450e', null],
  ['0.1.1', 2, '895827d5e097f2a771037740a4d1eb7b21cdd9a3', 'f8603efb5e4057f801e6d1455906e8751bc24b269b13122a39cf212702181999', 90],
  ['0.1.2', 3, '6140ce3309bfcc20ec9027d4497aacad75346d90', 'a5fb8741388cfff804f1efbe4b2536f8d4b1f3024e960be06472be64a63ef9fc', 100],
  ['0.1.3', 4, '5edcdc0e342a4a1d804b4ac64fcf599199ae45df', 'd0aa0e39ffb9c8f33022d0aa9e37a15d4e7ba9a12642ce75400354ed36e874fe', 105],
].map(([version, code, commit, digest, sources]) => ({
  version, code, commit, digest, sources, folder: 'ide-preview-' + commit.slice(0,7),
}));
export const evidence = fileURLToPath(new URL('../../build-evidence/', import.meta.url));
const sha = b => createHash('sha256').update(b).digest('hex');
const check = (ok, reason) => { if (!ok) throw new Error(reason); };
const exact = (actual, expected, reason) => check(equal(actual, expected), reason);
const lines = text => {
  check(text.endsWith('\n') && !text.includes('\r'), 'invalid line endings');
  return text.slice(0,-1).split('\n');
};

export function ledger(text, reused = false) {
  const out = new Map();
  for (const row of lines(text)) {
    const match = /^([0-9a-f]{64})  (.+)$/u.exec(row);
    check(match, 'invalid digest record');
    const [,digest,name] = match;
    const path = reused ? name.replace(/^\.\.\/ide-preview-a2a50c6\//,'') : name;
    check((!reused || path !== name) && !/[:\\\x00-\x1f\x7f]/u.test(path)
      && path.split('/').every(p=>p && p!=='.' && p!=='..')
      && !out.has(path), 'invalid or duplicate identifier');
    out.set(path,digest);
  }
  return out;
}

function regular(path, max) {
  const stat = lstatSync(path);
  check(stat.isFile() && stat.size > 0 && stat.size <= max, 'invalid local file');
  const bytes = readFileSync(path);
  check(bytes.length === stat.size, 'file changed during read');
  return bytes;
}

function load(root, anchor) {
  const folder = join(root, anchor.folder);
  check(lstatSync(folder).isDirectory(), 'invalid receipt folder');
  const manifest = regular(join(folder,'RECEIPTS.sha256'), 4096);
  check(sha(manifest)===anchor.digest, 'unknown receipt root');
  const expected = ledger(manifest.toString('utf8'));
  exact(readdirSync(folder).sort(), ['RECEIPTS.sha256',...expected.keys()].sort(), 'receipt file set');
  const raw = new Map();
  for (const [name,h] of expected) {
    check(!name.includes('/'), 'nested receipt');
    const data = regular(join(folder,name), 1024*1024);
    check(sha(data)===h, 'receipt bytes');
    raw.set(name, data.toString('utf8'));
  }
  return raw;
}

export function difference(oldEntries, newEntries) {
  const keys = [...new Set([...oldEntries.keys(), ...newEntries.keys()])].sort();
  const result = {added: [], removed: [], changed: [], unchangedCount: 0};
  for (const key of keys) {
    if (!oldEntries.has(key)) result.added.push(key);
    else if (!newEntries.has(key)) result.removed.push(key);
    else if (oldEntries.get(key)!==newEntries.get(key)) result.changed.push(key);
    else result.unchangedCount++;
  }
  return result;
}

// Bind the summary to every native output, Flutter asset and incoming AOT file.
function contents(raw, anchor, checkData, entries) {
  const staged = ledger(raw.get(anchor.sources ? 'staged-inputs.sha256' : 'pinned-inputs.sha256'));
  exact(staged.size, anchor.sources ? 11 : 48, 'staged input count');
  exact(entries.size, checkData.zipEntries, 'entry count');
  const libraries = checkData.nativeLibraries;
  exact(Object.keys(libraries).sort(), ['libapp.so','libflutter.so',rust], 'native set');
  exact([...entries.keys()].filter(k=>k.endsWith('.so')).sort(),
    Object.keys(libraries).map(k=>'lib/arm64-v8a/'+k).sort(), 'native paths');
  for (const [name,lib] of Object.entries(libraries)) {
    exact(entries.get('lib/arm64-v8a/'+name),lib.apkSha256,'native hash');
    check(lib.loadAlignmentBytes.length>0 && lib.loadAlignmentBytes.every(n=>n>=16384 && n%16384===0),'ELF alignment');
  }
  exact(libraries[rust].bridgeExports,['tianxuan_bridge_abi_version','tianxuan_task_transition'],'bridge exports');
  exact(staged.get(jni),libraries[rust].sourceSha256,'bridge source');
  exact(staged.get('aot/arm64-v8a/app.so'),libraries['libapp.so'].sourceSha256,'AOT source');
  const assets = [...entries].filter(([k])=>k.startsWith('assets/flutter_assets/'));
  exact(assets.length,checkData.flutterAssetsExact,'asset count');
  exact(assets.length,8,'known asset count');
  for (const [name,h] of assets) exact(staged.get('aot/'+name.slice(7)),h,'asset hash');
  check(staged.has('aot/.last_build_id') && ![...entries.keys()].some(n=>n.endsWith('.last_build_id')),'build ID isolation');
}

function dependencies(raw,anchor,first) {
  if (!anchor.sources) return;
  const reused = ledger(raw.get('reused-inputs.sha256'), true);
  exact(reused.size,4,'shared ledgers');
  for (const [name,h] of reused) exact(sha(first.get(name)),h,'shared input hash');
  const sources = ledger(raw.get('source.sha256'));
  exact(sources.size,anchor.sources,'source count');
  if (anchor.code < 3) return;
  const inputs = ledger(raw.get('aot-inputs.sha256'));
  const local = new Map([...inputs].filter(([k])=>k.startsWith('source/')).map(([k,h])=>[k.slice(7),h]));
  const expected = new Map([...sources].filter(([k])=>k==='tablet_app/pubspec.yaml'
    || /^(?:tablet_app|flutter\/tianxuan_flutter_ui)\/lib\/.*\.dart$/u.test(k)));
  exact(local,expected,'all AOT app and UI sources');
  exact(inputs.size,1200,'AOT ledger count');
  for (const [prefix,count] of [['flutter-sdk/',697],['pub-cache/',488]]) {
    exact([...inputs.keys()].filter(k=>k.startsWith(prefix)).length,count,'AOT external inputs');
  }
  if (anchor.code !== 4) return;
  const tests = lines(raw.get('test-results.tsv'));
  exact(tests.shift(),'suite\tfile\ttest\tresult','test header');
  const seen = new Set(), paths = new Set(), totals = {app:0,diagnostics:0,ui:0};
  for (const line of tests) {
    const [suite,file,name,status,...tail] = line.split('\t');
    const prefix = {app:'tablet_app/test/', diagnostics:'tablet_app/diagnostics/',ui:'flutter/tianxuan_flutter_ui/test/'}[suite];
    check(Object.hasOwn(totals,suite) && file.startsWith(prefix) && sources.has(file) && name && status==='pass' && !tail.length && !seen.has(line),'test record');
    seen.add(line); paths.add(file); totals[suite]++;
  }
  exact(paths,new Set([...sources.keys()].filter(k=>k.endsWith('_test.dart'))),'test source coverage');
  exact(totals,{app:25, diagnostics:2, ui:75},'suite totals');
}

function manifestFields(version,code) {
  const android = 'A: http://schemas.android.com/apk/res/android:';
  return [android+'versionCode(0x0101021b)='+code,
    android+'versionName(0x0101021c)="'+version+'" (Raw: "'+version+'")'];
}

function continuity(raw,anchor,prior,current) {
  const delta = JSON.parse(raw.get('apk-delta.json'));
  const old = manifestFields(prior.version,prior.code);
  const next = manifestFields(anchor.version,anchor.code);
  const changes = difference(prior.entries,current.entries);
  exact(delta, {
    oldApkSha256:prior.apkSha256, newApkSha256:current.apkSha256,
    samePreviewSigner:true, compared:'uncompressed APK entries by exact path and SHA-256',
    ...changes, aapt2ManifestChanges:old.map((before,i)=>({before,after:next[i]})),
  }, 'APK transition');
  return changes;
}

// Read only reviewed ledger names. Do not glob the caller's project. No
// symlink is accepted at the supplied root, intermediate names or file.
function localFiles(root, files) {
  check(lstatSync(root).isDirectory(), 'invalid local input root');
  for (const [name,h] of files) {
    let path = root;
    const parts = name.split('/');
    for (const part of parts.slice(0,-1)) {
      path = join(path,part);
      check(lstatSync(path).isDirectory(), 'invalid local subdirectory');
    }
    const data = regular(join(path,parts.at(-1)),16*1024*1024);
    exact(sha(data), h, 'local input mismatch');
  }
  return files.size;
}

function localInputs(raw, anchor, sources, staged) {
  const mixed = !anchor.sources;
  const blobs = ledger(raw.get(mixed ? 'pinned-inputs.sha256' : 'staged-inputs.sha256'));
  const artifacts = new Map([...blobs].filter(([k])=>k===jni || k.startsWith('aot/')));
  exact(artifacts.size,11,'artifact count');
  const files = mixed ? new Map([...blobs].filter(([k])=>!artifacts.has(k))) : ledger(raw.get('source.sha256'));
  check(files.has('tablet_app/pubspec.yaml') && files.has('tablet_app/lib/main.dart'), 'missing application source');
  exact(files.size,anchor.sources ?? 37,'recorded input files');
  return {
    sourceRows:files.size,
    sourceScope:mixed ? 'selected-inputs' : 'four-tracked-subtrees',
    localSourcesChecked:sources.has(anchor.version) ? localFiles(sources.get(anchor.version),files) : 0,
    localStagedChecked:staged.has(anchor.version) ? localFiles(staged.get(anchor.version),artifacts) : 0,
  };
}

export function verifyChain(root=evidence, {apks=new Map(),sources=new Map(),staged=new Map()}={}) {
  check(lstatSync(root).isDirectory(), 'invalid receipt root');
  for (const list of [apks,sources,staged]) {
    for (const version of list.keys()) check(anchors.some(a=>a.version===version),'unknown version');
  }
  const report = [];
  let first, prior;
  for (const anchor of anchors) {
    const raw = load(root, anchor);
    first ??= raw;
    const details = JSON.parse(raw.get('apk-checks.json'));
    const {sourceCommit,apkSha256,apkBytes,packageBadging}=details;
    exact(sourceCommit,anchor.commit,'source commit');
    exact(details.signerCertificateSha256,certificate,'preview signer record');
    exact(details.signature,'Android Debug (v2), one signer','preview signature record');
    check(details.zipalign16KiB===true,'archive alignment record');
    check(packageBadging[0].startsWith("package: name='"+product+"' versionCode='"+anchor.code+
      "' versionName='"+anchor.version+"' "), 'package identity');
    exact(packageBadging.filter(s=>s.startsWith('uses-permission')),
      ["uses-permission: name='"+product+".DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION'"], 'preview permissions');
    check(packageBadging.includes("native-code: 'arm64-v8a'") && packageBadging.includes("minSdkVersion:'29'")
      && packageBadging.includes("targetSdkVersion:'37'"), 'platform');
    const tasks = lines(raw.get('final-tasks.txt'));
    exact(tasks[0],'Gradle --offline: loopback namespace verified','offline record');
    check(tasks.some(line=>line.startsWith('BUILD SUCCESSFUL in ')), 'build result');
    for (const task of ['lintVitalRelease','minifyReleaseWithR8','validateSigningRelease','assembleRelease']) {
      check(tasks.some(line=>['> Task :app:'+task,'> Task :app:'+task+' UP-TO-DATE'].includes(line)), 'missing task');
    }
    const entries = ledger(raw.get('apk-entries.sha256'));
    contents(raw,anchor,details,entries);
    dependencies(raw,anchor,first);
    const current = {...anchor,apkSha256,entries};
    const delta = prior ? continuity(raw,anchor,prior,current) : null;
    if (apks.has(anchor.version)) {
      const data = regular(apks.get(anchor.version),apkBytes);
      check(data.length===apkBytes && sha(data)===apkSha256, 'APK mismatch');
    }
    report.push({version:anchor.version,code:anchor.code,sourceCommit,...localInputs(raw,anchor,sources,staged),
      apkSha256,apkBytes,archiveHashChecked:apks.has(anchor.version),entries:entries.size,delta});
    prior=current;
  }
  return {product,recordedCertificate:certificate,receipts:report};
}

if (import.meta.main ?? (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url))) {
  try {
    const apks=new Map(), sources=new Map(), staged=new Map();
    const flags = new Map([['--apk',apks],['--source',sources],['--staged',staged]]);
    const args=process.argv.slice(2);
    for (let i=0; i<args.length; i+=3) {
      const [option,version,path] = args.slice(i,i+3);
      const list = flags.get(option);
      check(list && version && path && !list.has(version), 'expected --apk, --source or --staged VERSION PATH once');
      list.set(version,path);
    }
    console.log(JSON.stringify(verifyChain(evidence,{apks,sources,staged}),null,2));
  } catch (error) {
    console.error(error?.code ? 'Unable to read local evidence or APK' : error.message);
    process.exitCode=1;
  }
}
