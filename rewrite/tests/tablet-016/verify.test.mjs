import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync,readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {BUILD,STEPS,VISUAL,ORIGINAL,STOP_GATES,ready,view} from './contract.mjs';
import {BUILD as OLD,SEED,STEPS as prior} from '../tablet-015/contract.mjs';
import {inspect as oldInspect} from '../tablet-015/verify.mjs';
import {inspect,run} from './verify.mjs';

const hash=b=>createHash('sha256').update(b).digest('hex');
const bytes=name=>readFileSync(new URL(name,import.meta.url));
const fixture=name=>bytes('./fixtures/'+name+'.ndjson');
const full=()=>fixture('complete').toString().trimEnd().split('\n').map(l=>JSON.parse(l));
const wire=list=>Buffer.from(list.map(o=>JSON.stringify(o)).join('\n')+'\n');
const check=list=>inspect(wire(list));
const reject=list=>assert.throws(()=>check(list));
const stop=(row,gate)=>Object.assign(row,{gate,state:'stop',observation:null,operation:null,postGate:null,footer:null});
const fail=(row,reason)=>Object.assign(row,{state:'failed',observation:{reason},postGate:null,footer:null});
const sight=(row,source)=>Object.assign(row,{source,observation:view(source)});

// Synthetic, in-memory format tests only. These are neither saved nor submitted as real observations.
function shaped(method='reviewed-crop') {
  const [h,...events]=full();
  h.origin='physical-tablet';
  h.run=hash('synthetic format').slice(0,32);
  const current=ready(hash('process').slice(0,16),hash('example').slice(0,16));
  for (const e of events) {
    e.timeUtc=e.timeUtc.replace('2000-01-04','2026-01-01');
    e.run=h.run;
    e.source=e.seq===1?'package-check':e.seq===2?'device-state':'ui-automator';
    e.proof=hash('synthetic observation '+e.seq);
    if (e.gate) e.gate={...current};
    if (e.postGate) e.postGate={...current};
    if (VISUAL.includes(e.step)) sight(e,method);
  }
  return [h,...events];
}

test('same bytes in length do not mean same build, same version, or same evidence',()=>{
  assert.equal(OLD.apkBytes,BUILD.apkBytes);
  assert.notEqual(OLD.apkSha256,BUILD.apkSha256);
  assert.equal(OLD.signerSha256,BUILD.signerSha256);
  assert.equal(inspect(fixture('previous-version')).reason,'wrong-identity');
  assert.throws(()=>oldInspect(fixture('complete')));
  assert.throws(()=>inspect(bytes('../tablet-015/fixtures/complete.ndjson')));
  for (const key of Object.keys(BUILD)) {
    const rows=full();rows[0].candidate[key]=null;reject(rows);
  }
  for (const k of ['versionName','versionCode','apkSha256','signerSha256']) {
    const rows=full();rows[1].observation[k]=k==='signerSha256'?hash('other'):OLD[k];
    assert.equal(check(rows.slice(0,2)).state,'blocked');
    reject(rows);
  }
});

test('pinned source and AOT include the editing controller and lexer, not color observations',()=>{
  const lines=bytes('../../build-evidence/ide-preview-a99442f/aot-inputs.sha256').toString().split('\n');
  assert.equal(lines.length,1209);
  for (const [name,digest] of [
    ['syntax_lexer','6772d7bc34aee1de536e8fda1d2429518e2ca2a80ce12c589a788dfcbbd36876'],
    ['syntax_editing','1bd6cdbd624f6bf03c4af53213c70d28b6736aeaf7d6286a4726705d9c3cdfa7'],
  ]) assert(lines.includes(digest+'  source/flutter/tianxuan_flutter_ui/lib/src/'+name+'.dart'));
  assert.equal(hash(SEED),ORIGINAL);
  assert.deepEqual([[0,2],[3,7],[25,47]].map(([a,b])=>SEED.slice(a,b)),['fn','main','"TianXuan IDE preview"']);
  assert.equal(SEED.slice(35,38),'IDE');
  assert.equal(SEED.length,52);
});

