// Offline preflight, not an input driver or a device-acceptance verifier.
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {isDeepStrictEqual as equal} from 'node:util';
import {SEED, FILE, ORIGINAL, APP, STOP_GATES, footer} from '../tablet-015/contract.mjs';
import {BUILD as BASE} from '../tablet-016/contract.mjs';

export const TARGET=Object.freeze({
  package:APP,versionName:'0.1.7',versionCode:8,signerSha256:BASE.signerSha256,
});
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
const marker='TX017CHECK', changed=digest(SEED+marker);
const restore='放弃修改，保留当前标签页';
const option='编辑器选项';
const noClaims=Object.freeze({
  sourceVerified:false,testsExecuted:false,apkVerified:false,
  deviceVerified:false,clipboardVerified:false,staleCallbackVerified:false,
});

function check(ok) { if (!ok) throw new Error('invalid preflight record'); }
function read(rel,hash) {
  const bytes=readFileSync(new URL(rel,import.meta.url));
  check(digest(bytes)===hash);
  return bytes.toString('utf8').trimEnd().split('\n');
}
const base=read('../../build-evidence/ide-preview-a99442f/test-results.tsv',
  '38c0c737e73951d9209142181c6d1058201d2356f6239322a4d3bac4b024d918');
const additions=read('delta.tsv',
  '961142a89ca444f41f910a05970f01fa6dfae257a352cc515b696a93538df83a');
const header='suite\tfile\ttest\tresult';
check(base.shift()===header && additions.shift()==='file\ttest\tcheckpoint');
const required=new Map();
function add(key,group) {
  check(!required.has(key));
  required.set(key,group);
}
for(const row of base) {
  const [suite,file,test,state,...more]=row.split('\t');
  check(!more.length && state==='pass');
  add([suite,file,test].join('\t'),'base016');
}
for(const row of additions) {
  const [file,test,group,...more]=row.split('\t');
  check(!more.length && ['ui18-green','ui19-green','ui19-red','ui20-controls'].includes(group));
  add(['ui',file,test].join('\t'),group);
}
export const MINIMUM=Object.freeze(Object.fromEntries(
  ['base016','ui18-green','ui19-green','ui19-red','ui20-controls'].map(k=>[k,[...required.values()].filter(x=>x===k).length])));
check(equal(Object.values(MINIMUM),[248,22,18,21,10]));

// Compare a supplied TSV to the reviewed lower bound. It is not a test runner.
// A new test beyond the lower bound is counted separately, never substituted.
export function coverage(version,raw) {
  check(version===TARGET.versionName+'+'+TARGET.versionCode);
  check(raw instanceof Uint8Array && raw.length>0 && raw.length<=262144);
  const data=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(raw);
  check(data.endsWith('\n') && !/[\r\0]/.test(data));
  const rows=data.slice(0,-1).split('\n');
  check(rows.shift()===header && rows.length>0);
  const seen=new Set(), missing={...MINIMUM};
  let additional=0;
  for(const row of rows) {
    const [suite,file,test,state,...more]=row.split('\t');
    const key=[suite,file,test].join('\t');
    check(!more.length && test && test.trim()===test && state==='pass' && !seen.has(key));
    seen.add(key);
    if(required.has(key)) missing[required.get(key)]--;
    else {
      check(suite==='ui' && /^flutter\/tianxuan_flutter_ui\/test\/[a-z0-9_]+_test\.dart$/.test(file));
      additional++;
    }
  }
  return {scope:'named-results-only',completeMinimum:Object.values(missing).every(n=>n===0),
    records:seen.size,missing,additional,...noClaims};
}

// Deliberately synthetic; neither a version string nor a planned signer proves installation.
export const STOPS=Object.freeze([...Object.keys(STOP_GATES),
  'wrong-archive','example-unknown','example-changed','process-changed','other-activity',
  'unexpected-modal','focus-moved','tab-changed','draft-changed','composing','saving','unclear']);
const state=(dirty,selection)=>({
  file:FILE,tabs:1,dirty,saveEnabled:dirty,selection,textSha256:dirty?changed:ORIGINAL,
  savedSha256:ORIGINAL,footer:footer(1,0),composing:false,saving:false,
});
export function plan(width) {
  check(width===479 || width===480);
  const narrow=width<480, events=[];
  const step=(key,control,observed)=>events.push({
    key,before:'eligible',control,after:'eligible',observed,
  });
  const draft=()=>state(true,SEED.length+marker.length);
  const clean=()=>state(false,SEED.length);
  step('identity',null,{...TARGET,archive:'synthetic-only'});
  step('ready',null,{project:'示例工作区',tabs:0,footer:footer(0,0)});
  step('finder','快速打开（Ctrl+P / ⌘P）',{directory:'示例工作区'});
  step('folder','src，文件夹',{directory:'src'});
  step('open','main.rs，文件',{...clean(),restoreVisible:false});
  step('focus','editor-at-end',{...clean(),focused:true});
  step('append',marker,draft());
  step('inspect',option,{font:13,wrap:false,menuRestore:narrow});
  step('dismiss','dismiss-menu',draft());
  for (const revision of [1,2]) {
    if (narrow) step('options'+revision,option,{menuRestore:true});
    step('ask'+revision,narrow?'放弃修改…':restore,{
      review:revision,title:'放弃修改？',path:FILE,saveAndClose:false,
      impact:'将丢弃未保存的改动，恢复到最近一次成功打开或保存时的内容。不会重新读取文件或关闭标签页。',
    });
    if (revision===1) step('cancel','继续编辑',{...draft(),reviewClosed:1});
    else step('confirm','放弃修改',{...clean(),reviewClosed:2,restoreVisible:false});
  }
  step('after',option,{font:13,wrap:false,menuRestore:false});
  step('done','dismiss-menu',clean());
  return {origin:'synthetic',scope:'isolated-seed-only',width,events};
}

export function rehearse(record) {
  const {width,events}=record??{};
  const expected=plan(width);
  check(Array.isArray(events) && events.length>0 && events.length<=expected.events.length &&
    equal(record,{...expected,events}));
  let reason=null;
  for(const [i,row] of events.entries()) {
    const model=expected.events[i];
    check(!reason);
    if(STOPS.includes(row?.before)) {
      check(equal(row,{key:model.key,before:row.before,control:null,after:null,observed:null}));
      reason=row.before;
    } else if(STOPS.includes(row?.after)) {
      check(equal(row,{...model,after:row.after,observed:null}));
      reason=row.after;
    } else check(equal(row,model));
  }
  return {scope:'synthetic-only',state:reason?'stopped':events.length===expected.events.length?
    'rehearsed':'partial',reason,...noClaims};
}

if(import.meta.main) {
  try {
    const args=process.argv.slice(2);
    if(!args.length) {
      console.log(JSON.stringify({target:TARGET,minimum:MINIMUM,routes:[479,480].map(w=>rehearse(plan(w)))}));
    } else {
      check(args.length===2 && args[0]==='--version');
      const chunks=[]; let size=0;
      for await(const chunk of process.stdin) {
        size+=chunk.length;
        check(size<=262144);
        chunks.push(chunk);
      }
      const outcome=coverage(args[1],Buffer.concat(chunks));
      console.log(JSON.stringify(outcome));
      if(!outcome.completeMinimum) process.exitCode=2;
    }
  } catch {
    console.log(JSON.stringify({status:'invalid-or-unreviewed'}));
    process.exitCode=1;
  }
}
