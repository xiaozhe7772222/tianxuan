// Node 24, offline, no subprocesses. All inputs are read-only and bounded.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { lstatSync, readFileSync, realpathSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';

const HERE = fileURLToPath(new URL('.', import.meta.url));
const SNAPSHOT = 'b28759707038688012466d49d061196d430b34a2df1572914d060aff843ef9ce';
const sha = b => createHash('sha256').update(b).digest('hex');
const oid = b => createHash('sha1').update('blob ' + b.length + '\0').update(b).digest('hex');
const enc = b => new TextDecoder('utf-8', {fatal:true}).decode(b);
const parse = b => JSON.parse(enc(b));
const keys = o => Object.keys(o);
const size = o => keys(o).length;
const unique = a => assert.equal(new Set(a).size, a.length, 'duplicate item');
const same = assert.deepEqual;
const digest = h => assert.match(h, /^[0-9a-f]{64}$/);
const counts = list => Object.fromEntries(Object.entries(Object.groupBy(list, x => x)).map(([k,v]) => [k,v.length]));

function local(file, limit = 2 ** 20) {
  const p = resolve(file);
  const st = lstatSync(p);
  assert(st.isFile() && !st.isSymbolicLink() && st.size <= limit && realpathSync(p) === p, 'expected a fixed regular file');
  const b = readFileSync(p);
  assert.equal(b.length, st.size);
  return b;
}
function pathOK(p) {
  assert(!/[\\:\p{Cc}]/u.test(p) && !p.split('/').some(x => !x || x === '.' || x === '..'), 'unsafe relative path');
}
export function checksums(b) {
  const text = enc(b);
  assert(text.endsWith('\n') && !text.includes('\r'));
  const rows = text.slice(0,-1).split('\n').map(line => {
    const m = /^([0-9a-f]{64})  (.+)$/.exec(line);
    assert(m, 'invalid sha256 row');
    pathOK(m[2]);
    return [m[2], m[1]];
  });
  unique(rows.map(([p]) => p));
  return Object.fromEntries(rows);
}

// This parser accepts only the fixed aapt2 37.0.0 xmltree subset below.
// Attribute strings are not decoded into equivalent enum or resource values.
export function parseAapt(text) {
  const source = text.split('\n');
  assert.equal(source.pop(), '');
  assert.equal(source.shift(),'N: android=http://schemas.android.com/apk/res/android (line=2)');
  const stack = [];
  let root, attributes = 0, elements = 0;
  for (const line of source) {
    const tag = /^( +)E: ([\w-]+) \(line=\d+\)$/.exec(line);
    if (tag) {
      const indent = tag[1].length;
      while (stack.length && stack.at(-1).indent >= indent) stack.pop();
      const node = {indent, tag:tag[2], attrs:{}, children:[]};
      if (stack.length) {
        assert.equal(indent, stack.at(-1).indent + 4);
        stack.at(-1).children.push(node);
      } else {
        assert(!root && node.tag === 'manifest' && indent === 2);
        root = node;
      }
      elements++;
      stack.push(node);
      continue;
    }
    const m = /^( +)A: (http:\/\/schemas\.android\.com\/apk\/res\/android:)?([\w-]+)(?:\(0x[0-9a-f]+\))?=(.+)$/.exec(line);
    assert(m && stack.length && m[1].length === stack.at(-1).indent + 2, 'unexpected aapt2 line');
    const name = (m[2] ? 'android:' : '') + m[3];
    const attrs = stack.at(-1).attrs;
    assert(!Object.hasOwn(attrs,name) && name !== '__proto__');
    const [value, raw] = m[4].split(' (Raw: ');
    if (raw) assert.equal(raw, value + ')');
    attrs[name] = value.startsWith('"') ? JSON.parse(value) : value;
    assert.equal(typeof attrs[name], 'string');
    attributes++;
  }
  function flatten(n) {
    const map = {...n.attrs}, seen = new Map();
    for (const c of n.children) {
      const i = (seen.get(c.tag) ?? 0) + 1;
      seen.set(c.tag, i);
      for (const [k,v] of Object.entries(flatten(c))) map[c.tag+'['+i+']/'+k] = v;
    }
    return map;
  }
  const rows = {};
  function add(name, fields) {
    assert(!Object.hasOwn(rows,name) && name !== '__proto__');
    rows[name] = fields;
  }
  function put(child, query = false) {
    const fields = flatten(child);
    const named = child.attrs['android:name'];
    const suffix = child.tag === 'activity' && Object.entries(fields).some(([key,v]) =>
      key.endsWith('/category[1]/android:name') && v === 'android.intent.category.LAUNCHER')
      ? 'LAUNCHER' : query && child.tag === 'intent' ? Object.values(fields).join('|') : named;
    add((query ? 'queries/' : '') + child.tag + (suffix ? ':' + suffix : ''), fields);
  }
  add('manifest',root.attrs);
  for (const n of root.children) {
    if (n.tag === 'queries') {
      same(n.attrs, {});
      for (const c of n.children) put(c,true);
    } else if (n.tag === 'application') {
      add('application', n.attrs);
      for (const c of n.children) put(c);
    } else put(n);
  }
  assert.equal(Object.values(rows).reduce((s,x) => s+size(x),0), attributes);
  return {elements, attributes, rows};
}

