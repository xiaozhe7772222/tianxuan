import {isDeepStrictEqual as eq} from 'node:util';
import {SCHEMA, BUILD, IDENTITY, STEPS, STOP_GATES, VISUAL, ready, view} from './contract.mjs';
import {archive,published} from './archive.mjs';

const MAX=65536;
const hex=(v,n)=>typeof v==='string' && v.length===n && /^[0-9a-f]+$/.test(v) && new Set(v).size>1;
const exact=(obj,keys)=>obj && typeof obj==='object' && !Array.isArray(obj) &&
  Object.keys(obj).length===keys.length && keys.every(k=>Object.hasOwn(obj,k));
class Invalid extends Error {}
function need(v,reason='invalid-record') {if (!v) throw new Invalid(reason);}
function decode(raw) {
  need(raw instanceof Uint8Array && raw.length>0 && raw.length<=MAX,'size');
  try {
    const text=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(raw);
    need(text.endsWith('\n') && !text.includes('\r'));
    const lines=text.slice(0,-1).split('\n');
    need(lines.length<=STEPS.length+1);
    return lines.map(s=>{const row=JSON.parse(s); need(JSON.stringify(row)===s); return row;});
  } catch {throw new Invalid('ndjson');}
}

export function inspect(raw,path) {
  const [h,...events]=decode(raw);
  const {origin,run}=h??{};
  const sim=origin==='synthetic', stat=origin==='static-apk', physical=origin==='physical-tablet';
  need(eq(h,{schema:SCHEMA,origin,run,candidate:BUILD,scope:'isolated-example-read-only',privilegedInput:false}),'candidate');
  need(stat?(run===null && !events.length):events.length>0 &&
    (sim?run==='fixture-016':physical && hex(run,32)),'origin');
  let proofs,hasArchive;
  try {proofs=published();} catch {throw new Invalid('build-receipts');}
  try {hasArchive=archive(path);} catch {throw new Invalid('archive-mismatch');}
  const seen=new Set(), sights=[], unavailable=[];
  let terminal=null,reason=null,last='',session=null,inputs=0;
  for (const [i,row] of events.entries()) {
    const {step,operation,observation,footer}=STEPS[i];
    const visual=VISUAL.includes(step);
    need(!terminal && exact(row,['seq','run','timeUtc','source','proof','step','gate','operation',
      'state','postGate','observation','footer']) && row.seq===i+1 && row.run===run && row.step===step,'order');
    const {source,proof,gate,state,timeUtc:t}=row;
    need(typeof t==='string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(t) &&
      Number.isFinite(Date.parse(t)) && t===new Date(t).toISOString() && t>last,'clock');
    last=t;
    if (sim) {
      need(source==='fixture' && proof==='fixture-016-'+row.seq &&
        t==='2000-01-04T00:00:'+String(row.seq).padStart(2,'0')+'.000Z','fixture');
    } else {
      const methods=state==='stop' || step==='foreground'?['device-state']:
        i===0?['package-check']:visual?['user-visual','reviewer-visual','reviewed-crop','ui-automator']:
        ['manual','ui-automator'];
      need(methods.includes(source) && !t.startsWith('2000-01-0') && hex(proof,64) && !proofs.has(proof),'proof');
      proofs.add(proof);
    }
    let block=Object.keys(STOP_GATES).find(k=>eq(gate,STOP_GATES[k]));
    if (!block && (i!==0 || state==='stop')) {
      const {instance,example}=gate??{};
      const alias=(x,suffix)=>sim?['first-'+suffix,'other-'+suffix].includes(x):hex(x,16);
      need(alias(instance,'process') && (example===null || alias(example,'example')) &&
        instance!==example && eq(gate,ready(instance,example)),'foreground');
      if (example===null) block='example-unknown';
      else if (session && session.instance!==instance) block='process-changed';
      else if (session && session.example!==example) block='example-changed';
      else session=gate;
    }
    if (block) {
      need(state==='stop' && row.operation===null && row.observation===null &&
        row.footer===null && row.postGate===null,'input-while-blocked');
      terminal='blocked'; reason=block; continue;
    }
    need((i!==0 || gate===null) && eq(row.operation,operation) && ['failed','recorded'].includes(state),'operation');
    if (operation!==null) inputs++;
    if (state==='failed') {
      need(row.postGate===null && row.footer===null && exact(row.observation,['reason']) &&
        ['target-lost','unexpected-prompt','unreadable','wrong-colors','search-mismatch','text-changed',
         'selection-changed','counter-changed','status-mismatch','unexpected-result'].includes(row.observation.reason));
      if (row.observation.reason==='wrong-colors') need(visual && source!=='ui-automator','visual-method');
      terminal='failure-recorded'; reason=row.observation.reason; continue;
    }
    need(eq(row.postGate,operation===null && !visual?null:session) && row.footer===footer,'post-gate-or-counter');
    if (i===0 && !eq(row.observation,IDENTITY)) {
      const o=row.observation;
      need(o===null || (exact(o,Object.keys(IDENTITY)) && o.package===BUILD.package &&
        typeof o.versionName==='string' && /^\d{1,5}\.\d{1,5}\.\d{1,5}$/.test(o.versionName) &&
        Number.isSafeInteger(o.versionCode) && o.versionCode>0 && hex(o.apkSha256,64) && hex(o.signerSha256,64)));
      terminal='blocked'; reason=o===null?'identity-unknown':'wrong-identity'; continue;
    }
    if (visual) {
      const method=row.observation?.method;
      need((sim?['fixture','ui-automator'].includes(method):method===source) &&
        eq(row.observation,view(method)),'visual-method');
      if (method==='ui-automator') unavailable.push(step);
      else sights.push(method);
    } else need(eq(row.observation,observation),'observation');
    seen.add(step);
  }
  const complete=seen.has('options'), colorPair=sights.length===2;
  const state=terminal??(stat?'static-only':!complete?'partial':!colorPair?'missing-visual-evidence':'sequence-complete');
  const status=sim?'synthetic-only':state!=='sequence-complete'?state:hasArchive?'physical-record-consistent':'archive-required';
  return {
    origin,status,state,reason,archiveHashChecked:hasArchive,publishedReceiptsChecked:true,
    inputEventsInRecord:inputs, nextUnrecorded:STEPS[seen.size]?.step??null,
    coverageInRecord:{
      installedIdentityMatched:seen.has('installed'),unlockedTarget:seen.has('foreground'),
      searchAndCleanSelection:seen.has('closeFind'),menuBrightLabel:complete,
      missingVisualSteps:unavailable,visualPairRecorded:colorPair,
      userReportedBoth:physical && colorPair && sights.every(m=>m==='user-visual'),
      reviewedCropCount:sights.filter(m=>m==='reviewed-crop').length,
    },
    independentlyVerifiedDevice:false,independentlyVerifiedColor:false,
    signatureReverified:false,saveVerified:false,permissionsVerified:false,fullParity:false,
  };
}

export async function run(stream,args=[]) {
  try {
    need(args.length===0 || (args.length===2 && args[0]==='--apk' &&
      typeof args[1]==='string' && args[1] && !args[1].startsWith('--')),'arguments');
    let size=0;const chunks=[];
    for await (const part of stream) {
      const b=Buffer.from(part);
      size+=b.length;need(size<=MAX,'size');
      if (b.length) chunks.push(b);
    }
    const result=inspect(Buffer.concat(chunks),args[1]);
    return {result,code:result.status==='physical-record-consistent'?0:result.status==='failure-recorded'?3:2};
  } catch(e) {
    return {code:1,result:{status:'invalid',reason:e instanceof Invalid?e.message:'invalid-input'}};
  }
}
if (import.meta.main) {
  const {result,code}=await run(process.stdin,process.argv.slice(2));
  console.log(JSON.stringify(result));process.exitCode=code;
}
