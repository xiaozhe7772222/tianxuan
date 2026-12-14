// Parse the two complete pinned Kotlin files. Inventory and compare local
// source/fixture anchors only; never import or run the fixture generators.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { contextPsi,pinned } from './kotlin-offline.mjs';
import { evidence } from './context-evidence.mjs';
import { functions,members,fields } from './context-bindings.mjs';

const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/context-inventory.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const ids={P:'74699144a22016b363ffcd11bd8f8a1ad9803a1e',T:'6cc9e454f8aa152a7835a66109f6fce13d12beb8'};
const policy=pinned(root,'ContextWindowPolicy',ids.P);
const tests=pinned(root,'ContextWindowPolicyTest',ids.T);
const text=name=>readFileSync(new URL('../'+name,import.meta.url),'utf8');
const sha=s=>createHash('sha256').update(s).digest('hex');
const out=[];
function emit(...record) {
  assert(record.every(value=>value!=null && !/[\r\n\t]/.test(value)));
  out.push(record.join('\t'));
}
emit('baseline','v0.46.0','4fd6a503b33ec1888824957bfdbbd71735716024');
for(const [tag,source] of [['P',policy],['T',tests]]){
  assert(source.endsWith('\n'));
  emit('source',tag,'ContextWindowPolicy'+(tag==='T'?'Test':'')+'.kt',ids[tag],
    source.split('\n').length-1,sha(source));
}
const nodes=new Map();
const parsed=contextPsi(lib,policy,tests);
for(const record of parsed.trimEnd().split('\n')){
  const data=record.split('\t');
  assert.equal(data.length,11);
  const [tag,id,parent,start,at,end,kind,name,type,defaultValue,modifiers]=data;
  const key=tag+id;
  const owner=parent==='0'?null:nodes.get(tag+parent);
  assert(!nodes.has(key) && (owner || parent==='0'));
  assert(+start<=+at && +at<=+end && +end<=(tag==='P'?1109:893));
  nodes.set(key,{key,tag,owner,start:+start,at:+at,end:+end,kind,name,type,defaultValue,
    modifiers,parts:data,children:[]});
  if(owner) owner.children.push(nodes.get(key));
}
const all=Array.from(nodes.values());
const p=all.filter(n=>n.tag==='P');
const t=all.filter(n=>n.tag==='T');
assert.deepEqual([p.length,t.length],[768,561]);

const routes=new Map();
const suites=new Map();
const testScripts=new Map();
for(const entry of evidence){
  const {step,script,fixture,test,cases}=entry;
  assert(!suites.has(step));
  suites.set(step,entry);
  const driver=text(script);
  const data=text(fixture);
  const rust=text(test);
  assert(driver.includes('kotlin(lib,') && rust.includes('#[test]') && data.length>0);
  const spans=Array.from(driver.matchAll(/lines\((?:context|tests),\s*(\d+),\s*(\d+)\)/g),
    m=>[Number(m[1]),Number(m[2])]);
  const found=t.filter(n=>n.kind==='test' &&
    spans.some(([a,b])=>a<=n.at+1 && n.end-1<=b)).map(n=>n.at);
  assert.deepEqual(found,cases,'Unmapped or missing test body: '+script);
  for(const line of cases){
    assert(!testScripts.has(line));
    testScripts.set(line,step);
  }
  emit('evidence','R'+step,script,fixture,test,cases.join(',')||'-',Buffer.byteLength(data),sha(data));
}
assert.equal(suites.size,18);
assert.equal(testScripts.size,42);

