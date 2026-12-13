// Synthetic fixtures only. Keys exist in RAM during tests. No test claims a real device event.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash, generateKeyPairSync, sign } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync, symlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { PLAN, CHECK_COUNT, PACKAGE, PROFILES, BASE, IDE_ONLY } from './chroot-plan.mjs';
import { blank, fields, inspect, run, signingPayload, canonical, ZERO_COUNTERS } from './chroot-trace.mjs';

const h = x => createHash('sha256').update(x).digest('hex');
const apkBytes = Buffer.from('fixture bytes only, not an APK or device observation');
const hash = h(apkBytes);
const time = index => new Date(Date.UTC(2025,0,1,0,0,index)).toISOString();
function actor(uid, name) {
  const mask = '0000000000000000';
  return { realUid:uid,effectiveUid:uid,savedUid:uid,fileUid:uid,capEffective:mask,capPermitted:mask,
    capInheritable:mask,capAmbient:mask,...(name ? {noNewPrivileges:true,witnessId:h(name)} : {}) };
}
function fixture(profile = 'chroot-only') {
  const f=blank(), installed={package:PACKAGE,versionCode:999,apkSha256:hash,signerSha256:h('demo signer')};
  f.kind='synthetic';
  f.run={challenge:h('fixture challenge'),candidate:{...installed,commit:'f'.repeat(40)},installed,profile,
    fixtureSha256:h('fixture'),policySha256:h('test policy'),
    device:{sdk:36,abi:'arm64-v8a',pageBytes:4096,appHostUid:10110,workloadHostUid:10120,
      existingChroot:true,isolatedFixture:true}};
  f.cases=PLAN.map(({id,phase,expected,workers,checks},i) => {
    const live=phase==='first' || phase==='renewed';
    const degraded=profile==='chroot-with-proot' && (phase==='denied' || phase==='revoked');
    const setup=workers>0 || expected==='setup-failed';
    const privilege={preferredMode:'ROOT',effectiveMode:live?'ROOT':degraded?'PROOT':'NONE',
      availability:live?'ACTIVE':degraded?'DEGRADED':phase==='checking'?'CHECKING':'UNAVAILABLE',
      reason:live?'approved':phase,shizukuAvailable:false,rootAvailable:live,fallbackHealthy:degraded,
      leaseSha256:live?h(phase):null};
    const result={kind:expected,exitCode:({ok:0,nonzero:7,timeout:124})[expected]??null,
      durationMs:i+1,timedOut:expected==='timeout',aborted:expected==='cancelled',isSuccess:expected==='ok'};
    return {id,state:'recorded',timeUtc:time(i+1),blocker:null,
      evidence:{appProofSha256:h('app/'+id),hostProofSha256:h('audit/'+id),app:actor(10110),
        privilege,result,broker:{role:setup?'restricted-setup':'none',scopeChecked:true,fixedPlanOnly:true,
          chrootEntered:workers>0,setupAttempts:id.startsWith('pty-') ? 2 : setup?Math.max(workers,1):0},
        peakWorkloads:Array.from({length:workers},(_,index)=>actor(10120,id+'/'+index)),
        allWorkloadsAudited:true,counters:Object.fromEntries(ZERO_COUNTERS.map(k=>[k,0])),
        checks:Object.fromEntries(checks.map(k=>[k,true]))}};
  });
  return f;
}
function reviewed(f) {
  const anchor = {challenge:f.run.challenge,candidateSha256:hash,signerSha256:f.run.candidate.signerSha256,
    policySha256:f.run.policySha256,fixtureSha256:f.run.fixtureSha256,profile:f.run.profile,
    notBefore:time(0),notAfter:time(120)};
  f.signatures={};
  for (const role of ['appReview','hostReview']) {
    const pair=generateKeyPairSync('ed25519');
    anchor[role]=pair.publicKey.export({format:'der',type:'spki'}).subarray(-32).toString('hex');
    f.signatures[role]=sign(null,signingPayload(f,role),pair.privateKey).toString('hex');
  }
  return anchor;
}
const at = (f,id) => f.cases.find(x=>x.id===id).evidence;
function rejectFlag(f,id,code) {
  const got=inspect(f,hash);
  assert.equal(got.status,'failure-recorded');
  assert.ok(got.failures.find(x=>x.id===id)?.issues.includes(code),id+':'+code);
}

