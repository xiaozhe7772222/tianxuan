import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {
  copyFileSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync,
  symlinkSync, truncateSync, writeFileSync,
} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {spawnSync} from 'node:child_process';
import {difference, evidence, ledger, verifyChain} from './verify-preview-chain.mjs';

const folders = ['a2a50c6','895827d','6140ce3','5edcdc0'].map(id => 'ide-preview-' + id);
const latest = folders.at(-1);
const script = fileURLToPath(new URL('./verify-preview-chain.mjs',import.meta.url));

function area(t) {
  const path = mkdtempSync(join(tmpdir(),'tx-preview-receipts-'));
  t.after(() => rmSync(path,{recursive:true,force:true}));
  return path;
}

function copyEvidence(t) {
  const root = area(t);
  for (const name of folders) {
    const src = join(evidence,name);
    const dst = join(root,name);
    mkdirSync(dst);
    const table = readFileSync(join(src,'RECEIPTS.sha256'),'utf8');
    // Never accept ledger paths as traversal instructions.
    for (const file of ['RECEIPTS.sha256',...ledger(table).keys()]) {
      assert.ok(!file.includes('/'));
      copyFileSync(join(src,file),join(dst,file));
    }
  }
  return root;
}

test('receipt-only checks never claim to have read binary or source inputs', () => {
  const result = verifyChain();
  assert.equal(result.product,'top.wkbin.tianxuan.rewrite');
  assert.deepEqual(result.receipts.map(r=>r.code),[1,2,3,4]);
  assert.deepEqual(result.receipts.map(r=>r.sourceRows),[37,90,100,105]);
  assert.equal(result.receipts[0].sourceScope,'selected-inputs');
  assert.equal(result.receipts[2].apkBytes,result.receipts[3].apkBytes);
  assert.notEqual(result.receipts[2].apkSha256,result.receipts[3].apkSha256);
  for (const row of result.receipts) {
    assert.equal(row.archiveHashChecked,false);
    assert.equal(row.localStagedChecked,0);
    assert.equal(row.localSourcesChecked,0);
    assert.equal(row.entries,64);
    if (row.code>1) assert.deepEqual(row.delta,{
      added:[],removed:[],changed:['AndroidManifest.xml','lib/arm64-v8a/libapp.so'],unchangedCount:62,
    });
  }
});

test('all four manifest roots and all 36 of their leaves are individually bound', t => {
  const root = copyEvidence(t);
  let count = 0;
  for (const folder of folders) {
    const dir = join(root,folder);
    const names = ledger(readFileSync(join(dir,'RECEIPTS.sha256'),'utf8'));
    for (const name of ['RECEIPTS.sha256',...names.keys()]) {
      const file = join(dir,name);
      const original = readFileSync(file);
      const changed = Buffer.from(original);
      changed[0] ^= 1;
      writeFileSync(file,changed);
      assert.throws(()=>verifyChain(root),/unknown receipt root|receipt bytes/);
      writeFileSync(file,original);
      count++;
    }
  }
  assert.equal(count,40);
  assert.equal(verifyChain(root).receipts.length,4);
});

test('rehashing a changed leaf into a replacement manifest does not repin the checker', t => {
  const dir = copyEvidence(t);
  const path = join(dir,latest,'test-results.tsv');
  const table = join(dir,latest,'RECEIPTS.sha256');
  const edited = readFileSync(path,'utf8').replace('\tpass\n','\tfail\n');
  const digest = createHash('sha256').update(edited).digest('hex');
  writeFileSync(path,edited);
  writeFileSync(table,readFileSync(table,'utf8').replace(/^[a-f0-9]{64}  test-results\.tsv$/m,digest+'  test-results.tsv'));
  assert.throws(()=>verifyChain(dir),/unknown receipt root/);
});

test('extra or missing evidence is rejected', t => {
  const dir = copyEvidence(t);
  const extraneous = join(dir,latest,'unexpected.txt');
  writeFileSync(extraneous,'x');
  assert.throws(()=>verifyChain(dir),/receipt file set/);
  renameSync(extraneous,join(dir,'unrelated'));
  renameSync(join(dir,latest,'source.sha256'),join(dir,'missing'));
  assert.throws(()=>verifyChain(dir),/receipt file set/);
});

test('symlinked receipt is refused even when it points to the original bytes', t => {
  const dir = copyEvidence(t);
  const name = join(dir,latest,'source.sha256');
  const target = join(dir,'unchanged');
  renameSync(name,target);
  symlinkSync(target,name);
  assert.throws(()=>verifyChain(dir),/invalid local file/);
});

test('unknown versions are refused before opening a local file', () => {
  for (const key of ['apks','sources','staged']) {
    assert.throws(()=>verifyChain(evidence,{[key]:new Map([['0.1.9','never-opened']])}),/unknown version/);
  }
});

test('same-length wrong APK and a short file are not a verified version', t => {
  const dir = area(t);
  const file = join(dir,'placeholder.apk');
  const options = {apks:new Map([['0.1.3',file]])};
  writeFileSync(file,'x');
  assert.throws(()=>verifyChain(evidence,options),/APK mismatch/);
  truncateSync(file,17843978);
  assert.throws(()=>verifyChain(evidence,options),/APK mismatch/);
});

test('caller-selected source and staging directories are checked and cannot redirect through links', t => {
  const dir = area(t);
  const target = join(dir,'alternate');
  mkdirSync(target);
  symlinkSync(target,join(dir,'aot'));
  assert.throws(()=>verifyChain(evidence,{staged:new Map([['0.1.2',dir]])}),/invalid local subdirectory/);
  symlinkSync(target,join(dir,'flutter'));
  assert.throws(()=>verifyChain(evidence,{sources:new Map([['0.1.2',dir]])}),/invalid local subdirectory/);
});

test('ledger rejects ambiguous, duplicate and malformed records', () => {
  const hash = '0'.repeat(64);
  const row = name=>hash+'  '+name+'\n';
  for (const name of ['../x','..','/x','C:/x','x\\y','x/y/','./z','x//y','a\tb','a\0b']) {
    assert.throws(()=>ledger(row(name)),/invalid/);
  }
  for (const bad of [row('item').trim(),row('item')+row('item'),row('item').replace('00','XY'),row('item').replace('\n','\r\n')]) {
    assert.throws(()=>ledger(bad),/invalid/);
  }
  assert.throws(()=>ledger(row('../ide-preview-a2a50c6/../x'),true),/invalid/);
  assert.throws(()=>ledger(row('mirror.sha256.tsv'),true),/invalid/);
});

test('deltas distinguish additions, removals, content changes and stable entries', () => {
  const before = new Map([['gone',1],['same',2],['b',3],['a',1]]);
  const after = new Map([['new',1],['same',2],['b',4],['a',2]]);
  assert.deepEqual(difference(before,after),{added:['new'],removed:['gone'],changed:['a','b'],unchangedCount:1});
});

test('CLI rejects incomplete and repeated arguments without printing caller-supplied paths', () => {
  for (const args of [['--apk','0.1.3'],['--unknown','0.1.3','private-file'],['--apk','0.1.3','private-file','--apk','0.1.3','private-file']]) {
    const p = spawnSync(process.execPath,[script,...args],{encoding:'utf8'});
    assert.equal(p.status,1);
    assert.equal(p.stdout,'');
    assert.doesNotMatch(p.stderr,/private-file/);
  }
});
