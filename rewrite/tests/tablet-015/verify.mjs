import { isDeepStrictEqual as equal } from 'node:util';
import { APP, SCHEMA, IDENTITY, BUILD, STEPS, STOP_GATES, ready } from './contract.mjs';
import { records, verifyArchive } from './archive.mjs';

const MAX = 64 * 1024;
const hex = (x,n) => typeof x === 'string' && x.length === n && /^[a-f0-9]+$/.test(x) && new Set(x).size>1;
const obj = (v,keys) => v !== null && typeof v === 'object' && !Array.isArray(v) &&
  Object.keys(v).length === keys.length && keys.every(k=>Object.hasOwn(v,k));
class Invalid extends Error {}
function check(value,reason) { if (!value) throw new Invalid(reason); }

function decode(bytes) {
  check(bytes instanceof Uint8Array && bytes.length && bytes.length <= MAX,'size');
  let text;
  try { text = new TextDecoder('utf8',{fatal:true,ignoreBOM:true}).decode(bytes); }
  catch { throw new Invalid('utf8'); }
  check(text.endsWith('\n') && !text.includes('\r'),'framing');
  const rows = text.slice(0,-1).split('\n');
  check(rows.length <= STEPS.length+1,'row-count');
  return rows.map(line => {
    // Compact canonical JSON forbids duplicate keys and alternate number encodings.
    try {
      const row = JSON.parse(line);
      check(JSON.stringify(row) === line,'json');
      return row;
    } catch { throw new Invalid('json'); }
  });
}

function origin(header,count) {
  check(obj(header,['schema','origin','run','candidate','scope','privilegedInput']) &&
    header.schema === SCHEMA && equal(header.candidate,BUILD) &&
    header.scope === 'isolated-example-read-only' && header.privilegedInput === false,'scope');
  switch (header.origin) {
    case 'static-apk': check(header.run === null && count === 0,'static-with-events'); break;
    case 'synthetic': check(header.run === 'fixture-015' && count>0,'fixture-run'); break;
    case 'physical-tablet': check(hex(header.run,32) && count>0,'tablet-run'); break;
    default: throw new Invalid('origin');
  }
}

function installed(row) {
  if (row === null) return 'identity-unavailable';
  check(obj(row,Object.keys(IDENTITY)),'identity-fields');
  const {package:pkg, versionName, versionCode, apkSha256, signerSha256} = row;
  if (pkg !== APP) {
    check([null,'other'].includes(pkg) && [versionName,versionCode,apkSha256,signerSha256]
      .every(v=>v===null),'foreign-detail');
    return pkg === 'other' ? 'other-package' : 'identity-unavailable';
  }
  check((versionName === null || (typeof versionName === 'string' && /^\d{1,5}\.\d{1,5}\.\d{1,5}$/.test(versionName))) &&
    (versionCode === null || (Number.isSafeInteger(versionCode) && versionCode>0)) &&
    [apkSha256,signerSha256].every(x=>x===null || hex(x,64)),'identity-value');
  if (Object.values(row).includes(null)) return 'identity-unavailable';
  if (versionName !== BUILD.versionName || versionCode !== BUILD.versionCode) return 'wrong-version';
  if (apkSha256 !== BUILD.apkSha256) return 'wrong-apk';
  if (signerSha256 !== BUILD.signerSha256) return 'wrong-signer';
  return null;
}

function envelope(row,ctx,index) {
  check(obj(row,['seq','run','timeUtc','source','proof','step','gate','operation','state','postGate','observation','footer']),
    'event-fields');
  check(row.seq === index+1 && row.step === STEPS[index].step && row.run === ctx.run,'order');
  check(['recorded','stop','failed'].includes(row.state),'state');
  const t = row.timeUtc;
  check(typeof t === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(t) &&
    Number.isFinite(Date.parse(t)) && new Date(t).toISOString() === t && ctx.last < t,'clock');
  ctx.last = t;
  if (ctx.synthetic) {
    check(t === '2000-01-03T00:00:'+String(row.seq).padStart(2,'0')+'.000Z' &&
      row.source === 'fixture' && row.proof === 'fixture-015-'+row.seq,'fixture-evidence');
  } else {
    const kind = row.state==='stop' || row.step==='foreground' ? ['device-state'] :
      row.step==='installed' ? ['package-check'] : ['manual','ui-automator'];
    check(!/^2000-01-0[123]T/.test(t) && kind.includes(row.source),'source');
    check(hex(row.proof,64) && !ctx.proofs.has(row.proof),'proof');
  }
  ctx.proofs.add(row.proof);
}