test('all shipped records are synthetic or static and make no independent claims',async()=>{
  const names=readdirSync(new URL('./fixtures/',import.meta.url));
  assert.equal(names.length,5);
  for (const name of names) {
    const {result:r,code}=await run([bytes('./fixtures/'+name)]);
    assert.equal(code,2);
    assert.equal(r.status,name==='static-only.ndjson'?'static-only':'synthetic-only');
    for (const key of ['independentlyVerifiedDevice','independentlyVerifiedColor','permissionsVerified',
      'fullParity','signatureReverified','saveVerified','archiveHashChecked']) assert.equal(r[key],false);
    assert.equal(r.coverageInRecord.userReportedBoth,false);
  }
});

test('all old search observations retained, exact current app and front activity required',()=>{
  assert.deepEqual(STEPS.slice(6,14),prior.slice(5,13));
  for (const change of [{activity:'other'},{model:'other'},{existingTabs:1},{sdk:35},{abi:'x86'}]) {
    const rows=full();Object.assign(rows[2].observation,change);reject(rows);
  }
  for (let n=1;n<STEPS.length;n++) {
    const r=check(full().slice(0,n+1));
    assert.equal(r.nextUnrecorded,STEPS[n].step);
    assert.equal(r.coverageInRecord.menuBrightLabel,false);
    assert.equal(r.coverageInRecord.visualPairRecorded,n===15);
    assert.equal(r.coverageInRecord.searchAndCleanSelection,n>=14);
  }
});

test('11 inherited no-input states stop before every action and before both visual checks',()=>{
  assert.equal(Object.keys(STOP_GATES).length,11);
  for (const [reason,gate] of Object.entries(STOP_GATES)) for (let i=1;i<=16;i++) {
    const rows=full().slice(0,i+1);stop(rows[i],gate);
    assert.equal(check(rows).reason,reason);
    rows[i].operation={kind:'tap',control:'编辑器选项'};
    reject(rows);
  }
  const r=inspect(fixture('lost-before-search'));
  assert.equal(r.nextUnrecorded,'find');
  assert.equal(r.inputEventsInRecord,3);
  assert.equal(r.reason,'other-app');
});

test('focus, session and isolated example must hold on both sides, including passive observations',()=>{
  for (let i=3;i<=16;i++) for (const key of ['gate','postGate']) {
    const rows=full();
    rows[i][key]=null;reject(rows);
    rows[i][key]=STOP_GATES['other-app'];reject(rows);
    rows[i][key]=ready('other-process','first-example');reject(rows);
    rows[i][key]=ready('first-process','other-example');reject(rows);
  }
  const rows=full();stop(rows[6],STOP_GATES.locked);reject(rows);
});

test('accessibility-only evidence never proves color even after the expected bright label',async()=>{
  const r=inspect(fixture('accessibility-only'));
  assert.equal(r.state,'missing-visual-evidence');
  assert.equal(r.coverageInRecord.menuBrightLabel,true);
  assert.equal(r.coverageInRecord.searchAndCleanSelection,true);
  assert.equal(r.coverageInRecord.visualPairRecorded,false);
  assert.deepEqual(r.coverageInRecord.missingVisualSteps,VISUAL);
  const a=await run([wire(shaped('ui-automator'))]);
  assert.equal(a.code,2);assert.equal(a.result.status,'missing-visual-evidence');
  for (const i of [6,15]) {
    const rows=shaped();
    sight(rows[i],'ui-automator');
    assert.deepEqual(check(rows).coverageInRecord.missingVisualSteps,[rows[i].step]);
    rows[i].observation.colors=view('reviewed-crop').colors;
    reject(rows);
    rows[i].observation=view('reviewed-crop');
    reject(rows);
    fail(rows[i],'wrong-colors');reject(rows.slice(0,i+1));
  }
});

test('cropped review, independent reviewer and direct user report remain distinct',()=>{
  for (const method of ['reviewed-crop','reviewer-visual','user-visual']) {
    const result=check(shaped(method)), c=result.coverageInRecord;
    assert.equal(result.status,'archive-required');
    assert.equal(c.userReportedBoth,method==='user-visual');
    assert.equal(c.reviewedCropCount,method==='reviewed-crop'?2:0);
    assert.equal(result.independentlyVerifiedColor,false);
    assert.equal(result.independentlyVerifiedDevice,false);
  }
  const mixed=shaped('user-visual');sight(mixed[15],'reviewed-crop');
  assert.equal(check(mixed).coverageInRecord.userReportedBoth,false);
});

