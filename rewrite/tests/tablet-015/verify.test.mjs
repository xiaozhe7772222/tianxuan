import assert from 'node:assert/strict';
import {test} from 'node:test';
import {createHash} from 'node:crypto';
import {readFileSync,readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {BUILD, IDENTITY, STEPS, STOP_GATES, ORIGINAL, SEED, ready, footer} from './contract.mjs';
import {inspect,run} from './verify.mjs';
import {inspect as inspect014} from '../tablet-014/verify.mjs';
import {records,verifyArchive} from './archive.mjs';

const load=p=>readFileSync(new URL(p,import.meta.url));
const sample=name=>load('./fixtures/'+name+'.ndjson');
const sha=x=>createHash('sha256').update(x).digest('hex');
const full=()=>sample('complete').toString().trimEnd().split('\n').map(s=>JSON.parse(s));
const wire=rows=>Buffer.from(rows.map(x=>JSON.stringify(x)).join('\n')+'\n');
const check=rows=>inspect(wire(rows));
const reject=rows=>assert.throws(()=>check(rows));
const receipt=p=>load('../../build-evidence/ide-preview-dcd02aa/'+p);
const stop=(row,gate)=>Object.assign(row,{gate,state:'stop',operation:null,postGate:null,observation:null,footer:null});
const fail=(row,reason)=>Object.assign(row,{state:'failed',postGate:null,observation:{reason},footer:null});
const partial=n=>full().slice(0,n+1);
function noGrant(r) {
  for (const k of ['saveVerified','signatureReverified','permissionsVerified',
    'externalWorkspaceVerified','independentlyVerifiedDevice','fullParity']) assert.equal(r[k],false,k);
}

// Unit tests generate physical-format rows only in memory. They are not device observations.
// No real evidence or package is required or accepted as a test fixture.
function shaped() {
  const [head,...events]=full();
  head.origin='physical-tablet';
  head.run=sha('in-memory run').slice(0,32);
  const gate=ready(sha('in-memory process').slice(0,16),sha('in-memory example').slice(0,16));
  for (const r of events) {
    r.run=head.run;
    r.timeUtc=r.timeUtc.replace('2000-01-03','2026-01-01');
    r.source=r.seq===1?'package-check':r.seq===2?'device-state':'manual';
    r.proof=sha('in-memory row '+r.seq);
    if (r.gate!==null) r.gate={...gate};
    if (r.postGate!==null) r.postGate={...gate};
  }
  return [head,...events];
}

test('source, AOT, native archive and package checks bind exactly the reviewed 0.1.5',()=>{
  assert.equal(sha(receipt('RECEIPTS.sha256')),BUILD.receiptsSha256);
  assert.equal(sha(receipt('input-check.json')),BUILD.inputCheckSha256);
  assert.equal(sha(receipt('source.sha256')),BUILD.sourceSha256);
  assert.equal(JSON.parse(receipt('apk-checks.json')).sourceCommit,BUILD.commit);
  const pinned=records();
  for (const hash of [BUILD.apkSha256,BUILD.sourceSha256,BUILD.inputCheckSha256,BUILD.signerSha256,ORIGINAL]) {
    assert(pinned.has(hash));
  }
});

test('ASCII oracle uses the untouched source, final LF and UTF-16 half-open offsets',()=>{
  assert.equal(ORIGINAL,'8f499c90102875bac4b7953912a9c906a50e7fe55cef23702a9d14f27f16de1e');
  assert.equal(sha(SEED),ORIGINAL);
  assert.equal(SEED.length,52);
  assert.deepEqual(SEED.split('\n'),['fn main() {','    println!("TianXuan IDE preview");','}','']);
  assert.deepEqual([...SEED.matchAll(/in/g)].map(x=>x.index),[5,18]);
  assert.equal(SEED.slice(35,38),'IDE');
  assert(!SEED.includes('ide'));
  assert.notEqual(sha(SEED.trimEnd()),ORIGINAL);
});

test('older build, contract schema and old physical outcomes cannot be reused',()=>{
  assert.throws(()=>inspect(load('../tablet-014/fixtures/complete.ndjson')));
  assert.throws(()=>inspect014(sample('complete')));
  for (const k of Object.keys(BUILD)) {
    const rows=full();
    rows[0].candidate[k]=null;
    reject(rows);
  }
  const r=inspect(sample('previous-version'));
  assert.equal(r.reason,'wrong-version');
  assert.equal(r.inputEventsInRecord,0);
  assert.equal(r.coverageInRecord.installedIdentityMatched,false);
});

test('every checked-in fixture is static or synthetic, never a successful device record',async()=>{
  const files=readdirSync(new URL('./fixtures/',import.meta.url));
  assert.equal(files.length,8);
  for (const name of files) {
    const b=load('./fixtures/'+name), {code,result:r}=await run([b]);
    assert.equal(code,2,name);
    assert.equal(r.archiveHashChecked,false);
    assert.equal(r.status,name==='static-only.ndjson'?'static-only':'synthetic-only');
    noGrant(r);
  }
  const complete=inspect(sample('complete'));
  assert.equal(complete.state,'sequence-complete');
  assert.equal(complete.completedSteps,17);
  assert.equal(complete.inputEventsInRecord,15);
});

test('each valid prefix is partial and no later step may be inferred',()=>{
  for (let i=1;i<=STEPS.length;i++) {
    const r=check(partial(i));
    assert.equal(r.completedSteps,i);
    assert.equal(r.firstUnconfirmed,STEPS[i]?.step??null);
    assert.equal(r.state,i===17?'sequence-complete':'partial');
    assert.equal(r.coverageInRecord.trailingEmptyLineReached,i===17);
    assert.equal(r.coverageInRecord.caseSensitiveMissAndHit,i>=12);
    noGrant(r);
  }
  const entry=inspect(sample('jump-entry-only'));
  assert.equal(entry.firstUnconfirmed,'rejectFive');
  assert(!entry.coverageInRecord.invalidFiveDisabled && !entry.coverageInRecord.fourEnabled);
});

test('screen off, locked and foreign foreground never carry input',()=>{
  for (const why of ['screen-off','locked','other-app']) {
    const r=inspect(sample(why));
    assert.equal(r.state,'blocked');
    assert.equal(r.reason,why);
    assert.equal(r.completedSteps,0);
    assert.equal(r.inputEventsInRecord,0);
  }
  const r=inspect(sample('lost-before-next'));
  assert.equal(r.inputEventsInRecord,5);
  assert.equal(r.reason,'other-app');
  assert.equal(r.firstUnconfirmed,'next');
  assert.equal(r.coverageInRecord.secondResult,false);
});

test('every inherited 014 stop condition blocks every UI action including replace',()=>{
  for (let i=3;i<=17;i++) for (const [why,gate] of Object.entries(STOP_GATES)) {
    const rows=partial(i),op=rows[i].operation;
    stop(rows[i],gate);
    const r=check(rows);
    assert.equal(r.reason,why);
    assert.equal(r.completedSteps,i-1);
    rows[i].operation=op;
    reject(rows);
  }
});

test('foreground checks, after-action checks and session continuity cannot be skipped',()=>{
  for (let i=3;i<=17;i++) for (const key of ['gate','postGate']) {
    for (const replacement of [null,STOP_GATES.locked,STOP_GATES['other-app'],
      ready('other-process','first-example'),ready('first-process','other-example')]) {
      const rows=partial(i);
      rows[i][key]=replacement;
      reject(rows);
    }
  }
  const rows=full();
  rows.splice(2,1);
  reject(rows);
});

test('a new process, missing or replaced example ends the old run before input',()=>{
  for (const [p,e,reason] of [['other-process','first-example','process-changed'],
    ['first-process',null,'example-unknown'],['first-process','other-example','example-changed']]) {
    const rows=partial(17);
    stop(rows[17],ready(p,e));
    const r=check(rows);
    assert.equal(r.reason,reason);
    assert(!r.coverageInRecord.trailingEmptyLineReached);
  }
});

test('stopping or losing focus is terminal; no guessed result after a failed input',()=>{
  for (let i=3;i<17;i++) {
    const before=partial(i);
    stop(before[i],STOP_GATES['no-focus']);
    assert.equal(check(before).state,'blocked');
    before.push(full()[i+1]);
    reject(before);
    const after=partial(i);
    fail(after[i],'target-lost');
    const r=check(after);
    assert.equal(r.state,'failure-recorded');
    assert.equal(r.completedSteps,i-1);
    assert.equal(r.inputEventsInRecord,i-2);
    after[i].footer=footer(1,0);
    reject(after);
    after[i].footer=null;
    after.push(full()[i+1]);
    reject(after);
  }
});

test('wrong archive, signer, incomplete identity and foreign package cannot progress',()=>{
  for (const [delta,why] of [
    [{versionName:'0.1.4'},'wrong-version'],[{versionCode:5},'wrong-version'],
    [{apkSha256:sha('other candidate')},'wrong-apk'],[{signerSha256:sha('other key')},'wrong-signer'],
    [{versionName:null},'identity-unavailable'],
    [{package:'other',versionCode:null,versionName:null,apkSha256:null,signerSha256:null},'other-package'],
  ]) {
    const rows=partial(1);
    Object.assign(rows[1].observation,delta);
    assert.equal(check(rows).reason,why);
    rows.push(full()[2]);
    reject(rows);
  }
  const rows=partial(1);
  rows[1].observation.package='other';
  reject(rows);
  assert.equal(IDENTITY.versionName,'0.1.5');
});

test('find positions, totals, wrap and case sensitivity are actual required results',()=>{
  const rows=full();
  for (const [i,q,count,where] of [
    [6,'','0/0','输入要查找的文字，区分大小写'],
    [7,'in','1/2','第 1 处，共 2 处，第 1 行，第 6 列'],
    [8,'in','2/2','第 2 处，共 2 处，第 2 行，第 7 列'],
    [9,'in','1/2','第 1 处，共 2 处，第 1 行，第 6 列'],
    [10,'in','2/2','第 2 处，共 2 处，第 2 行，第 7 列'],
    [11,'ide','0/0','未找到匹配项'],
    [12,'IDE','1/1','第 1 处，共 1 处，第 2 行，第 24 列'],
  ]) {
    assert.deepEqual(rows[i].observation,{
      query:q,composing:false,complete:true,count,status:where,
      previousEnabled:count!=='0/0',nextEnabled:count!=='0/0',
    });
    for (const field of Object.keys(rows[i].observation)) {
      const wrong=partial(i);
      delete wrong[i].observation[field];
      reject(wrong);
    }
  }
  for (const [i,j] of [[7,8],[8,9],[9,10],[10,9],[11,12],[12,11]]) {
    const wrong=partial(i);
    wrong[i].observation=rows[j].observation;
    reject(wrong);
  }
});

test('no editable field other than the query or jump number, never a save',()=>{
  for (let i=3;i<=17;i++) {
    const rows=partial(i);
    rows[i].operation={kind:'tap',control:'保存（Ctrl+S / ⌘S）'};
    reject(rows);
    rows[i].operation={kind:'replace',control:'src/main.rs:editor',value:'in'};
    reject(rows);
  }
  for (const [i,value] of [[7,'IN'],[11,'IDE'],[12,'ide'],[15,'５'],[16,'04']]) {
    const rows=partial(i);
    rows[i].operation.value=value;
    reject(rows);
  }
});

test('closing search must select the exact range, not just dismiss the panel',()=>{
  const o=full()[13].observation;
  assert.deepEqual([o.selectionStart,o.selectionEnd,o.gutter],[35,38,'跳转到行，当前第 2 行，共 4 行']);
  for (const [k,v] of [['selectionStart',34],['selectionEnd',35],['findVisible',true],
    ['gutter','跳转到行，当前第 1 行，共 4 行']]) {
    const rows=partial(13);
    rows[13].observation[k]=v;
    reject(rows);
  }
});

test('line 5 disabled, line 4 enabled, then final LF selection is required',()=>{
  const rows=full();
  for (const [i,v,enabled,error] of [[14,'',false,null],[15,'5',false,'请输入 1 到 4 的整数'],[16,'4',true,null]]) {
    assert.deepEqual(rows[i].observation,{
      title:'跳转到行',stats:'4 行  52 字符',value:v,composing:false,goEnabled:enabled,error,
    });
    for (const delta of [{goEnabled:!enabled},{composing:true},{stats:'3 行  51 字符'}]) {
      const wrong=partial(i);
      Object.assign(wrong[i].observation,delta);
      reject(wrong);
    }
  }
  const premature=partial(16);
  premature[16].operation=rows[17].operation;
  reject(premature);
  for (const delta of [{selectionStart:51},{selectionEnd:51},{jumpVisible:true},
    {gutter:'跳转到行，当前第 3 行，共 4 行'}]) {
    const wrong=full();
    Object.assign(wrong[17].observation,delta);
    reject(wrong);
  }
});

test('one open, zero changed saves, no counters invented while a sheet hides the footer',()=>{
  const expected=new Map([[2,footer(0,0)],[5,footer(1,0)],[13,footer(1,0)],[17,footer(1,0)]]);
  for (let i=1;i<=17;i++) {
    const rows=partial(i);
    assert.equal(rows[i].footer,expected.get(i)??null);
    for (const value of [null,footer(0,0),footer(1,0),footer(1,1),footer(2,0)]) {
      if (value===(expected.get(i)??null)) continue;
      rows[i].footer=value;
      reject(rows);
    }
  }
  const state=check(full()).coverageInRecord;
  assert.deepEqual(state.lastObservedFooter,{step:'go',opens:1,changedSaves:0});
  assert.deepEqual(check(partial(16)).coverageInRecord.lastObservedFooter,{step:'closeFind',opens:1,changedSaves:0});
});

test('opening, closing search and final jump must retain the exact clean source',()=>{
  for (const i of [5,13,17]) for (const delta of [
    {textSha256:sha(SEED.trimEnd())},{file:'README.md'},{dirty:true},{saveEnabled:true},
    {saving:true},{errorVisible:true},{tabs:2},{editorVisible:false},
  ]) {
    const rows=partial(i);
    Object.assign(rows[i].observation,delta);
    reject(rows);
  }
});

test('static, fixture and physical-format labels are disjoint; no relabel-only success',()=>{
  for (const origin of ['static-apk','physical-tablet','real','test']) {
    const rows=full();
    rows[0].origin=origin;
    reject(rows);
  }
  const physical=shaped();
  for (const key of ['timeUtc','source','proof','gate','postGate']) {
    const rows=shaped();
    rows[7][key]=full()[7][key];
    reject(rows);
  }
  for (const key of ['timeUtc','source','proof','gate','postGate']) {
    const rows=full();
    rows[7][key]=physical[7][key];
    reject(rows);
  }
  reject(partial(0));
  reject(physical.slice(0,1));
  const rows=full();
  rows[0].privilegedInput=true;
  reject(rows);
  rows[0].privilegedInput=false;
  rows[0].scope='workspace';
  reject(rows);
});

test('physical-format data alone cannot stand in for the exact local archive',async()=>{
  const rows=shaped();
  const {code,result:r}=await run([wire(rows)]);
  assert.equal(code,2);
  assert.equal(r.status,'archive-required');
  assert.equal(r.archiveHashChecked,false);
  noGrant(r);
  for (let i=1;i<17;i++) {
    const p=check(rows.slice(0,i+1));
    assert.equal(p.status,'partial');
    assert.equal(p.firstUnconfirmed,STEPS[i].step);
    noGrant(p);
  }
  rows[15].source='ui-automator';
  assert.equal(check(rows).status,'archive-required');
});

test('physical-format stop before and failure after an attempted action are different',async()=>{
  const before=shaped().slice(0,9), after=shaped().slice(0,9);
  stop(before[8],STOP_GATES.locked);
  reject(before);
  before[8].source='device-state';
  fail(after[8],'counter-changed');
  const b=await run([wire(before)]), a=await run([wire(after)]);
  assert.equal(b.code,2);
  assert.equal(b.result.status,'blocked');
  assert.equal(b.result.inputEventsInRecord,5);
  assert.equal(a.code,3);
  assert.equal(a.result.status,'failure-recorded');
  assert.equal(a.result.inputEventsInRecord,6);
  assert.equal(a.result.firstUnconfirmed,'next');
  noGrant(a.result);
  const sim=partial(8);
  fail(sim[8],'counter-changed');
  assert.equal((await run([wire(sim)])).code,2);
});

test('per-event proof cannot be empty, reused, or a known public build or content hash',()=>{
  const apk=JSON.parse(receipt('apk-checks.json'));
  const fixture=shaped();
  for (const proof of [null,'','f'.repeat(64),sha('proof').toUpperCase(),fixture[3].proof,
    ...Object.values(BUILD).filter(x=>typeof x==='string' && x.length===64),ORIGINAL,
    JSON.parse(receipt('input-check.json')).uiSha256,JSON.parse(receipt('apk-delta.json')).oldApkSha256,
    ...Object.values(apk.nativeLibraries).flatMap(v=>[v.sourceSha256,v.apkSha256]),
    receipt('reused-inputs.sha256').toString().slice(0,64)]) {
    const rows=shaped();
    rows[4].proof=proof;
    reject(rows);
  }
});

test('strict row ordering, source, UTC, session aliases and whitelisted fields',()=>{
  const s=shaped();
  for (const delta of [
    {seq:2},{step:'jump'},{run:sha('another').slice(0,32)},{source:'device-state'},
    {timeUtc:s[2].timeUtc},{timeUtc:'2026-02-31T00:00:03.000Z'},{timeUtc:'2026-01-01T00:00:03Z'},
    {timeUtc:'2026-01-01T00:00:03.000+00:00'},{timeUtc:'2000-01-02T00:00:03.000Z'},
    {gate:ready(s[3].gate.instance,s[3].gate.instance)},{gate:{...s[3].gate,matches:true}},
    {gate:{...s[3].gate,locked:null}},{sessionId:'redact'},{privatePath:'redact'},
  ]) {
    const rows=shaped();
    Object.assign(rows[3],delta);
    reject(rows);
  }
  for (const i of [1,2,3,13,17]) {
    const rows=shaped();
    rows[i].observation.extraField=true;
    reject(rows);
  }
});

test('canonical LF records stay bounded and invalid output never echoes input',async()=>{
  const normal=sample('complete'), text=normal.toString();
  for (const bytes of [Buffer.alloc(0),Buffer.alloc(65537),Buffer.from([255,10]),
    Buffer.from('\ufeff'+text),normal.subarray(0,-1),Buffer.from(text+'\n'),Buffer.from(text.replaceAll('\n','\r\n')),
    Buffer.from(text.replace('{','{ ')),Buffer.from(text.replace('{','{"private":"NEVER_ECHO",')),
    Buffer.from(text.replace('{"schema":','{"schema":"NEVER_ECHO","schema":')),
    Buffer.from(text.replace('"versionCode":6','"versionCode":6.0')),Buffer.from(text+'{}\n')]) {
    const out=await run([bytes]);
    assert.equal(out.code,1);
    assert.equal(out.result.status,'invalid');
    assert(!JSON.stringify(out).includes('NEVER_ECHO'));
  }
  const chunks=[normal.subarray(0,1123),normal.subarray(1123)];
  assert.deepEqual(await run(chunks),await run([normal]));
  assert.equal((await run([Buffer.alloc(32768),Buffer.alloc(32769)])).code,1);
});

test('only an explicit regular local APK can be checked; no path or flag fallback',async()=>{
  const bad=fileURLToPath(new URL('./fixtures/complete.ndjson',import.meta.url));
  assert.equal(verifyArchive(),false);
  for (const file of [null, false, true,'','--skip',bad,bad+'/../',bad+'.missing']) {
    assert.throws(()=>verifyArchive(file));
  }
  for (const args of [['--apk'],['--apk',''],['--apk',true],['--unsafe',bad],
    ['--apk',bad,'--apk',bad],['--apk',bad],['--apk',bad+'.missing']]) {
    const out=await run([sample('complete')],args);
    assert.equal(out.code,1);
    assert(!JSON.stringify(out).includes(bad));
  }
});