function guard(row,ctx) {
  if (row.step === 'installed' && row.state !== 'stop') {
    check(row.gate === null,'package-not-ui');
    return null;
  }
  const block = Object.entries(STOP_GATES).find(([,gate]) => equal(gate,row.gate));
  if (block) return block[0];
  const {instance,example} = row.gate ?? {};
  const valid = (value,suffix) => ctx.synthetic ?
    ['first-'+suffix,'other-'+suffix].includes(value) : hex(value,16);
  check(valid(instance,'process') && (example === null || valid(example,'example')) &&
    instance !== example && equal(row.gate,ready(instance,example)),'unsafe-gate');
  if (ctx.instance && instance !== ctx.instance) return 'process-changed';
  if (example === null) return 'example-unknown';
  if (ctx.example && example !== ctx.example) return 'example-changed';
  ctx.instance=instance;
  ctx.example=example;
  return null;
}

function observe(row,ctx,expected) {
  const reason = guard(row,ctx);
  if (reason) {
    check(row.state === 'stop' && row.operation === null && row.postGate === null &&
      row.observation === null && row.footer === null,'input-while-blocked');
    return {state:'blocked',reason};
  }
  check(row.state !== 'stop' && equal(row.operation,expected.operation),'unexpected-operation');
  if (row.operation !== null) ctx.inputs++;
  if (row.state === 'failed') {
    check(row.postGate === null && row.footer === null && obj(row.observation,['reason']) &&
      ['unexpected-result','unreadable','target-lost','unexpected-prompt','crash','example-changed',
        'process-changed','counter-changed','text-changed'].includes(row.observation.reason),'invalid-failure');
    return {state:'failure-recorded',reason:row.observation.reason};
  }
  check(equal(row.postGate,row.operation === null ? null : ready(ctx.instance,ctx.example)),'post-gate');
  if (row.step === 'installed') {
    check(row.footer === null,'package-not-ui');
    const why=installed(row.observation);
    if (why) return {state:'blocked',reason:why};
  } else check(equal(row.observation,expected.observation),'observation');
  check(row.footer === expected.footer,'counter');
  if (row.footer !== null) ctx.lastFooter={step:row.step,opens:row.step === 'foreground'?0:1,changedSaves:0};
  ctx.complete.add(row.step);
  return null;
}

export function inspect(bytes,archivePath) {
  const [head,...events] = decode(bytes);
  origin(head,events.length);
  let proofs, archive;
  try { proofs=records(); } catch { throw new Invalid('build-receipts'); }
  try { archive=verifyArchive(archivePath); } catch { throw new Invalid('archive-mismatch'); }
  const synthetic = head.origin === 'synthetic', isStatic = head.origin === 'static-apk';
  const ctx = {run:head.run,synthetic,proofs,last:'',instance:null,example:null,
    inputs:0,complete:new Set(),lastFooter:null};
  let terminal=null;
  for (const [i,row] of events.entries()) {
    check(!terminal,'after-terminal');
    envelope(row,ctx,i);
    terminal=observe(row,ctx,STEPS[i]);
  }
  const done=k=>ctx.complete.has(k);
  const state=terminal?.state ?? (isStatic ? 'static-only' : done('go')?'sequence-complete':'partial');
  const status=isStatic?'static-only':synthetic?'synthetic-only':!done('go')?state:
    archive?'physical-record-consistent':'archive-required';
  return {
    status, origin:head.origin, state, reason:terminal?.reason ?? null,
    completedSteps:ctx.complete.size, firstUnconfirmed:STEPS[ctx.complete.size]?.step ?? null,
    inputEventsInRecord:ctx.inputs, publishedReceiptPinsChecked:true, archiveHashChecked:archive,
    coverageInRecord:{
      installedIdentityMatched:done('installed'), unlockedForeground:done('foreground'),
      mainRsOpened:done('open'), firstResult:done('first'), secondResult:done('next'),
      wrappedForward:done('wrap'), wrappedBackward:done('previous'),
      caseSensitiveMissAndHit:done('match'), selectedUppercase:done('closeFind'),
      invalidFiveDisabled:done('rejectFive'), fourEnabled:done('acceptFour'),
      trailingEmptyLineReached:done('go'), lastObservedFooter:ctx.lastFooter,
      originalTextObservedAfterNavigation:done('go'),
    },
    saveVerified:false, independentlyVerifiedDevice:false, signatureReverified:false,
    permissionsVerified:false, externalWorkspaceVerified:false, fullParity:false,
  };
}

export async function run(stream,args=[]) {
  try {
    check(args.length===0 || (args.length===2 && args[0]==='--apk' && typeof args[1]==='string' &&
      args[1].length>0 && !args[1].startsWith('--')),'arguments');
    let total=0;
    const chunks=[];
    for await (const chunk of stream) {
      const bytes=Buffer.from(chunk);
      total+=bytes.length;
      check(total<=MAX,'size');
      if (bytes.length) chunks.push(bytes);
    }
    const result=inspect(Buffer.concat(chunks),args[1]);
    const code=result.status==='physical-record-consistent'?0:result.status==='failure-recorded'?3:2;
    return {code,result};
  } catch (e) {
    return {code:1,result:{status:'invalid',reason:e instanceof Invalid?e.message:'invalid-input'}};
  }
}

if (import.meta.main) {
  const {code,result}=await run(process.stdin,process.argv.slice(2));
  console.log(JSON.stringify(result));
  process.exitCode=code;
}
