// Reads only the supplied NDJSON. No filesystem, Android, shell or HTTP API.
import { isDeepStrictEqual as equal } from 'node:util';
import { pathToFileURL } from 'node:url';
import { SCHEMA, APP, BUILD, IDENTITY, EDITED, ORIGINAL, STEPS, STOP_GATES, ready } from './contract.mjs';

const MAX = 64 * 1024;
const hex = (value, length) => typeof value === 'string' && value.length === length &&
  /^[0-9a-f]+$/.test(value) && new Set(value).size > 1;
const date = x => typeof x === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(x) &&
  Number.isFinite(Date.parse(x)) && new Date(x).toISOString() === x;
const keys = (obj, fields) => obj !== null && typeof obj === 'object' && !Array.isArray(obj) &&
  Object.keys(obj).length === fields.length && fields.every(f => Object.hasOwn(obj, f));
class Invalid extends Error {}
const check = (ok, code) => { if (!ok) throw new Invalid(code); };

function parse(bytes) {
  check(bytes instanceof Uint8Array && bytes.length > 0 && bytes.length <= MAX, 'size');
  let text;
  try { text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes); }
  catch { throw new Invalid('utf8'); }
  check(text.endsWith('\n') && !text.includes('\r'), 'framing');
  const rows = text.slice(0, -1).split('\n');
  check(rows.length <= STEPS.length + 1, 'row-count');
  return rows.map(line => {
    // Canonical compact JSON catches duplicate keys and ambiguous encodings.
    let data;
    try { data = JSON.parse(line); check(JSON.stringify(data) === line, 'json'); }
    catch { throw new Invalid('json'); }
    return data;
  });
}

function installed(value) {
  if (value === null) return 'identity-unavailable';
  check(keys(value, Object.keys(IDENTITY)), 'installed-fields');
  const { package: pkg, versionName, versionCode, apkSha256, signerSha256 } = value;
  check([APP, 'other', null].includes(pkg) && (versionName === null ||
    (typeof versionName === 'string' && /^\d{1,5}\.\d{1,5}\.\d{1,5}$/.test(versionName))) &&
    (versionCode === null || (Number.isSafeInteger(versionCode) && versionCode > 0)) &&
    [apkSha256, signerSha256].every(v => v === null || hex(v, 64)), 'installed-value');
  if (pkg !== APP) {
    check([versionName, versionCode, apkSha256, signerSha256].every(v => v === null), 'foreign-detail');
    return pkg === 'other' ? 'other-package' : 'identity-unavailable';
  }
  if (Object.values(value).includes(null)) return 'identity-unavailable';
  if (versionName !== IDENTITY.versionName || versionCode !== IDENTITY.versionCode) return 'wrong-version';
  if (apkSha256 !== IDENTITY.apkSha256) return 'wrong-apk';
  if (signerSha256 !== IDENTITY.signerSha256) return 'wrong-signer';
  return null;
}

function validateOrigin(header, count) {
  check(keys(header, ['schema', 'origin', 'run', 'candidate', 'scope', 'privilegedInput']) &&
    header.schema === SCHEMA && equal(header.candidate, BUILD) &&
    header.scope === 'isolated-example' && header.privilegedInput === false, 'scope');
  switch (header.origin) {
    case 'static-apk':
      check(header.run === null && count === 0, 'static-with-events');
      break;
    case 'synthetic':
      check(header.run === 'fixture-013' && count > 0, 'fixture-run');
      break;
    case 'physical-tablet':
      check(hex(header.run, 32) && count > 0, 'tablet-run');
      break;
    default: throw new Invalid('origin');
  }
}

function validateEnvelope(row, ctx, expected, index) {
  check(keys(row, ['seq', 'run', 'timeUtc', 'source', 'proof', 'step', 'gate',
    'operation', 'state', 'postGate', 'observation']), 'event-fields');
  check(row.seq === index + 1 && row.run === ctx.run && row.step === expected.step, 'step-order');
  check(date(row.timeUtc) && (!ctx.last || ctx.last < row.timeUtc), 'time-order');
  ctx.last = row.timeUtc;
  check(['recorded', 'stop', 'failed'].includes(row.state), 'state');
  if (ctx.synthetic) {
    check(row.timeUtc === '2000-01-01T00:00:' + String(row.seq).padStart(2, '0') + '.000Z', 'fixture-clock');
    check(row.source === 'fixture' && row.proof === 'fixture-' + row.seq, 'fixture-evidence');
  } else {
    check(!row.timeUtc.startsWith('2000-01-01T'), 'fixture-clock');
    const sources = row.state === 'stop' || row.step === 'foreground' ? ['device-state'] :
      row.step === 'installed' ? ['package-check'] : ['manual', 'ui-automator'];
    check(sources.includes(row.source), 'source');
    check(hex(row.proof, 64) && !ctx.proofs.has(row.proof), 'proof');
  }
  ctx.proofs.add(row.proof);
}

