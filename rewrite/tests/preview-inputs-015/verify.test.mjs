import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {options, REVIEW, composition} from './verify.mjs';
import {checkPubspec} from '../preview-inputs/verify-inputs.mjs';

const UI='flutter/tianxuan_flutter_ui/';
const PUB='tablet_app/pubspec.yaml';
const receipt=(id,name)=>readFileSync(new URL('../../build-evidence/ide-preview-'+id+'/'+name,import.meta.url));
const sha=b=>createHash('sha256').update(b).digest('hex');
const saved=receipt('dcd02aa','input-check.json');
const expected=JSON.parse(saved);
function synthetic(id,pin) {
  // These fixtures only compare equality. Real Git objects are checked separately by inspect().
  const b=receipt(id,'source.sha256');
  assert.equal(sha(b),pin);
  return new Map(b.toString().trimEnd().split('\n').map(line => {
    const [digest,name]=line.split('  ');
    return [name,{mode:'100644',oid:digest}];
  }));
}
function reviews() {
  const base=synthetic('11eac7c','8ce2048493a38a57657e27500416b648c04ca91b47759b4a489f8db4f85cd48e');
  const now=synthetic('dcd02aa','d3d33cc47d6a89d2f7d6a9daefc62131e74666d79fe8240f9d53fa9d1e9fc3da');
  const ui=new Map([...now].filter(([p])=>p.startsWith(UI)));
  const app=new Map([...now].filter(([p])=>/^tablet_app\/(lib|test|diagnostics)\//.test(p)));
  return [base,now,ui,app];
}

test('exact identities and changes agree with the sealed 0.1.5 input record',()=>{
  assert.equal(sha(saved),'7505c8a86376fb8a9c3cbd02df612f5fc417da5f71dcc80ddefe2fdc6800ed80');
  for (const [key,value] of Object.entries(REVIEW)) assert.equal(expected[key],value);
  const parts=reviews();
  assert.deepEqual(parts.slice(0,3).map(x=>x.size),[113,125,68]);
  assert.deepEqual(composition(...parts),expected.changes);
  assert.deepEqual([expected.testsExecuted,expected.apkBuilt,expected.deviceVerified],[false,false,false]);
});

test('both paths are mandatory and no version, branch or force overrides are accepted',()=>{
  const flags=['--repo','local','--source','isolated'];
  assert.deepEqual(options(flags),options([...flags.slice(2),...flags.slice(0,2)]));
  for (const bad of [[],flags.slice(0,3),[...flags,'--force'],['--version','0.1.5+6','--repo','a'],
    ['--repo','x','--repo','y'],['--source','--repo','--repo','x'],['--source','a','--branch','HEAD']]) {
    assert.throws(()=>options(bad));
  }
});

test('each of 16 changes matters even if the independent UI tree loses the same row',()=>{
  for (const p of expected.changes.ui) {
    const [base,now,ui,app]=reviews();
    if (base.has(p)) { now.set(p,base.get(p)); ui.set(p,base.get(p)); }
    else { now.delete(p); ui.delete(p); }
    assert.throws(()=>composition(base,now,ui,app));
  }
});

test('each of 68 reviewed UI files must be present with the same identity',()=>{
  for (const p of reviews()[2].keys()) {
    const [base,now,ui,app]=reviews();
    ui.delete(p);
    assert.throws(()=>composition(base,now,ui,app));
    ui.set(p,{mode:'100644',oid:'drift'});
    assert.throws(()=>composition(base,now,ui,app));
  }
});

test('review drift cannot be hidden with extra files in either review',()=>{
  for (const k of [2,3]) {
    const parts=reviews();
    parts[k].set((k===2?UI:'tablet_app/')+'test/extra_test.dart',{mode:'100644',oid:'extra'});
    assert.throws(()=>composition(...parts));
  }
});

test('every app feature, test and diagnostic remains sealed even if review changes in parallel',()=>{
  for (const p of reviews()[3].keys()) {
    const [base,now,ui,app]=reviews();
    const edited={mode:'100644',oid:'edited'};
    now.set(p,edited);
    app.set(p,edited);
    assert.throws(()=>composition(base,now,ui,app));
  }
});

test('non-UI tree and protected configuration changes are rejected individually',()=>{
  for (const p of reviews()[0].keys()) {
    if (p.startsWith(UI) || p===PUB) continue;
    const parts=reviews();
    parts[1].delete(p);
    assert.throws(()=>composition(...parts));
  }
});

test('unrelated UI edits cannot enter under an identical review',()=>{
  const [base,now,ui,app]=reviews();
  const p=UI+'lib/src/save_prompt.dart';
  assert(base.has(p));
  now.set(p,{mode:'100644',oid:'unrelated'});
  ui.set(p,now.get(p));
  assert.throws(()=>composition(base,now,ui,app));
});

test('new files are not substitutions; changing tracked execute bits is disallowed',()=>{
  const added=UI+'lib/src/source_lines.dart';
  for (const edit of ['replace','executable']) {
    const [base,now,ui,app]=reviews();
    if (edit==='replace') base.set(added,{mode:'100644',oid:'former'});
    else {
      now.set(added,{...now.get(added),mode:'100755'});
      ui.set(added,now.get(added));
    }
    assert.throws(()=>composition(base,now,ui,app));
  }
});

test('the version bump and exact new release note are both mandatory',()=>{
  const note=expected.changes.notes[0];
  for (const p of [note,PUB]) {
    const parts=reviews();
    if (p===PUB) parts[1].set(p,parts[0].get(p)); else parts[1].delete(p);
    assert.throws(()=>composition(...parts));
  }
  assert.throws(()=>checkPubspec(Buffer.from('version: '+REVIEW.version+'\n'),REVIEW.version));
});