test('no completed visual observation with an unknown scope, missing glyphs or reused proof',()=>{
  for (const i of [6,15]) {
    for (const field of ['fn','main','TianXuan','println']) {
      const rows=full();delete rows[i].observation.colors[field];reject(rows);
    }
    for (const change of [{region:'whole-screen'},{file:'README.md'},{image:'NEVER_ECHO'},
      {colors:null},{method:'screenshot'},{note:'NEVER_ECHO'}]) {
      const rows=shaped();rows[i].observation={...rows[i].observation,...change};reject(rows);
    }
  }
  for (const proof of [shaped()[6].proof,OLD.apkSha256,BUILD.apkSha256,ORIGINAL,
    BUILD.signerSha256,BUILD.sourceSha256,BUILD.receiptsSha256,null,'a'.repeat(64)]) {
    const rows=shaped();rows[15].proof=proof;reject(rows);
  }
});

test('menu status is not a button or a replacement for direct evidence',()=>{
  for (const patch of [{actionable:true},{statusLabel:'语法着色：处理中'},{statusLabel:'纯文本：正在组合输入'}]) {
    const rows=full();Object.assign(rows[16].observation,patch);reject(rows);
  }
  const rows=full();rows[16].operation.control='复制全文';reject(rows);
});

test('search, clean document and saved counts cannot be inferred from colors',()=>{
  for (const i of [5,14]) for (const patch of [
    {dirty:true},{saveEnabled:true},{textSha256:hash(SEED.trimEnd())},{saving:true},{file:'README.md'}]) {
    const rows=full();Object.assign(rows[i].observation,patch);reject(rows);
  }
  for (const i of [7,8,9,10,11,12,13]) {
    const rows=full();rows[i].observation.composing=true;reject(rows);
    rows[i]=full()[i];rows[i].observation.count='1/3';reject(rows);
  }
  for (const patch of [{selectionStart:34},{selectionEnd:37},{findVisible:true}]) {
    const rows=full();Object.assign(rows[14].observation,patch);reject(rows);
  }
  for (let i=2;i<=16;i++) {
    const rows=full();rows[i].footer='本次临时示例 · 打开 1 次 · 保存修改 1 次';reject(rows);
    rows[i]=full()[i];rows[i].operation={kind:'tap',control:'保存（Ctrl+S / ⌘S）'};reject(rows);
  }
});

test('reported failures end the sequence without inventing a successful observation',async()=>{
  for (const [n,reason] of [[6,'wrong-colors'],[9,'search-mismatch'],[14,'text-changed'],[15,'wrong-colors'],[16,'status-mismatch']]) {
    const rows=shaped();fail(rows[n],reason);
    const {code,result:r}=await run([wire(rows.slice(0,n+1))]);
    assert.equal(code,3);assert.equal(r.status,'failure-recorded');assert.equal(r.reason,reason);
    assert.equal(r.nextUnrecorded,rows[n].step);
    if (n!==16) reject(rows);
  }
});

test('cannot relabel a fixture, replay time or introduce hidden keys, prompt text or attachment',async()=>{
  const relabel=full();relabel[0].origin='physical-tablet';reject(relabel);
  for (const k of ['source','timeUtc','proof','gate','postGate']) {
    const rows=shaped();rows[6][k]=full()[6][k];reject(rows);
  }
  const rows=shaped();rows[15].timeUtc=rows[6].timeUtc;reject(rows);
  const b=fixture('complete'),text=b.toString();
  for (const raw of [b.subarray(0,-1),Buffer.from('\ufeff'+text),Buffer.alloc(65537),Buffer.from([255,10]),
    Buffer.from(text.replaceAll('\n','\r\n')),Buffer.from(text.replace('{','{"schema":"NEVER_ECHO",')),
    Buffer.from(text.replace('{','{"image":"NEVER_ECHO",')),Buffer.from(text.replace('privilegedInput":false','privilegedInput":true'))]) {
    const out=await run([raw]);
    assert.equal(out.code,1);assert(!JSON.stringify(out).includes('NEVER_ECHO'));
  }
});

test('only --apk with an exact regular local archive can satisfy the optional byte check',async()=>{
  const bad=fileURLToPath(new URL('./fixtures/complete.ndjson',import.meta.url));
  for (const args of [['--apk',bad],['--apk',''],['--apk'],['--apk',bad,'--apk',bad],
    ['--apk',bad+'.missing'],['--screenshot',bad],['--apk',true]]) {
    const out=await run([fixture('complete')],args);
    assert.equal(out.code,1);assert(!JSON.stringify(out).includes(bad));
  }
});
