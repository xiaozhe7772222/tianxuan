import assert from 'node:assert/strict';
import {test} from 'node:test';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {MINIMUM,TARGET,STOPS,coverage,plan,rehearse} from './audit.mjs';
import {SEED,ORIGINAL} from '../tablet-015/contract.mjs';

const version='0.1.7+8';
const rows=path=>readFileSync(new URL(path,import.meta.url),'utf8').trimEnd().split('\n');
const base=rows('../../build-evidence/ide-preview-a99442f/test-results.tsv');
const added=rows('delta.tsv').slice(1).map(row=>'ui\t'+row.split('\t').slice(0,2).join('\t')+'\tpass');
const simulated=[...base,...added];
const bytes=lines=>Buffer.from(lines.join('\n')+'\n');
const inspect=lines=>coverage(version,bytes(lines));
const find=(trace,key)=>trace.events.find(row=>row.key===key);
const hash=s=>createHash('sha256').update(s).digest('hex');
const noClaims=result=>{
  for (const key of ['sourceVerified','testsExecuted','apkVerified','deviceVerified',
    'clipboardVerified','staleCallbackVerified']) assert.equal(result[key],false);
};

test('the 0.1.6 test receipt cannot stand in for the next release',()=>{
  assert.deepEqual(MINIMUM,{base016:248,'ui18-green':22,'ui19-green':18,'ui19-red':21,'ui20-controls':10});
  assert.deepEqual(inspect(base).missing,{...MINIMUM,base016:0});
  assert.equal(inspect(base).completeMinimum,false);
  assert.equal(TARGET.versionCode,8);
  for(const bad of ['0.1.6+7','0.1.7+7','0.1.7',' 0.1.7+8',null]) {
    assert.throws(()=>coverage(bad,bytes(simulated)));
  }
});
test('a prior failure is a required regression, not an inherited pass',()=>{
  const prior=inspect([...base,...added.slice(0,40)]);
  assert.equal(prior.missing['ui19-red'],21);
  assert.equal(prior.missing['ui20-controls'],10);
  assert.equal(prior.completeMinimum,false);
  const all=inspect(simulated);
  assert.equal(all.completeMinimum,true);
  assert.equal(all.additional,0);
  noClaims(all);
});
test('a differently named test never compensates for a missing named row',()=>{
  for(let i=1;i<simulated.length;i++) {
    const lines=simulated.slice();
    lines[i]='ui\tflutter/tianxuan_flutter_ui/test/extra_test.dart\tdifferent\tpass';
    const result=inspect(lines);
    assert.equal(result.completeMinimum,false);
    assert.equal(result.additional,1);
  }
});
test('new UI cases stay separate; duplicate, skipped, malformed or unrelated records are invalid',()=>{
  const extra='ui\tflutter/tianxuan_flutter_ui/test/another_test.dart\tanother\tpass';
  assert.equal(inspect([...simulated,extra]).additional,1);
  for (const row of ['',base[1],extra.replace('pass','skip'),extra.replace('pass','fail'),
    extra.replace('ui\t','app\t'),extra.replace('test/','test/../'),extra+'\tmetadata']) {
    assert.throws(()=>inspect([...simulated,row]));
  }
  for (const raw of [Buffer.from([255]),Buffer.alloc(262145),bytes(simulated).subarray(0,-1)]) {
    assert.throws(()=>coverage(version,raw));
  }
});