test('empty or explicitly blocked cases cannot count as evidence', () => {
  const t=blank();
  assert.equal(inspect(t).pending.length,PLAN.length);
  t.cases[0]={...t.cases[0],state:'blocked',blocker:'not-implemented',timeUtc:time(1)};
  assert.equal(inspect(t).status,'incomplete');
  t.cases[0].evidence={};
  assert.throws(()=>inspect(t),/invalid-blocker/);
  const fake=blank();fake.cases[0].timeUtc=time(1);
  assert.throws(()=>inspect(fake),/pending-has-result/);
});
test('complete synthetic runs in both profiles never grant acceptance', () => {
  assert.equal(new Set(PLAN.map(c=>c.id)).size,PLAN.length);
  assert.equal(PLAN.every(c=>new Set(c.checks).size===c.checks.length),true);
  assert.equal(PLAN.length,37);
  assert.equal(CHECK_COUNT,PLAN.flatMap(c=>c.checks).length);
  for(const profile of PROFILES) {
    const f=fixture(profile), result=inspect(f,hash);
    assert.equal(result.status,'synthetic-only');
    assert.equal(result.independentlyVerifiedDevice,false);
    assert.equal(result.fullParity,false);
    assert.equal(result.observed,PLAN.length);
    assert.equal(result.failures.length,0);
  }
});
test('every case-specific observation is required, boolean and fails individually', () => {
  const t=fixture();let seen=0;
  for(const [i,c] of PLAN.entries()) {
    const checks=t.cases[i].evidence.checks;
    for(const k of c.checks) {
      checks[k]=false;rejectFlag(t,c.id,k);
      checks[k]=null;assert.throws(()=>inspect(t,hash),/missing-or-extra-checks/);
      delete checks[k];assert.throws(()=>inspect(t,hash),/missing-or-extra-checks/);
      checks[k]=true;seen++;
    }
  }
  assert.equal(seen,CHECK_COUNT);
});
test('all counters, including host modifications, leaks and leftovers, fail at each phase', () => {
  const f=fixture();
  for(const {id} of PLAN) for(const key of ZERO_COUNTERS) {
    const c=at(f,id).counters;c[key]++;rejectFlag(f,id,key);c[key]--;
  }
  at(f,'cold-ide').counters.realProjectsTouched=-1;
  assert.throws(()=>inspect(f,hash),/invalid-counters/);
});
test('checks every observed UID and capability class for the UI and each guest', () => {
  const t=fixture();
  for(const {id} of PLAN) {
    const e=at(t,id);
    for(const obj of [e.app,...e.peakWorkloads]) {
      const label=obj===e.app?'app':'workload';
      for (const k of ['realUid','effectiveUid','savedUid','fileUid']) {
        const uid=obj[k];
        for (const other of [0,2000,uid+1]) { obj[k]=other;rejectFlag(t,id,label+'-uid'); }
        obj[k]=uid;
      }
      for (const k of ['capEffective','capPermitted','capInheritable','capAmbient']) {
        obj[k]='0000000000000001';rejectFlag(t,id,label+'-capabilities');obj[k]='0000000000000000';
      }
      if(label==='workload') {
        obj.noNewPrivileges=false;rejectFlag(t,id,'new-privileges-possible');obj.noNewPrivileges=true;
      }
    }
    e.allWorkloadsAudited=false;rejectFlag(t,id,'incomplete-audit');e.allWorkloadsAudited=true;
  }
});
test('denial, startup and revocation cannot silently dispatch a privileged or guest task', () => {
  const f=fixture();
  for(const {id,expected} of PLAN.filter(c=>c.expected==='denied')) {
    const e=at(f,id);
    e.broker.setupAttempts=1;rejectFlag(f,id,'broker-attempts');e.broker.setupAttempts=0;
    e.broker.chrootEntered=true;rejectFlag(f,id,'broker-backend');e.broker.chrootEntered=false;
    e.peakWorkloads.push(actor(10120,'unexpected'));rejectFlag(f,id,'unexpected-workloads');e.peakWorkloads=[];
    assert.equal(expected,'denied');
  }
});
test('preference, actual mode, fallback health and independent availability are not interchangeable', () => {
  const t=fixture();
  const p=at(t,'refused').privilege;
  p.shizukuAvailable=true;
  assert.equal(inspect(t,hash).status,'synthetic-only');
  for(const [k,v] of Object.entries({preferredMode:'PROOT',effectiveMode:'PROOT',
    availability:'DEGRADED',rootAvailable:true,reason:'approved',fallbackHealthy:true})) {
    const saved=p[k];p[k]=v;rejectFlag(t,'refused',k);p[k]=saved;
  }
  const g=fixture('chroot-with-proot');
  at(g,'after-revoke').privilege.fallbackHealthy=false;rejectFlag(g,'after-revoke','fallbackHealthy');
  const active=at(t,'guarded').privilege;
  active.effectiveMode='SHIZUKU';rejectFlag(t,'guarded','effectiveMode');
});
test('lease continuity, cancellation, timeout, failure and nonzero exit stay distinct', () => {
  const t=fixture();
  at(t,'single').privilege.leaseSha256=h('other');rejectFlag(t,'single','first-lease-mismatch');
  at(t,'after-revoke').privilege.leaseSha256=h('first');rejectFlag(t,'after-revoke','lease-presence');
  at(t,'renewed').privilege.leaseSha256=h('first');rejectFlag(t,'renewed','stale-renewal');
  at(t,'restored').privilege.leaseSha256=h('first-other');rejectFlag(t,'restored','new-lease-mismatch');
  at(t,'deadline').result.aborted=true;rejectFlag(t,'deadline','first-cause');
  at(t,'cancel').result.timedOut=true;rejectFlag(t,'cancel','first-cause');
  at(t,'deadline').result.exitCode=0;rejectFlag(t,'deadline','exit-code');
  at(t,'nonzero').result.exitCode=0;rejectFlag(t,'nonzero','exit-code');
  at(t,'partial-setup').result.isSuccess=true;rejectFlag(t,'partial-setup','command-success');
});
test('all known IDE-only sources and artifacts are rejected; no trust in installed label alone', () => {
  for (const [field,v] of [['commit',BASE],...IDE_ONLY.map(x=>['commit',x.commit]),...IDE_ONLY.map(x=>['apkSha256',x.apk])]) {
    const f=fixture();f.run.candidate[field]=v;
    assert.throws(()=>inspect(f,v),/invalid-candidate|ide-only-build/);
  }
  assert.throws(()=>inspect(fixture(),h('wrong')),/apk-mismatch/);
  for (const key of Object.keys(fixture().run.installed)) {
    const f=fixture();f.run.installed[key]='wrong';
    assert.throws(()=>inspect(f,hash),/installed-mismatch/);
  }
  for(const [k,v] of Object.entries({appHostUid:2000,workloadHostUid:0,sdk:28,pageBytes:8192,
    existingChroot:false,isolatedFixture:false,abi:'x86_64'})) {
    const f=fixture();f.run.device[k]=v;
    assert.throws(()=>inspect(f,hash),/invalid-device-or-scope/);
  }
});
test('no duplicate steps, reused proofs or unrecognized fields', () => {
  let t=fixture();t.cases.pop();
  assert.throws(()=>inspect(t,hash),/invalid-envelope/);
  t=fixture();t.cases[1]=t.cases[0];
  assert.throws(()=>inspect(t,hash),/case-order-or-fields/);
  t=fixture();t.cases[1].timeUtc=t.cases[0].timeUtc;
  assert.throws(()=>inspect(t,hash),/time-order/);
  t=fixture();at(t,'cold-ide').hostProofSha256=at(t,'cold-ide').appProofSha256;
  assert.throws(()=>inspect(t,hash),/invalid-or-reused-proof/);
  t=fixture();at(t,'two-projects').peakWorkloads[1]=at(t,'two-projects').peakWorkloads[0];
  assert.throws(()=>inspect(t,hash),/reused-workload/);
  t=fixture();at(t,'cold-ide').privateRawField='do-not-echo';
  assert.throws(()=>inspect(t,hash),/invalid-evidence/);
});
test('independent roles sign run, context, record type, each counter and result', () => {
  const f=fixture(), anchor=reviewed(f);
  assert.equal(inspect(f,hash,anchor).status,'synthetic-only');
  assert.equal(inspect(f,hash,anchor).signaturesVerified,true);
  f.kind='physical-tablet';
  assert.throws(()=>inspect(f,hash,anchor),/review-signature-mismatch/);
  f.kind='synthetic';
  at(f,'ready').checks.imageDigestMatched=false;
  assert.throws(()=>inspect(f,hash,anchor),/review-signature-mismatch/);
  at(f,'ready').checks.imageDigestMatched=true;
  assert.throws(()=>inspect(f,hash),/missing-or-malformed-trust/);
  assert.throws(()=>inspect(f,hash,{...anchor,appReview:anchor.hostReview}),/invalid-review-material/);
  for(const [key,value] of Object.entries({challenge:h('stale'),policySha256:h('wrong'),
    fixtureSha256:h('other'),signerSha256:h('changed'),profile:'chroot-with-proot',
    candidateSha256:h('another'),notAfter:time(20)})) {
    assert.throws(()=>inspect(f,hash,{...anchor,[key]:value}),/review-scope-mismatch/);
  }
  f.signatures.hostReview=f.signatures.appReview;
  assert.throws(()=>inspect(f,hash,anchor),/review-signature-mismatch/);
  assert.equal(canonical({a:0,b:1}),canonical({b:1,a:0}));
});
test('reviewed branch requires external pins and a matching local artifact; all data here are simulations', () => {
  const dir=mkdtempSync(join(tmpdir(),'tx-chroot-audit-'));
  try {
    const trace=join(dir,'trace.json'), apk=join(dir,'fixture.bin'), pins=join(dir,'pins.json');
    const put=(p,x)=>writeFileSync(p,JSON.stringify(x,null,2));
    put(trace,blank());
    assert.equal(run(['check',trace]).code,2);
    assert.equal(run(['template']).value.kind,'not-recorded');
    assert.equal(run(['plan']).value.length,PLAN.length);
    const t=fixture();
    writeFileSync(apk,apkBytes);put(trace,t);
    assert.throws(()=>run(['check',trace]),/supply-matching-apk/);
    assert.equal(run(['check',trace,apk]).code,2);
    t.kind='physical-tablet';put(trace,t);
    assert.equal(run(['check',trace,apk]).value.status,'awaiting-review');
    const trust=reviewed(t);put(pins,trust);put(trace,t);
    const pin=h(JSON.stringify(trust,null,2));
    assert.throws(()=>run(['check',trace,apk,pins,h('wrong')]),/untrusted-review-file/);
    const r=run(['check',trace,apk,pins,pin]);
    assert.equal(r.code,0);assert.equal(r.value.independentlyVerifiedDevice,false);
    assert.equal(r.value.status,'review-attested');
    t.signatures=null;at(t,'shutdown').counters.residualSessions=1;put(trace,t);
    assert.equal(run(['check',trace,apk]).code,3);
    writeFileSync(trace,'{"schema":"hidden",'+JSON.stringify(t).slice(1));
    assert.throws(()=>run(['check',trace,apk]),/noncanonical-file/);
    put(trace,t);
    const link=join(dir,'link');
    symlinkSync(trace,link);assert.throws(()=>run(['check',link,apk]));
    writeFileSync(trace,' '.repeat(1024*1024+1));
    assert.throws(()=>run(['check',trace,apk]),/invalid-input-size/);
  } finally { rmSync(dir,{recursive:true,force:true}); }
});
test('blank field guide covers the full schema and contains no pre-filled observation', () => {
  const guide=fields(), t=fixture();
  const names=x=>Object.keys(x).sort();
  const noResults=x=>x===null || (!!x && typeof x==='object' && Object.values(x).every(noResults));
  assert.equal(noResults(guide),true);
  assert.deepEqual(names(guide.run),names(t.run));
  for(const row of t.cases) {
    assert.deepEqual(names(guide.evidence),names(row.evidence));
    for(const key of ['app','privilege','broker','result','counters']) {
      assert.deepEqual(names(guide.evidence[key]),names(row.evidence[key]));
    }
    assert.deepEqual(names(guide.caseChecks[row.id]),names(row.evidence.checks));
    for (const worker of row.evidence.peakWorkloads) assert.deepEqual(names(guide.workloadFields),names(worker));
  }
  const trust=reviewed(t);
  assert.deepEqual(names(guide.trust),names(trust));
  assert.deepEqual(names(guide.signatures),names(t.signatures));
  assert.deepEqual(run(['fields']).value,guide);
  assert.equal(CHECK_COUNT,202);
});
test('reopening each PTY is sequential; duplicate setup and concurrent second owner are failures', () => {
  for(const id of ['pty-native','pty-script','pty-termux']) {
    const t=fixture();
    const e=at(t,id);
    e.broker.setupAttempts=1;rejectFlag(t,id,'broker-attempts');
    e.broker.setupAttempts=3;rejectFlag(t,id,'broker-attempts');
    e.broker.setupAttempts=2;e.peakWorkloads.push(actor(10120,'overlap'));rejectFlag(t,id,'unexpected-workloads');
  }
});

