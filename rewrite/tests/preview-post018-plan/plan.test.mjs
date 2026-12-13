import {test} from 'node:test';
import assert from 'node:assert/strict';
import {PINS,OLD,OFFICIAL,baseline,compare,ready,routeFixture,routes,requirements,windowFixture,codes,sampleFixture} from './plan.mjs';
const {old,more}=baseline(), floor=[...old,...more];
const packet=rows=>Buffer.from(['suite\tfile\ttest\tresult',...rows,''].join('\n'));
const spare='app\ttablet_app/test/new_test.dart\tunrelated\tpass';
const probe=()=>({kind:'synthetic',autorun:false,explicit:true,taskAbi:1,taskChecks:[[0,1,1],[6,1,0]],
  symbol:PINS.symbol,returns:codes.map(v=>[...v]),beforeCounts:[0,0],afterCounts:[0,0]});
const only=(r,state)=>{
  assert.equal(r.state,state);
  for (const field of ['candidate','selectedRoute','apk']) assert.equal(r[field],null);
  for (const field of ['installAllowed','testedOnDevice','verifiedNativeCall','verifiedWorkspaceAccess'])
    assert.equal(r[field],false);
};

test('342 rows are preserved, not relabelled as the next candidate',()=>{
  const r=compare(packet([...old]));only(r,'incomplete');assert.equal(r.ui22Missing,18);
  assert.equal(r.priorMissing,0);
});
test('360 rows are only a floor; there are no future Dart, Rust or device claims',()=>{
  const r=compare(packet([...floor].reverse()));only(r,'row-floor-only');
  for (const field of ['newDartTestsChecked','rustTestsChecked','logsChecked']) assert.equal(r[field],false);
});
test('each of the 360 omissions is detected even if the count stays constant',()=>{
  for (const [i] of floor.entries()) {
    const r=compare(packet(floor.with(i,spare)));
    assert.equal(r.state,'incomplete');
    assert.equal(r.extraRows,1);assert.equal(r.ui22Missing,i>=342?1:0);assert.equal(r.priorMissing,i<342?1:0);
  }
});
test('duplicate, failure, unknown suite, path escape, malformed and over-limit rows fail closed',()=>{
  for(const bytes of [packet([...floor,floor[0]]),packet([spare.replace('pass','fail')]),
     packet([spare.replace('app\t','rust\t')]),packet([spare.replace('new_test','../new_test')]),
     Buffer.from([255]),Buffer.alloc(512*1024+1),packet(floor).subarray(0,-1)])
    assert.throws(()=>compare(bytes));
});
test('no choice is blocked and neither symbolic route grants permission',()=>{
  only(routeFixture(null,null,requirements),'blocked');
  for(const [id,x] of Object.entries(routes)) {
    only(routeFixture(id,x,requirements),'synthetic-route-only');
    for(const value of requirements) only(routeFixture(id,x,requirements.filter(v=>v!==value)),'blocked');
    for(const wrong of [OFFICIAL,OLD.id,null]) only(routeFixture(id,{...x,id:wrong},requirements),'blocked');
  }
});
test('same ID cannot target the current tablet, new key cannot replace old, and collision cannot coexist',()=>{
  for(const [route,change] of [['retained',{target:'parallel-sandbox'}],
    ['retained',{certificate:'separately-reviewed'}],['coexist',{id:'same-preview'}],
    ['coexist',{id:'official'}],['coexist',{id:'already-installed'}],['coexist',{backup:'restore-old'}]])
    only(routeFixture(route,{...routes[route],...change},requirements),'blocked');
});
test('every pre/post guard stops the trace at the affected step',()=>{
  only(windowFixture(ready,ready),'synthetic-window-only');
  for(const key of Object.keys(ready)) {
    const bad={...ready,[key]:null};
    only(windowFixture(bad,ready),'stop-before-input');
    only(windowFixture(ready,bad),'stop-without-success-observation');
    only(sampleFixture(ready,bad,probe()),'stop-without-success-observation');
  }
});
test('task ABI and all five scalar checks are separate and synthetic',()=>{
  const r=sampleFixture(ready,ready,probe());only(r,'synthetic-probe-only');
  assert.deepEqual([r.normal,r.faultHandling],[2,3]);
});
test('a badge or a task policy alone cannot substitute for raw sample evidence',()=>{
  only(sampleFixture(ready,ready,{...probe(),returns:null}),'raw-values-unobserved');
  for(const change of [{kind:'physical'},{explicit:false},{autorun:true},{taskAbi:2},{taskChecks:[[0,1,1]]},
      {symbol:null},{unrequestedField:true}]) only(sampleFixture(ready,ready,{...probe(),...change}),'blocked');
});
test('missing, duplicate, overflow, wrong positive or failure code never passes',()=>{
  for (const i of codes.keys()) {
    const p=probe();p.returns.splice(i,1);
    only(sampleFixture(ready,ready,p),'unexpected-probe');
    for (const bad of [-2,-1,0,1,100,101,102,103,104,105,106,'101',null]) {
      if(bad===codes[i][1]) continue;
      const q=probe();q.returns[i][1]=bad;
      only(sampleFixture(ready,ready,q),'unexpected-probe');
    }
    for(const bad of [-1,0,6,4294967297,codes[(i+1)%5][0]]) {
      const q=probe();q.returns[i][0]=bad;
      only(sampleFixture(ready,ready,q),'unexpected-probe');
    }
  }
});
test('read and save counters must both remain at the clean start for this smoke path',()=>{
  for(const afterCounts of [[1,0],[0,1],[1,1],null]) {
    only(sampleFixture(ready,ready,{...probe(),returns:null,afterCounts}),'unexpected-probe');
    only(sampleFixture(ready,ready,{...probe(),afterCounts}),'unexpected-probe');
  }
});