function androidCheck(android, dumps) {
  const declared = android.rows;
  unique(declared.map(r => r.id));
  const actual = {};
  for (const [key, which] of [['legacyApk','releaseDump'], ['previewApk','previewDump']]) {
    const spec = android[which], raw = dumps[spec.dump];
    assert.equal(sha(raw), spec.dumpSha256, 'aapt2 dump changed');
    const {elements,attributes,rows} = parseAapt(enc(raw));
    same([elements,attributes,size(rows)], [spec.elements,spec.attributes,spec.declarations]);
    same(rows, Object.fromEntries(declared.filter(r => r[key] !== null).map(r => [r.id, r[key]])));
    actual[key] = rows;
  }
  const {legacyApk:legacy, previewApk:preview} = actual;
  const all = new Set([...keys(legacy), ...keys(preview)]);
  same(new Set(declared.map(r => r.id)), all);
  for (const {id,staticDelta} of declared) {
    const classification = !legacy[id] ? 'preview-only' : !preview[id] ? 'release-only' :
      isDeepStrictEqual(legacy[id],preview[id]) ? 'same-literals' : 'changed-literals';
    assert.equal(classification,staticDelta);
  }
  const sourceRows = [...declared.flatMap(r => [...r.legacySource,...r.previewSource]),
    ...Object.values(android.nonReleasePreviewDeclarations).flat()];
  const byFile = Object.groupBy(sourceRows,r => r.path);
  same(keys(byFile).sort(), keys(android.sourceManifests).sort());
  for (const [p,records] of Object.entries(byFile)) {
    const spec = android.sourceManifests[p];
    assert.equal(records.length,spec.declarations);
    assert.equal(records.reduce((n,r) => n + size(r.fields),0),spec.attributes);
  }
  const names = ['uses-permission:','activity:','provider:','service:','receiver:'];
  const summary = rows => names.map(prefix => keys(rows).filter(k => k.startsWith(prefix)).length);
  same(summary(legacy), [21,3,4,15,9]);
  same(summary(preview), [1,1,1,0,1]);
  assert.equal(legacy['activity:LAUNCHER']['android:launchMode'],'2');
  assert.equal(preview['activity:LAUNCHER']['android:launchMode'],'1');
  assert.equal(preview.application['android:name'],'android.app.Application');
  assert.equal(preview['uses-permission:android.permission.INTERNET'], undefined);
  same(android.nonReleasePreviewDeclarations['uses-permission:android.permission.INTERNET']
    .map(x => x.path.split('/').at(-2)).sort(), ['debug','profile']);
  const delta = counts(declared.map(r => r.staticDelta));
  same(delta, {'release-only':57,'preview-only':4,'changed-literals':4,'same-literals':4});
  return delta;
}