function gate(row, ctx) {
  if (row.step === 'installed' && row.state !== 'stop') {
    check(row.gate === null, 'package-check-not-ui');
    return null;
  }
  const stopped = Object.entries(STOP_GATES).find(([, value]) => equal(row.gate, value));
  if (stopped) return stopped[0];
  const instance = row.gate?.instance;
  check((ctx.synthetic ? ['fixture-process', 'restarted-fixture'].includes(instance) : hex(instance, 16)) &&
    equal(row.gate, ready(instance)), 'gate');
  if (ctx.instance && ctx.instance !== instance) return 'process-changed';
  ctx.instance = instance;
  return null;
}

function record(row, ctx, expected) {
  const stop = gate(row, ctx);
  if (stop) {
    check(row.state === 'stop' && row.operation === null && row.postGate === null && row.observation === null, 'input-while-blocked');
    return { state: 'blocked', reason: stop };
  }
  check(row.state !== 'stop' && equal(row.operation, expected.operation), 'operation');
  // An attempted action needs a new owned observation, not the previous
  // action's state. A lost target after input is a failed outcome, not a stop.
  const mustRecheck = row.operation !== null && row.state === 'recorded';
  check(equal(row.postGate, mustRecheck ? ready(ctx.instance) : null), 'post-gate');
  if (row.operation !== null) ctx.inputs++;
  if (row.state === 'failed') {
    check(keys(row.observation, ['reason']) &&
      ['unexpected-result', 'target-lost', 'crash', 'unreadable', 'unexpected-prompt'].includes(row.observation.reason),
      'failure-reason');
    return { state: 'failure-recorded', reason: row.observation.reason };
  }
  if (row.step === 'installed') {
    const why = installed(row.observation);
    if (why) return { state: 'blocked', reason: why };
  } else {
    check(equal(row.observation, expected.observation), 'observation');
  }
  ctx.completed.add(row.step);
  return null;
}

export function inspect(bytes) {
  const [header, ...events] = parse(bytes);
  validateOrigin(header, events.length);
  const ctx = {
    synthetic: header.origin === 'synthetic', run: header.run, last: null,
    proofs: new Set([BUILD.apkSha256, BUILD.signerSha256, ORIGINAL, EDITED]),
    instance: null, completed: new Set(), inputs: 0,
  };
  let terminal = null;
  for (const [i, event] of events.entries()) {
    check(!terminal, 'event-after-stop');
    validateEnvelope(event, ctx, STEPS[i], i);
    terminal = record(event, ctx, STEPS[i]);
  }
  const done = step => ctx.completed.has(step);
  const isStatic = header.origin === 'static-apk';
  const complete = done('reopen');
  const state = terminal?.state ?? (isStatic ? 'static-only' : complete ? 'sequence-complete' : 'partial');
  const status = ctx.synthetic ? 'synthetic-only' : isStatic ? 'static-only' :
    complete ? 'physical-record-consistent' : state;
  const coverage = {
    installedIdentityMatched: done('installed'),
    targetForegroundObserved: done('foreground'),
    runtime: done('runtime') ? 'read-only-no-report' : done('entries') ? 'entry-only' : 'not-observed',
    quickOpen: done('pick') ? 'opened-readme' : done('filter') ? 'filtered' : done('finder') ?
      'dialog-only' : done('entries') ? 'entry-only' : 'not-observed',
    draft: done('compare') ? 'local-comparison' : done('append') ? 'edited-only' : 'not-observed',
    save: done('reopen') ? 'closed-reopened-and-read' : done('close') ?
      'closed-not-reread' : done('save') ? 'saved-indicator-only' : 'not-observed',
  };
  return {
    status, origin: header.origin, state, reason: terminal?.reason ?? null,
    completedSteps: ctx.completed.size, inputEventsInRecord: ctx.inputs,
    firstUnconfirmed: STEPS[ctx.completed.size]?.step ?? null,
    coverageInRecord: coverage, independentlyVerifiedDevice: false, fullParity: false,
  };
}

export function exitCode(result) {
  if (result.status === 'physical-record-consistent') return 0;
  if (result.status === 'failure-recorded') return 3;
  return 2;
}

export async function run(stream) {
  try {
    const chunks = [];
    let size = 0;
    for await (const chunk of stream) {
      const bytes = Buffer.from(chunk);
      size += bytes.length;
      check(size <= MAX, 'size');
      if (bytes.length) chunks.push(bytes);
    }
    const result = inspect(Buffer.concat(chunks));
    return { code: exitCode(result), result };
  } catch (e) {
    return { code: 1, result: { status: 'invalid', reason: e instanceof Invalid ? e.message : 'invalid-input' } };
  }
}

// Don't silently exit successfully on releases before import.meta.main.
if (import.meta.main ?? (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url)) {
  const { code, result } = process.argv.length === 2 ? await run(process.stdin) :
    { code: 1, result: { status: 'invalid', reason: 'stdin-only' } };
  console.log(JSON.stringify(result));
  process.exitCode = code;
}
