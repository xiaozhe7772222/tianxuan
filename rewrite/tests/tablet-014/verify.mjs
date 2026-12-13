// Reads only the supplied NDJSON. No filesystem, Android, shell or HTTP API.
import { isDeepStrictEqual as equal } from 'node:util';
import { pathToFileURL } from 'node:url';
import {
  SCHEMA, APP, BUILD, IDENTITY, EDITED, ORIGINAL, STEPS, STOP_GATES,
  OPEN_REJECTED, SAVE_CONFLICT, ready, footer,
} from './contract.mjs';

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
      check(header.run === 'fixture-014' && count > 0, 'fixture-run');
      break;
    case 'physical-tablet':
      check(hex(header.run, 32) && count > 0, 'tablet-run');
      break;
    default: throw new Invalid('origin');
  }
}

function validateEnvelope(row, ctx, expected, index) {
  check(keys(row, ['seq', 'run', 'timeUtc', 'source', 'proof', 'step', 'gate',
    'operation', 'state', 'postGate', 'observation', 'footer']), 'event-fields');
  check(row.seq === index + 1 && row.run === ctx.run && row.step === expected.step, 'step-order');
  check(date(row.timeUtc) && (!ctx.last || ctx.last < row.timeUtc), 'time-order');
  ctx.last = row.timeUtc;
  check(['recorded', 'stop', 'failed'].includes(row.state), 'state');
  if (ctx.synthetic) {
    check(row.timeUtc === '2000-01-02T00:00:' + String(row.seq).padStart(2, '0') + '.000Z', 'fixture-clock');
    check(row.source === 'fixture' && row.proof === 'fixture-014-' + row.seq, 'fixture-evidence');
  } else {
    check(!/^2000-01-0[12]T/.test(row.timeUtc), 'fixture-clock');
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
  const blocked = Object.entries(STOP_GATES).find(([, value]) => equal(row.gate, value));
  if (blocked) return blocked[0];
  const { instance, example } = row.gate ?? {};
  const id = (value, kind) => ctx.synthetic ?
    ['first-' + kind, 'other-' + kind].includes(value) : hex(value, 16);
  check(id(instance, 'process') && equal(row.gate, ready(instance, example)), 'gate');
  if (ctx.process && instance !== ctx.process) return 'process-changed';
  if (example === null) return 'example-unknown';
  check(id(example, 'example') && instance !== example, 'example');
  if (ctx.example && example !== ctx.example) return 'example-changed';
  ctx.process = instance;
  ctx.example = example;
  return null;
}

function visibleFooter(row, ctx) {
  // Never extract authority or amounts from untrusted wording. Expected values
  // come only from the fixed sequence and successful matching observations.
  check(row.footer === footer(ctx.opens, ctx.saves), 'counter-mismatch');
  ctx.lastFooter = { step: row.step, opens: ctx.opens, changedSaves: ctx.saves };
  ctx.footerChecks++;
}

function failed(row, ctx) {
  const reason = row.observation?.reason;
  if (reason === 'read-rejected' || reason === 'save-conflict') {
    const rejected = reason === 'read-rejected';
    check(rejected ? ['pick', 'reopen'].includes(row.step) : row.step === 'save', 'wrong-failure-step');
    check(equal(row.postGate, ready(ctx.process, ctx.example)), 'failure-post-gate');
    check(equal(row.observation, rejected ? OPEN_REJECTED : SAVE_CONFLICT), 'failure-observation');
    visibleFooter(row, ctx);
  } else {
    // An attempted save may have committed even when focus disappeared.
    // Do not assign a new value or pretend it was never attempted.
    check(row.postGate === null && row.footer === null &&
      keys(row.observation, ['reason']) && ['unexpected-result', 'unreadable', 'target-lost',
        'unexpected-prompt', 'crash', 'example-changed'].includes(reason), 'unconfirmed-failure');
  }
  return { state: 'failure-recorded', reason };
}

function record(row, ctx, expected) {
  const stop = gate(row, ctx);
  if (stop) {
    check(row.state === 'stop' && row.operation === null && row.postGate === null &&
      row.observation === null && row.footer === null, 'input-while-blocked');
    return { state: 'blocked', reason: stop };
  }
  check(row.state !== 'stop' && equal(row.operation, expected.operation), 'operation');
  if (row.operation !== null) ctx.inputs++;
  if (row.state === 'failed') return failed(row, ctx);
  const after = row.operation !== null ? ready(ctx.process, ctx.example) : null;
  check(equal(row.postGate, after), 'post-gate');
  if (row.step === 'installed') {
    check(row.footer === null, 'identity-has-no-footer');
    const why = installed(row.observation);
    if (why) return { state: 'blocked', reason: why };
  } else {
    check(equal(row.observation, expected.observation), 'observation');
  }
  if (expected.change === 'open') ctx.opens++;
  if (expected.change === 'changed-save') ctx.saves++;
  if (expected.footerVisible) visibleFooter(row, ctx);
  else check(row.footer === null, 'footer-not-observed');
  ctx.completed.add(row.step);
  return null;
}

export function inspect(bytes) {
  const [header, ...events] = parse(bytes);
  validateOrigin(header, events.length);
  const ctx = {
    synthetic: header.origin === 'synthetic', run: header.run, last: null,
    proofs: new Set([BUILD.apkSha256, BUILD.signerSha256, BUILD.inputCheckSha256,
      BUILD.sourceSha256, ORIGINAL, EDITED]),
    process: null, example: null, completed: new Set(), inputs: 0,
    opens: 0, saves: 0, lastFooter: null, footerChecks: 0,
  };
  let terminal = null;
  for (const [index, event] of events.entries()) {
    check(!terminal, 'event-after-terminal');
    const expected = STEPS[index];
    validateEnvelope(event, ctx, expected, index);
    terminal = record(event, ctx, expected);
  }
  const done = step => ctx.completed.has(step);
  const isStatic = header.origin === 'static-apk';
  const complete = done('dismissAgain');
  const state = terminal?.state ?? (isStatic ? 'static-only' : complete ? 'sequence-complete' : 'partial');
  const status = ctx.synthetic ? 'synthetic-only' : isStatic ? 'static-only' :
    complete ? 'physical-record-consistent' : state;
  return {
    status, origin: header.origin, state, reason: terminal?.reason ?? null,
    completedSteps: ctx.completed.size, inputEventsInRecord: ctx.inputs,
    firstUnconfirmed: STEPS[ctx.completed.size]?.step ?? null,
    coverageInRecord: {
      installedIdentityMatched: done('installed'),
      targetForegroundObserved: done('foreground'),
      runtime: done('runtimeAgain') ? 'no-report-before-and-after' : done('runtime') ?
        'read-only-no-report' : done('entries') ? 'entry-only' : 'not-observed',
      quickOpen: done('pick') ? 'opened-readme' : done('filter') ? 'filtered' : done('finder') ?
        'dialog-only' : done('entries') ? 'entry-only' : 'not-observed',
      cachedTabReused: done('reuse'),
      draft: done('compare') ? 'local-comparison' : done('append') ? 'edited-only' : 'not-observed',
      save: done('reopen') ? 'closed-reopened-and-read' : done('close') ? 'closed-not-reread' :
        done('save') ? 'saved-indicator-only' : 'not-observed',
      observedFooters: ctx.footerChecks, lastObservedFooter: ctx.lastFooter,
    },
    permissionsVerified: false, externalWorkspaceVerified: false, independentlyVerifiedDevice: false,
    fullParity: false,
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
