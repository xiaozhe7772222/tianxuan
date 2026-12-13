import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { CAPABILITY, SCHEMA, FIXTURE_SHA256, MISSING, DENIED, decode, projection, verifyFixture }
  from './registered-read.mjs';

const fixture=readFileSync(new URL('./chroot-read-v1.ndjson', import.meta.url));
const lines=fixture.toString('utf8').trimEnd().split('\n');
const raw=x=>Buffer.from(JSON.stringify(x));
const fresh=(i=0)=>JSON.parse(lines[i]);
const success=fresh(), first=raw(success), registration=success.identity;
const max='18446744073709551615';
const current='9007199254740993';
const projectionOf=buf=>projection(buf,registration,current,current);
const unknown=report=>{
  assert.deepEqual(Object.keys(report).sort(),['activeBackend','commandExecution','health','pty',
    'read','root','shizuku','workspaceRead','workspaceWrite']);
  for(const [k,v] of Object.entries(report)) if(k!=='read')assert.equal(v,null);
};

test('all 17 Rust variants match the frozen byte stream, status and distinct reason',()=>{
  assert.deepEqual(verifyFixture(fixture),{scope:'synthetic-registered-metadata-only',bytes:3265,
    sha256:FIXTURE_SHA256,total:17,supported:1,missing:4,denied:12,
    verifiedDevice:false,verifiedExecution:false,verifiedRoot:false});
  assert.equal(new Set([...MISSING,...DENIED]).size,16);
  const expected=[[null,'supported'],...MISSING.map(x=>[x,'missing']),...DENIED.map(x=>[x,'denied'])];
  for(const [i,line] of lines.entries()) {
    const item=decode(Buffer.from(line));
    assert.equal(item.schema,SCHEMA);assert.equal(item.capability,CAPABILITY);
    assert.deepEqual([item.reason,item.status],expected[i]);assert.ok(Object.isFrozen(item));
    if(i!==0) {assert.equal(item.identity,null);assert.equal(item.verifiedBackend,null);}
  }
});
test('all six envelope keys required on each row; no extensions, duplicate keys or ambiguous bytes',()=>{
  for(const [i,line] of lines.entries()) {
    const r=fresh(i);
    for(const key of Object.keys(r)) {
      const v={...r};delete v[key];assert.throws(()=>decode(raw(v)));
      const dupe='{' + JSON.stringify(key)+':null,'+line.slice(1);
      assert.throws(()=>decode(Buffer.from(dupe)));
    }
    for(const patch of [{extra:1},{status:'ok'},{schema:'v2'},{capability:'enter_chroot'},
      {verifiedBackend:'chroot'},{reason:'host-path'},{__extra:null}]) {
      assert.throws(()=>decode(raw({...r,...patch})));
    }
  }
  for(const bad of [Buffer.alloc(0),Buffer.alloc(641,65),Buffer.from([0xff]),Buffer.from('{'),
    Buffer.from('null'),Buffer.from('{}'),Buffer.from('[]'),Buffer.concat([first,Buffer.from('\n')]),
    Buffer.from(lines[0].replace('supported','s\\u0075pported')),Buffer.from(' '+lines[0]),first.toString()]) {
    assert.throws(()=>decode(bad));
  }
});
test('all 16 negative variants clear identity and registered source; reasons never migrate across classes',()=>{
  for(let i=1;i<lines.length;i++) {
    const row=fresh(i);
    for(const reason of row.status==='missing'?DENIED:MISSING) {
      assert.throws(()=>decode(raw({...row,reason})));
    }
    for(const patch of [{reason:null},{identity:registration},{verifiedBackend:'registered_chroot'},
      {status:'supported'},{reason:'unknown'}]) assert.throws(()=>decode(raw({...row,...patch})));
    assert.equal(projectionOf(first).read,'metadata-match');
    const next=projectionOf(raw(row));
    assert.equal(next.read,row.status);unknown(next);
  }
  for(const reason of [...DENIED,...MISSING])assert.throws(()=>decode(raw({...success,reason})));
});
test('supported identity has exactly five top-level fields and two distinct objects',()=>{
  for(const path of ['identity','rootfs','release']) {
    const target=x=>path==='identity'?x.identity:x.identity[path];
    for(const name of Object.keys(target(success))) {
      const row=fresh();delete target(row)[name];assert.throws(()=>decode(raw(row)),name);
    }
    const row=fresh();target(row).path='not-allowed';assert.throws(()=>decode(raw(row)));
  }
  const same=fresh();Object.assign(same.identity.release,same.identity.rootfs);
  assert.throws(()=>decode(raw(same)));
  for(const source of ['etc','usr_lib']) {
    const a=fresh();a.identity.release.source=source;assert.equal(decode(raw(a)).identity.release.source,source);
  }
  for(const source of ['usr/lib','Etc','etc/os-release','',null,1]) {
    const a=fresh();a.identity.release.source=source;assert.throws(()=>decode(raw(a)));
  }
});
test('identifiers preserve the Rust grammar, distinct distro/OS labels, exact lengths and ASCII',()=>{
  for(const [key,maxLength] of [['registrationLabel',64],['distroId',32],['osId',64]]) {
    for(const value of ['a','9','a_-09','x'.repeat(maxLength),...(key==='osId'?['a.b','v1.0']:[])]) {
      const a=fresh();a.identity[key]=value;assert.equal(decode(raw(a)).identity[key],value);
    }
    for(const bad of ['',null,7,'x'.repeat(maxLength+1),'.x','-a','_a','a/b','a\0','a\n','é','A','aaa b',
      ...(key==='osId'?[]:['a.b'])]) {
      const a=fresh();a.identity[key]=bad;assert.throws(()=>decode(raw(a)));
    }
  }
  const input=fresh();Object.assign(input.identity,{registrationLabel:'x'.repeat(64),distroId:'y'.repeat(32),osId:'z'.repeat(64)});
  Object.assign(input.identity.rootfs,{device:max,inode:max});
  Object.assign(input.identity.release,{device:'18446744073709551614',inode:max});
  assert.ok(raw(input).length<=640);assert.deepEqual(decode(raw(input)),input);
  assert.notEqual(registration.distroId,registration.osId);
});
test('each device and inode remains a canonical unsigned 64-bit decimal string without Number rounding',()=>{
  const allowed=['1','9007199254740991','9007199254740992','9007199254740993',max];
  for(const obj of ['release','rootfs'])for(const field of ['device','inode']) {
    for(const value of [...allowed,...(field==='device'?['0']:[])]) {
      const item=fresh();item.identity[obj][field]=value;
      assert.equal(decode(raw(item)).identity[obj][field],value);
    }
    for(const value of [undefined,null,false,1,Number.MAX_SAFE_INTEGER,'00','01','-1','+1','1e3','1.0',
      '','1 ',' 1','０','0x20','18446744073709551616','1'.repeat(21),...(field==='inode'?['0']:[])]) {
      const item=fresh();item.identity[obj][field]=value;assert.throws(()=>decode(raw(item)));
    }
  }
});
test('all eight expected identity leaves and the independent epoch must bind to the current observation',()=>{
  const changes=[['registrationLabel','changed'],['distroId','changed'],['osId','changed'],
    ['rootfs.device','1'],['rootfs.inode','9007199254740992'],['release.source','etc'],
    ['release.device','20'],['release.inode','9007199254740992']];
  for(const [path,value] of changes) {
    const expected=structuredClone(registration);
    const keys=path.split('.');const key=keys.pop();
    keys.reduce((obj,k)=>obj[k],expected)[key]=value;
    const result=projection(first,expected,current,current);unknown(result);assert.equal(result.read,'unconfirmed');
  }
  for(const pair of [[current,'9007199254740992'],['0','0'],[null,null],[1,1],['001','001'],
    ['18446744073709551616','18446744073709551616']]) {
    const result=projection(first,registration,...pair);unknown(result);assert.equal(result.read,'unconfirmed');
  }
  assert.equal(projection(first,null,current,current).read,'unconfirmed');
});
test('no row, expired observation or corrupt response ever grants execution, PTY, root or workspace access',()=>{
  for(const line of lines) {
    const sample=Buffer.from(line);
    unknown(projectionOf(sample));unknown(projection(sample,registration,'3','4'));
    const corrupt=projectionOf(sample.subarray(0,-1));unknown(corrupt);assert.equal(corrupt.read,'invalid');
  }
  const positive=projectionOf(first);assert.ok(Object.isFrozen(positive));
  assert.equal(positive.read,'metadata-match');assert.equal(Object.values(positive).filter(x=>x!==null).length,1);
});
test('exact corpus: omitted, duplicated, reordered, changed or unframed records are rejected',()=>{
  const batch=lines=>Buffer.from(lines.join('\n')+'\n');
  for(let i=0;i<lines.length;i++) {
    assert.throws(()=>verifyFixture(batch(lines.filter((_,j)=>i!==j))));
    assert.throws(()=>verifyFixture(batch([...lines,lines[i]])));
    const swap=[...lines],j=(i+1)%lines.length;[swap[i],swap[j]]=[swap[j],swap[i]];
    assert.throws(()=>verifyFixture(batch(swap)));
  }
  const changed=[...lines];changed[0]=changed[0].replace('synthetic-registered','valid-but-different');
  assert.throws(()=>verifyFixture(batch(changed)),/fixture-digest/);
  for(const bad of [fixture.subarray(0,-1),Buffer.from(fixture.toString().replaceAll('\n','\r\n')),
    Buffer.concat([fixture,Buffer.from('\n')]),Buffer.alloc(10900,10)])assert.throws(()=>verifyFixture(bad));
});