// All paths for reads below come from fixed constants after checking the snapshot bytes.
export function readEvidence() {
  const bytes = local(join(HERE,'preview-gaps.json'));
  assert.equal(sha(bytes), SNAPSHOT, 'snapshot digest changed');
  const snapshot = parse(bytes);
  const dumps = Object.fromEntries(['aapt2-014.txt','aapt2-legacy.txt'].map(p => [p,local(join(HERE,p))]));
  const contract = local(join(HERE,'../tablet-014/contract.mjs'));
  const receipts = snapshot.history.map((h,i) => {
    const dir = join(HERE,'../../build-evidence/ide-preview-'+h.commit.slice(0,7));
    const names = ['RECEIPTS.sha256','apk-checks.json','apk-entries.sha256'];
    if (i === 4) names.push('input-check.json','source.sha256','aot-inputs.sha256',
      'staged-inputs.sha256','test-results.tsv','final-tasks.txt');
    return Object.fromEntries(names.map(name => [name,local(join(dir,name))]));
  });
  return {snapshot, dumps, contract, receipts};
}

export function assetBoundary(entries, web) {
  const all = Object.values(entries);
  for (const name of keys(entries)) {
    assert(!/^assets\/webchat\//i.test(name) && !/\.(html|m?js|css)$/i.test(name), 'web entry found');
  }
  for (const pair of web.assets) {
    for (const item of [pair.legacyApk,pair.separateBundle]) {
      assert(!Object.hasOwn(entries,item.path) && !all.includes(item.sha256), 'asset bytes found');
    }
  }
}

const expectedObserved = [
  ['fresh-install-hash','cold-start','policy-loaded-label','fixture-edit-save-close-reopen-same-process'],
  ['same-preview-upgrade-hash','cold-start','policy-loaded-label','quick-open-entry-only','stopped-on-focus-loss'],
  [],[],[]
];
function versionCheck(s, receipts, contract) {
  assert.equal(receipts.length,5);
  assert.equal(s.history.length,5);
  unique(s.history.map(h => h.sha256));
  const d = s.device014;
  assert.equal(oid(contract),d.contractOid);
  same(d.observedSteps,[]);
  assert.equal(d.level,'synthetic-contract-only');
  assert.equal(d.counterScope,'completed-fixture-operations-only');
  same(d.noInputIf,['screen-off','locked','other-app-foreground','unknown-focus','ambiguous-target','session-discontinuity']);
  same(d.requiredSteps,['installed','foreground','entries','runtime','dismiss','finder','filter','pick','reuse',
    'focus','append','compare','editor','save','close','reopen','runtimeAgain','dismissAgain']);
  const latest = s.history.at(-1);
  assert.equal(latest.commit,s.target.commit);
  for (const [i,r] of receipts.entries()) {
    const h = s.history[i];
    same([h.version,h.code,h.sourceCount],['0.1.'+i,i+1,[37,90,100,105,113][i]]);
    assert.equal(h.sourceScope, i === 0 ? 'selected-only' : 'four-trees');
    const manifest = r['RECEIPTS.sha256'];
    assert.equal(sha(manifest),h.receiptSha256);
    const seals = checksums(manifest);
    for (const [name,b] of Object.entries(r)) if (name !== 'RECEIPTS.sha256') {
      assert.equal(sha(b),seals[name], 'receipt changed: '+name);
    }
    const a = parse(r['apk-checks.json']);
    same([a.sourceCommit,a.apkSha256,a.apkBytes,a.zipEntries,a.signerCertificateSha256],
      [h.commit,h.sha256,h.bytes,h.entries,s.target.recordedPreviewCertificateSha256]);
    assert(a.packageBadging[0].startsWith("package: name='"+s.target.packageName+"' versionCode='"+h.code+"' versionName='"+h.version+"' "));
    const entries = checksums(r['apk-entries.sha256']);
    assert.equal(size(entries),64);
    assert.equal(entries['AndroidManifest.xml'],h.manifestSha256);
    const natives = Object.fromEntries(Object.entries(entries).filter(([p]) => p.startsWith('lib/')));
    same(natives,h.nativeEntries);
    assert.equal(size(natives),3);
    for (const [name,v] of Object.entries(a.nativeLibraries)) {
      assert.equal(natives['lib/arm64-v8a/'+name],v.apkSha256);
    }
    for (const n of s.abi.release) {
      assert(!n.exactPathInAnyPreview && !n.exactDigestInAnyPreview);
      assert(!Object.hasOwn(natives,n.path) && !Object.values(natives).includes(n.sha256));
    }
    assetBoundary(entries,s.webchat);
    same(h.webchatPaths,[]);
    same(h.matchingWebchatAssetDigests,[]);
    same(h.device.observed,expectedObserved[i]);
    assert.equal(h.device.level, ['limited-smoke','limited-entry'][i] ?? 'no-device-proof-in-scope');
    if (i<2) assert.equal(s.target.selected[h.device.recordIn014].role,'historical-record');
    else assert.equal(h.device.recordIn014,null);
    if (i===4) same(a.nativeLibraries,s.abi.preview014);
  }
}

function inputCheck(s,r) {
  const gate = parse(r['input-check.json']);
  same([gate.commit,gate.ui,gate.workspace,gate.counts,gate.files,gate.sourceSha256],
    [s.target.commit,s.target.reviewedUI,s.target.reviewedFixture,s.target.treeCounts,113,s.target.sourceManifestSha256]);
  same([gate.testsExecuted,gate.apkBuilt,gate.deviceVerified],[false,false,false]);
  const names = checksums(r['source.sha256']);
  assert.equal(size(names),113);
  assert.equal(sha(r['source.sha256']),s.target.sourceManifestSha256);
  const paths = keys(names);
  for (const [tree,n] of Object.entries(gate.counts)) assert.equal(paths.filter(p => p.startsWith(tree+'/')).length,n);
  for (const outside of s.target.excludedFromSelectedTrees) assert(!paths.some(p => p.startsWith(outside+'/')));
  const inputs = checksums(r['aot-inputs.sha256']);
  same(counts(keys(inputs).map(p => p.split('/')[0])),s.target.aotInputs);
  const aot = keys(inputs).filter(p => p.startsWith('source/'));
  for (const p of aot) {
    assert.equal(s.target.selected[p.slice(7)].role,'aot-input');
    assert.equal(inputs[p],names[p.slice(7)]);
  }
  for (const [p,row] of Object.entries(s.target.selected)) {
    assert.equal(names[p],row.sha256);
    assert.equal(row.role === 'aot-input', aot.includes('source/'+p));
    if (p.endsWith('.mjs')) assert.equal(row.role,'js-tool');
  }
  const staged = checksums(r['staged-inputs.sha256']);
  assert.equal(staged['aot/arm64-v8a/app.so'],s.abi.preview014['libapp.so'].sourceSha256);
  assert.equal(staged['tablet_app/android/app/src/main/jniLibs/arm64-v8a/libtianxuan_android_bridge.so'],
    s.abi.preview014['libtianxuan_android_bridge.so'].sourceSha256);
  const results = enc(r['test-results.tsv']).trimEnd().split('\n');
  assert.equal(results.shift(),'suite\tfile\ttest\tresult');
  unique(results);
  same(counts(results.map(row => {
    const [suite,file,name,result,...extra] = row.split('\t');
    assert(name && names[file] && result === 'pass' && !extra.length);
    return suite;
  })),s.target.recordedOfflinePasses);
  for (const task of ['minifyReleaseWithR8','lintVitalRelease','stripReleaseDebugSymbols']) {
    assert(enc(r['final-tasks.txt']).split('\n').includes('> Task :app:'+task));
  }
}

function integrations(s) {
  const {startup,policy,abi,webchat:web} = s;
  assert.equal(startup.rows.length,54);
  unique(startup.rows.map(r => r.id));
  for (const r of startup.rows) {
    assert(s.baseline.selected[startup.sourceFiles[r.source]]);
    assert(r.lines[0]>0 && r.lines[1]>=r.lines[0] && r.missingEvidence);
    assert.equal(r.claim,'no-equivalent-host-proof');
    assert(startup.facets[r.previewFacet].paths.every(p => Object.hasOwn(s.target.selected,p)));
  }
  unique(s.buildAxes.map(r => r.field));
  assert.equal(s.buildAxes.length,27);
  for (const axis of s.buildAxes) {
    assert(s.baseline.selected[axis.legacyPath] && s.target.selected[axis.previewPath]);
  }
  assert.equal(abi.release.length,10);
  unique(abi.release.map(n => n.path));
  const loads = abi.release.flatMap(n => n.loadAlignmentBytes);
  assert.equal(loads.length,29);
  assert.equal(loads.filter(a => a === 16384).length,27);
  assert.equal(loads.filter(a => a === 4096).length,2);
  assert.equal(abi.release.filter(n => n.source?.match).length,6);
  for (const n of abi.release) {
    if (n.source && !n.source.member) assert.equal(s.baseline.selected[n.source.path].sha256,n.sha256);
    if (Math.min(...n.loadAlignmentBytes)<16384) assert.equal(n.path,'lib/arm64-v8a/libtermux.so');
  }
  for (const n of Object.values(abi.preview014)) {
    assert(n.loadAlignmentBytes.every(a => [65536,16384].includes(a)));
  }
  assert.equal(abi.jni.checks.length,7);
  unique(abi.jni.checks.map(r => r.method));
  for (const j of abi.jni.checks) {
    assert.equal(j.declaredShortName.replace('_tianxuan_', '_taixu_'),j.observedShortName);
    assert(!j.match && j.declaredShortName !== j.observedShortName);
  }
  same(abi.preview014['libtianxuan_android_bridge.so'].bridgeExports,
    ['tianxuan_bridge_abi_version','tianxuan_task_transition']);
  const states = policy.states;
  assert.equal(states.length,8);
  unique(states.map(r => r.name));
  for (const [i,r] of states.entries()) {
    assert.equal(r.code,i);
    same(keys(r.allows), states.map(s => s.name));
    assert(Object.values(r.allows).every(k => k===0 || k===1));
  }
  same(policy.startupPredicates.map(({fromCode,toCode,expected}) => {
    assert.equal(states[fromCode].allows[states[toCode].name], expected);
    return [fromCode,toCode,expected];
  }), [[0,1,1],[6,1,0]]);
  same(web.assets.map(x => x.type),['.html','.js','.css']);
  for (const a of web.assets) {
    same(a.previewPaths,[]);
    same(a.previewDigestHits,[]);
    assert.equal(a.legacySource, 'app/src/main/'+a.legacyApk.path);
    assert.equal(a.separateSource, 'app/src/main/'+a.separateBundle.path);
    assert.equal(s.baseline.selected[a.legacySource].sha256,a.legacyApk.sha256);
    assert.equal(web.sources[a.separateSource].sha256,a.separateBundle.sha256);
    assert.notEqual(a.legacyApk.sha256,a.separateBundle.sha256);
  }
  assert.equal(web.routes.length,15);
  unique(web.routes.map(r => r.clientMethod+' '+r.path));
  for (const r of web.routes) {
    assert.equal(r.previewProof,'not-established');
    assert(s.baseline.selected[r.legacyHandler.path] && web.sources[r.separateClient.path]);
    assert(r.delta && r.path.startsWith('/webchat/api/'));
  }
  for (const [p,row] of Object.entries(web.sources)) {
    const old = s.baseline.selected[p];
    assert.equal(row.fromBaseline, old ? (old.oid === row.oid ? 'identical':'modified') : 'added');
  }
  const {legacy,separate} = web.dto;
  const copy = structuredClone(separate);
  same(copy.interfaces.Conversation.workspace,{optional:true,type:'string'});
  delete copy.interfaces.Conversation.workspace;
  same(copy,legacy);
  assert.equal(size(legacy.interfaces),14);
  assert.equal(size(legacy.aliases),4);
  assert.equal(size(web.dto.legacyGateway),3);
  for (const row of [...s.android.rows,...startup.rows,...s.buildAxes,...abi.release,...web.routes,
      ...web.assets,web.routing,abi.jni,s.android.resourceFields,s.policy,s.device014]) {
    assert(Object.hasOwn(s.nextChecks,row.nextCheck) && s.nextChecks[row.nextCheck]);
  }
}


export function verifyEvidence({snapshot:s,dumps,contract,receipts}) {
  assert.equal(s.schema,'tianxuan.preview-gap-snapshot.v1');
  same([s.scope.parityClaim,s.scope.coveragePercentage,s.scope.deviceTestPerformed,s.scope.buildPerformed,s.scope.networkUsed],
    [false,null,false,false,false]);
  const bags = [s.baseline.selected,s.target.selected,s.webchat.sources];
  same(bags.map(size),[70,46,38]);
  for (const bag of bags) for (const [path,row] of Object.entries(bag)) {
    pathOK(path);
    digest(row.sha256);
    assert.match(row.oid,/^[0-9a-f]{40}$/);
    assert(Number.isSafeInteger(row.bytes) && row.bytes>=0);
  }
  const manifestComparison = androidCheck(s.android,dumps);
  versionCheck(s,receipts,contract);
  inputCheck(s,receipts.at(-1));
  integrations(s);
  // Also seal prose, source references, nulls, unmeasured states, field order and omissions.
  assert.equal(sha(JSON.stringify(s,null,2)+'\n'),SNAPSHOT,'frozen review changed');
  return {
    status:'frozen-gap-records-consistent',parityClaim:false,deviceChecked:false,
    compiledManifestKeys:s.android.rows.length,manifestComparison,
    launchChecks:s.startup.rows.length,buildAxes:s.buildAxes.length,
    releaseNativeEntries:s.abi.release.length,previewNativeEntries:size(s.abi.preview014),
    webchatRoutes:s.webchat.routes.length,webchatAssetPairs:s.webchat.assets.length,
    history:s.history.map(h => ({version:h.version,deviceEvidence:h.device.level})),
  };
}

export function compareLedger(b,s) {
  assert.equal(sha(b),s.baseline.ledgerSha256,'wrong ledger bytes');
  const ledger = parse(b);
  same([ledger.baselineCommit,ledger.gitTree,ledger.fileCount,ledger.files.length,ledger.parityClaim],
    [s.baseline.commit,s.baseline.tree,s.baseline.ledgerCount,1860,false]);
  const index = new Map(ledger.files.map(r => [r.path,r.oid]));
  assert.equal(index.size,1860);
  for (const [path,row] of Object.entries(s.baseline.selected)) assert.equal(index.get(path),row.oid);
  return size(s.baseline.selected);
}

export function compareSources(dir,bag) {
  for (const [path,row] of Object.entries(bag)) {
    pathOK(path);
    const b = local(join(dir,path),row.bytes);
    assert.equal(b.length,row.bytes);
    assert.equal(sha(b),row.sha256,'sha256: '+path);
    assert.equal(oid(b),row.oid,'git blob: '+path);
  }
  return size(bag);
}

export function options(args) {
  const input = {}, apks = {};
  for (let i=0; i<args.length;) {
    const flag = args[i++];
    if (flag === '--apk') {
      const version = args[i++], file = args[i++];
      assert(/^(?:v0\.46\.0|0\.1\.[0-4])$/.test(version) && file && !file.startsWith('--'));
      assert(!Object.hasOwn(apks,version));
      apks[version]=file;
    } else {
      assert(['--ledger','--legacy-source','--preview-source','--webchat-source'].includes(flag));
      const file = args[i++];
      assert(file && !file.startsWith('--') && !Object.hasOwn(input,flag));
      input[flag]=file;
    }
  }
  return {input,apks};
}

export function verify(args=[]) {
  const {input,apks} = options(args);
  const evidence = readEvidence(), s = evidence.snapshot;
  const result = verifyEvidence(evidence);
  const sourceFilesChecked = {};
  const sources = {
    '--legacy-source':s.baseline.selected,'--preview-source':s.target.selected,'--webchat-source':s.webchat.sources,
  };
  for (const [key,bag] of Object.entries(sources)) {
    sourceFilesChecked[key.slice(2)] = input[key] ? compareSources(input[key],bag) : 0;
  }
  const ledgerBlobsChecked = input['--ledger'] ? compareLedger(local(input['--ledger']),s) : 0;
  const archivesChecked = [];
  for (const [version,path] of Object.entries(apks)) {
    const record = version === 'v0.46.0' ? s.baseline.apk : s.history.find(row => row.version === version);
    const b = local(path,record.bytes);
    assert.equal(b.length,record.bytes,'wrong APK size');
    assert.equal(sha(b),record.sha256,'wrong APK digest');
    archivesChecked.push(version);
  }
  return {...result, ledgerBlobsChecked,sourceFilesChecked,archivesChecked};
}

if (import.meta.main) {
  try { console.log(JSON.stringify(verify(process.argv.slice(2)))); }
  catch (e) {
    // Do not dump user paths, local bytes or private data on failure.
    const msg = e?.code === 'ERR_ASSERTION' && !e.generatedMessage ? e.message.split('\n')[0] : 'invalid arguments or evidence';
    console.error('Gap validation failed: '+msg);
    process.exitCode=1;
  }
}