for(const width of [479,480]) {
  test(width+' dp: one open, cancel the first review, restore only through the new one',()=>{
    const t=plan(width),result=rehearse(t);
    assert.equal(result.state,'rehearsed');noClaims(result);
    assert.equal(t.events.length,width===479?17:15);
    assert.equal(find(t,'inspect').observed.menuRestore,width===479);
    assert.equal(find(t,'options1')!==undefined,width===479);
    assert.equal(find(t,'ask1').observed.review,1);
    assert.equal(find(t,'ask2').observed.review,2);
    assert.equal(find(t,'cancel').observed.textSha256,hash(SEED+'TX017CHECK'));
    assert.equal(find(t,'cancel').observed.dirty,true);
    assert.equal(find(t,'confirm').observed.textSha256,ORIGINAL);
    assert.equal(find(t,'confirm').observed.selection,52);
    assert.equal(find(t,'done').observed.footer,'本次临时示例 · 打开 1 次 · 保存修改 0 次');
    assert.equal(t.events.some(x=>/保存|复制|关闭/.test(x.control)),false);
  });
  test(width+' dp: every stop condition terminates before or after every observation',()=>{
    for(const why of STOPS) for(const [i,model] of plan(width).events.entries()) {
      const trace=plan(width);
      trace.events.length=i+1;
      trace.events[i]={key:model.key,before:why,control:null,after:null,observed:null};
      assert.equal(rehearse(trace).reason,why);
      trace.events[i]={...model,after:why,observed:null};
      assert.equal(rehearse(trace).reason,why);
    }
  });
}
test('blocked commands, continuing after loss of focus and reusing an old review are forbidden',()=>{
  for(const width of [479,480]) {
    for(const modify of [
      t=>{find(t,'confirm').before='other-app';},
      t=>{Object.assign(find(t,'append'),{before:'focus-moved',control:null,after:null,observed:null});},
      t=>{find(t,'confirm').observed.reviewClosed=1;},
      t=>{find(t,'ask2').observed.title='保存修改？';},
      t=>{find(t,'ask2').observed.path='README.md';},
      t=>{find(t,'cancel').observed.dirty=false;},
      t=>{find(t,'confirm').observed.footer='本次临时示例 · 打开 1 次 · 保存修改 1 次';},
      t=>{find(t,'confirm').observed.tabs=0;},
      t=>{find(t,'append').control='other';},
      t=>{find(t,'after').observed.menuRestore=true;},
      t=>{find(t,'ready').observed.text='other';},
      t=>{t.origin='physical-tablet';},
    ]) {
      const t=plan(width);modify(t);
      assert.throws(()=>rehearse(t));
    }
  }
});
test('a prefix stays partial and an unreviewed viewport is not a verified boundary',()=>{
  const t=plan(479); t.events.pop();
  assert.equal(rehearse(t).state,'partial');
  for (const width of [478,481,0,NaN,'479',null]) assert.throws(()=>plan(width));
});

test('a lost post-action gate supplies no observation, consumes no next step',()=>{
  for(const why of STOPS) {
    const t=plan(479);
    const row=find(t,'confirm');
    row.after=why;
    assert.throws(()=>rehearse(t));
    row.observed=null;
    assert.throws(()=>rehearse(t));
    t.events.length=t.events.indexOf(row)+1;
    const result=rehearse(t);
    assert.equal(result.state,'stopped');noClaims(result);
  }
});
test('wrong identity, a changed active target or composing text cannot authorize an edit',()=>{
  for(const mutate of [
    t=>{find(t,'identity').observed.versionCode=7;},
    t=>{find(t,'identity').observed.package='top.wkbin.tianxuan';},
    t=>{find(t,'identity').observed.signerSha256='0'.repeat(64);},
    t=>{find(t,'focus').observed.focused=false;},
    t=>{find(t,'focus').observed.selection=12;},
    t=>{find(t,'focus').observed.composing=true;},
    t=>{find(t,'append').observed.saving=true;},
    t=>{find(t,'ask2').observed.review=1;},
  ]) {
    const t=plan(480);mutate(t);
    assert.throws(()=>rehearse(t));
  }
});
test('no physical input route or raw screenshot is supported by this preflight',()=>{
  const t=plan(480);t.image=Buffer.from('fake');
  assert.throws(()=>rehearse(t));
  for(const field of ['operation','notes','screen','clipboard','proof']) {
    const x=plan(479);find(x,'inspect')[field]='extra';
    assert.throws(()=>rehearse(x));
  }
});
