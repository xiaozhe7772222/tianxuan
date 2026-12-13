// Offline exercises only. This module cannot select an identity, build or install a package.
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {isDeepStrictEqual as same} from 'node:util';

const sha=b=>createHash('sha256').update(b).digest('hex');
const check=(ok)=>{if (!ok) throw new Error('plan evidence mismatch');};
export const OFFICIAL='top.wkbin.tianxuan';
export const OLD=Object.freeze({
  id:'top.wkbin.tianxuan.rewrite',version:'0.1.6+7',
  apk:'5499c69268a147d1e357f483eafa890fc7fc911a9b044c6732c4045f7f259aa2',
  certificate:'82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250',
});
export const PINS=Object.freeze({
  base:'01c9836255dc7016536610d9461b1493531b4196',
  ui:'00d3b5f0faaaf73971c42de1104d36d18e5070f2',
  samples:'bbe3431738c98ff74f5d943e22ee0c46680942f6',
  bridgeRustBlob:'89325e3a5c30936433e08388faca2aa88a05ee2c',
  symbol:'tianxuan_builtin_workspace_selftest_v1',
});
const boundary = {candidate:null,selectedRoute:null,apk:null,installAllowed:false,
  testedOnDevice:false,verifiedNativeCall:false,verifiedWorkspaceAccess:false};
const result = (state,info={})=>({...boundary,state,...info});

function pin(file,h) {
  const bytes=readFileSync(new URL(file,import.meta.url));
  check(sha(bytes)===h);
  return bytes;
}
function lines(bytes) {
  check(bytes instanceof Uint8Array && bytes.length>0 && bytes.length<=512*1024);
  const s=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(bytes);
  check(s.endsWith('\n') && !s.includes('\r'));
  return s.slice(0,-1).split('\n');
}
const header='suite\tfile\ttest\tresult';
function passed(bytes) {
  const data=lines(bytes);
  check(data.shift()===header);
  const keys=new Set();
  for(const row of data) {
    const [suite,path,name,status,...extra]=row.split('\t');
    const prefix=new Map([['ui','flutter/tianxuan_flutter_ui/test/'],['app','tablet_app/test/'],
      ['diagnostics','tablet_app/diagnostics/']]).get(suite);
    check(prefix && path?.startsWith(prefix) && /^[a-zA-Z0-9_/-]+_test\.dart$/.test(path)
      && !path.includes('//') && name?.trim() && !/[\x00-\x1f\x7f]/.test(name)
      && status==='pass' && !extra.length && !keys.has(row));
    keys.add(row);
  }
  return keys;
}
export function baseline() {
  const old=passed(pin('../../build-attempts/ide-preview-01c9836/test-results.tsv',
    'c45cbdb50ce4ce4ee14d13e55ad5bfe550e92aad81e82c0be80c4f0543233922'));
  const more=new Set(lines(pin('./ui22-tests.txt',
    'ce9e43506696e5bf9308cff71c229ec16cacae0b0cd4a54a8afa3b345d27038b')).map(s=>{
    const [,file,name]=/^(test\/directory_controls_(?:input|stale)_test\.dart): (.+)$/.exec(s);
    return ['ui','flutter/tianxuan_flutter_ui/'+file,name,'pass'].join('\t');
  }));
  check(old.size===342 && more.size===18 && [...more].every(k=>!old.has(k)));
  check([...more].filter(s=>s.includes('/directory_controls_stale_test.dart\t')).length===8);
  return {old,more};
}
export function compare(bytes) {
  const {old,more}=baseline(),got=passed(bytes);
  const priorMissing=[...old].filter(k=>!got.has(k)).length;
  const ui22Missing=[...more].filter(k=>!got.has(k)).length;
  return result(priorMissing || ui22Missing?'incomplete':'row-floor-only',
    {priorMissing,ui22Missing,extraRows:[...got].filter(k=>!old.has(k)&&!more.has(k)).length,
     newDartTestsChecked:false,rustTestsChecked:false,logsChecked:false});
}

// Symbolic values only: no claim about any chosen ID, actual device, archive or consent.
export const routes=Object.freeze({
  retained:Object.freeze({id:'same-preview',certificate:'original-preview',target:'separate-disposable-lab'}),
  coexist:Object.freeze({id:'fresh-unoccupied',certificate:'separately-reviewed',target:'parallel-sandbox'}),
});
export const requirements=Object.freeze(['choice','frozenSourceAndVersion','newArchiveAndSigner',
  'manifestAndAuthorities','noSharedUserOrData','inventoryBefore','noChangeToOldOrOfficial',
  'stopWithoutUninstall','explicitTestApproval']);
export function routeFixture(route,shape,flags) {
  if (typeof route!=='string' || !Object.hasOwn(routes,route) || !same(shape,routes[route]) ||
      !same(flags,requirements)) return result('blocked');
  return result('synthetic-route-only');
}
export const ready=Object.freeze({screen:'on',lock:'unlocked',focused:true,front:'unique-candidate',
  identity:'exact-installed-hash-version-id-signer',session:'same-fixture',overlay:'expected',target:'current'});
export function windowFixture(before,after) {
  if (!same(before,ready)) return result('stop-before-input');
  if (!same(after,ready)) return result('stop-without-success-observation');
  return result('synthetic-window-only');
}
export const codes=Object.freeze([[1,101],[2,102],[3,103],[4,104],[5,105]].map(x=>Object.freeze(x)));
export function sampleFixture(before,after,probe) {
  const focus=windowFixture(before,after);
  if (focus.state!=='synthetic-window-only') return focus;
  if (!probe || !same(Object.keys(probe).sort(),['afterCounts','autorun','beforeCounts','explicit','kind','returns','symbol','taskAbi','taskChecks']) || probe.kind!=='synthetic' || probe.explicit!==true ||
      probe.taskAbi!==1 || !same(probe.taskChecks,[[0,1,1],[6,1,0]]) ||
      probe.symbol!==PINS.symbol || probe.autorun!==false) return result('blocked');
  if (!same(probe.beforeCounts,probe.afterCounts) || !same(probe.beforeCounts,[0,0]))
    return result('unexpected-probe');
  if (probe.returns===null) return result('raw-values-unobserved');
  if (!same(probe.returns,codes)) return result('unexpected-probe');
  return result('synthetic-probe-only',{normal:2,faultHandling:3});
}

if (import.meta.main) {
  try {
    let out;
    if (process.argv.length===2) {
      const {old,more}=baseline();
      out=result('plan-only',{baseChecks:old.size,ui22Delta:more.size,minimumRows:old.size+more.size});
    } else {
      check(process.argv.length===3 && process.argv[2]==='--rows');
      const chunks=[];let n=0;
      for await(const chunk of process.stdin) {n+=chunk.length;check(n<=512*1024);chunks.push(chunk);}
      out=compare(Buffer.concat(chunks));
    }
    console.log(JSON.stringify(out));
    if(out.state==='incomplete') process.exitCode=2;
  } catch {console.log(JSON.stringify(result('invalid')));process.exitCode=1;}
}