function route(node,step,target,form) {
  assert(node && !routes.has(node.key),'Duplicate or missing route');
  assert(suites.has(step),'Unknown evidence checkpoint');
  routes.set(node.key,{step:'R'+step,target,form});
}
function find(line,kind,name) {
  const list=p.filter(n=>n.at===line && n.kind===kind && n.name===name);
  assert.equal(list.length,1,kind+' '+name+' at '+line);
  return list[0];
}
function rustPath(module){
  if(module==='text') return 'src/message/text.rs';
  if(module==='lib'||module==='context') return 'src/'+module+'.rs';
  return 'src/context/'+module+'.rs';
}
function anchor(module,symbol,scope) {
  const file=rustPath(module);
  const rows=text(file).split('\n');
  const matches=[];
  let inScope=!scope;
  for(const [index,line] of rows.entries()){
    if(scope && line.startsWith('pub struct '+scope+' {')) inScope=true;
    if(scope && line==='}') inScope=false;
    if(inScope && !line.trimStart().startsWith('//') && line.replace(/<'[a-z]+>/g,'').includes(symbol)) matches.push(index+1);
  }
  assert.equal(matches.length,1,file+': '+symbol);
  return file+':'+matches[0];
}
function checkInput(node,module,line,sourceName,target) {
  const content=text(rustPath(module));
  const body=content.split('\n').slice(line-1).join('\n').split('\n}')[0];
  const signature=body.split('{')[0];
  if(node.at===184 && sourceName!=='output'){
    assert(content.includes('Family::Process => (4, 2, 8, 300)'));
    assert(content.includes('[列表 已压缩'));
    assert.equal(target,({head:'4',tail:'2',label:'列表'})[sourceName]);
    return;
  }
  if(node.at===570 && ['from','limit'].includes(target)){
    assert(body.includes('let '+(target==='from'?'mut ':'')+target+' = '));
    return;
  }
  if(target==='view.base.original'){
    assert(body.includes('view.base().original()'));
    return;
  }
  for(const part of target.split('+')){
    const [arg,field]=part.split('.');
    const argument=arg==='self'?/\bself\b/:new RegExp('\\b'+arg+'\\s*:');
    assert(argument.test(signature),node.name+' argument '+target);
    if(field){
      const owner=arg==='inputs'?'usage':
        (arg==='window'||field==='model_id'||field==='provider_id')?'context':
        field==='rows'?'boundary':'folding';
      const declared=text(rustPath(owner));
      assert(new RegExp('^\\s*(?:pub )?'+field+':','m').test(declared),node.name+' field '+target);
    }
  }
}
for(const [line,name,step,module,rust,params,form] of functions) {
  const node=find(line,'function',name);
  const path=anchor(module,'fn '+rust+'(');
  route(node,step,path+'#'+rust,form);
  const args=node.children.filter(n=>n.kind==='param');
  const mapped=params?params.split(' ').map(p=>p.split(':')):[];
  assert.deepEqual(args.map(n=>n.name),mapped.map(([key])=>key),name);
  args.forEach((param,i)=>{
    const target=mapped[i][1];
    checkInput(node,module,Number(path.split(':')[1]),param.name,target);
    route(param,step,target,'argument');
  });
}
for(const [line,kind,name,step,module,marker,form] of members){
  const node=find(line,kind,name);
  const target=anchor(module,marker);
  if(kind==='constant'){
    // The pinned numeric constants are scalars or a single multiplication
    // expression. Compare text after digit-group normalization, without eval.
    const actual=text(rustPath(module)).split('\n')[Number(target.split(':')[1])-1];
    const normalize=s=>s.replace(/[\s_]/g,'');
    assert.equal(normalize(actual.split('=')[1].split(';')[0]),normalize(node.defaultValue),name);
  }
  route(node,step,target+'#'+marker,form);
}
for(const [line,name,scope,rust,type] of fields) {
  const field=find(line,'field',name);
  assert.equal(field.owner.name,scope);
  route(field,40,anchor('usage','pub '+rust+': '+type+',',scope)+'#'+scope+'.'+rust,type);
}
const signatures=['object','class','constructor','field','companion','property','computed',
  'getter','constant','function','param'];
for(const n of p.filter(n=>signatures.includes(n.kind))) assert(routes.has(n.key),n.kind+' '+n.at+' '+n.name);

// Syntactic references in the *one pinned test file*, not runtime coverage.
// Disambiguate the only overload only when the argument names prove it.
const refs=t.filter(n=>n.kind==='reference'&&n.type==='call');
const linked=new Set();
for(const node of p.filter(n=>n.kind==='function')){
  const direct=refs.filter(reference=>{
    if(reference.name!==node.name) return false;
    if(reference.name!=='computeKeepFromIndex') return true;
    const names=reference.defaultValue.split(',');
    assert(!names.slice(3).includes('_'),'Unresolved positional overload');
    return node.at===(names.includes('retention')?64:501);
  });
  for(const reference of direct){
    assert(!linked.has(reference.key));
    linked.add(reference.key);
  }
  const status=direct.length?'named-in-test-source':
    node.modifiers==='private'?'private-no-direct-call':'public-no-direct-call';
  emit('reference-check',node.key,node.at,node.name,status,
    direct.map(n=>n.at).join(',')||'-',routes.get(node.key).step);
}
assert.equal(linked.size,refs.length);
const owners=new Map();
function enclosing(node,kind){
  for(let n=node;n;n=n.owner) if(n.kind===kind) return n;
  return null;
}
for(const test of t.filter(n=>n.kind==='test')){
  const step=testScripts.get(test.at);
  const driver=suites.get(step);
  assert(driver);
  const mode=test.at===11?'inline-body':test.at===873?'static-schema':'isolated-method';
  route(test,step,driver.script,mode);
  const body=t.filter(n=>enclosing(n,'test')===test);
  const assertions=body.filter(n=>n.kind==='assert');
  const references=body.filter(n=>n.kind==='reference');
  assert(assertions.length>0);
  emit('case',test.key,test.at,test.end,'R'+step,mode,assertions.map(n=>n.at).join(','),
    references.map(n=>n.at+':'+n.name).join(',')||'-',test.name);
}
for(const helper of t.filter(n=>n.kind==='function')){
  assert.equal(helper.name,'estimateMessageTokens');
  assert(text(suites.get(29).script).includes('lines(tests,884,893)'));
  route(helper,29,suites.get(29).script,'test-helper');
}

const inventoryKinds=new Set(['local-val','local-var','binding','lambda','destructure','lambda-param',
  'loop-param','local-fn','if','when','case','loop','break','continue','return','short','safe','assert','reference']);
for(const n of all){
  let ancestor=n;
  while(ancestor && !routes.has(ancestor.key)) ancestor=ancestor.owner;
  if(!ancestor){
    assert(['import','package'].includes(n.kind)||(n.tag==='T'&&n.kind==='class'));
    emit('node',...n.parts,'-','-','-','container');
    continue;
  }
  const info=routes.get(ancestor.key);
  const inherited=ancestor!==n;
  if(inherited) assert(inventoryKinds.has(n.kind)||(n.tag==='T'&&n.kind==='param'),
    n.key+': '+n.kind+' missing individual mapping');
  emit('node',...n.parts,ancestor.key,info.step,inherited?'-':info.target,
    inherited?'syntax-only':info.form);
  if(!inherited) owners.set(n.key,info);
}
assert.equal(owners.size,routes.size);
for(const tag of ['P','T']){
  const counts=new Map();
  for(const n of all.filter(n=>n.tag===tag)) counts.set(n.kind,(counts.get(n.kind)??0)+1);
  for(const name of Array.from(counts.keys()).sort()) emit('count',tag,name,counts.get(name));
}
process.stdout.write(out.join('\n')+'\n');
