// Offline receipt checker only. No ADB, networking, telemetry, shell or device access.
import { createHash } from 'node:crypto';
import { createReadStream, readFileSync, statSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { APP, BASE, CASES, BLOCKERS, FAULTS } from './tablet-plan.mjs';

function check(ok, code) { if (!ok) throw Error(code); }
const object = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const keys = (x, fields) => object(x) && Object.keys(x).length === fields.length && fields.every(key => Object.hasOwn(x, key));
const hash = x => typeof x === 'string' && /^[0-9a-f]{64}$/.test(x);
const positive = x => Number.isSafeInteger(x) && x > 0;
const date = x => typeof x === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(x) &&
  Number.isFinite(Date.parse(x)) && x === new Date(x).toISOString();
const validId = x => typeof x === 'string' && /^[0-9a-f]{40}$/.test(x);
const fields = ['id','state','reason','timeUtc','proofSha256','source','windowDp','checks'];

export function blank() {
  return {
    schema: 1, baseline: BASE, kind: 'not-recorded', package: APP,
    candidate: null, device: null, installed: null,
    steps: CASES.map(({ id }) => ({ id, state: 'not-run', reason: null, timeUtc: null,
      proofSha256: null, source: null, windowDp: null, checks: null })),
  };
}

function identity(item) {
  return keys(item, ['package','versionName','versionCode','signerSha256','apkSha256']) &&
    item.package === APP && positive(item.versionCode) && typeof item.versionName === 'string' &&
    /^[0-9]+\.[0-9]+\.[0-9]+(?:[-+][a-zA-Z0-9.+_-]+)?$/.test(item.versionName) &&
    hash(item.signerSha256) && hash(item.apkSha256);
}

function deviceCheck(record, digest) {
  const { candidate, installed, device } = record;
  if (candidate !== null) {
    check(keys(candidate, ['identity','commit']) && validId(candidate.commit) &&
      candidate.commit !== BASE && identity(candidate.identity), 'invalid-candidate');
    check(hash(digest) && digest === candidate.identity.apkSha256, 'local-apk-mismatch');
  }
  if (installed !== null) {
    check(candidate && identity(installed) &&
      Object.keys(installed).every(k => installed[k] === candidate.identity[k]), 'installed-mismatch');
  }
  if (device !== null) {
    check(keys(device, ['sdk','abi','pageBytes','rootUsed','testData']) &&
      positive(device.sdk) && device.sdk >= 29 && device.abi === 'arm64-v8a' &&
      [4096,16384].includes(device.pageBytes) && device.rootUsed === false &&
      device.testData === 'isolated-example', 'device-out-of-scope');
  }
}

function checkWindow(step) {
  const window = step.windowDp;
  if (step.id === 'install') return check(window === null, 'unexpected-install-window');
  check(keys(window, ['width','height']) && [window.width, window.height].every(n =>
    typeof n === 'number' && Number.isFinite(n) && n > 0 && n <= 16384), 'invalid-window');
  const { width, height } = window;
  if (step.id === 'wide') check(width >= 840, 'not-wide');
  if (step.id === 'medium') check(width >= 600 && width < 840, 'not-medium');
  if (step.id === 'compact') check(width < 600 && height >= 280, 'not-compact');
  if (step.id === 'ime') check(width < 600, 'not-compact-ime');
}

export function inspect(record, digest) {
  check(keys(record, ['schema','baseline','kind','package','candidate','device','installed','steps']) &&
    record.schema === 1 && record.baseline === BASE && record.package === APP, 'invalid-scope');
  check(['physical-tablet','synthetic','not-recorded'].includes(record.kind), 'invalid-kind');
  check(Array.isArray(record.steps) && record.steps.length === CASES.length, 'case-count');
  deviceCheck(record, digest);
  const failed = [], pending = [], blocked = [], seenProof = new Set();
  let last = null, observed = 0;
  for (let i = 0; i < CASES.length; ++i) {
    const item = CASES[i], step = record.steps[i];
    check(keys(step, fields) && step.id === item.id, 'case-order-or-fields');
    const { state, checks, reason, proofSha256, timeUtc, source, windowDp } = step;
    if (state === 'not-run' || state === 'blocked') {
      check([proofSha256, source, checks, windowDp].every(x => x === null), 'unexecuted-has-result');
      if (state === 'blocked') {
        check(BLOCKERS.includes(reason) && date(timeUtc), 'missing-blocker');
        blocked.push(item.id);
      } else {
        check(reason === null && timeUtc === null, 'not-run-has-evidence');
        pending.push(item.id);
      }
      continue;
    }
    check(record.kind !== 'not-recorded' && record.candidate && record.device, 'missing-context');
    check(state === 'observed' || state === 'failed', 'unexpected-state');
    check(date(timeUtc) && (last === null || last <= timeUtc), 'time-order');
    last = timeUtc;
    check(['manual','flutter-integration','ui-automator','package-check'].includes(source), 'bad-source');
    check((item.id === 'install') === (source === 'package-check'), 'source-scope');
    check(hash(proofSha256) && !seenProof.has(proofSha256), 'duplicate-or-invalid-proof');
    seenProof.add(proofSha256);
    check(keys(checks, item.checks), 'missing-or-extra-assertions');
    if (i > 0) check(record.steps[0].state === 'observed', 'installation-not-observed');
    if (item.id !== 'install' && item.id !== 'launch') {
      check(record.steps[1].state === 'observed', 'launch-not-observed');
    }
    if (state === 'failed') {
      check(FAULTS.includes(reason) && Object.values(checks).includes(false) &&
        Object.values(checks).every(x => x === null || typeof x === 'boolean'), 'invalid-failure');
      failed.push(item.id);
      if (windowDp !== null) checkWindow(step);
      continue;
    }
    check(record.installed, 'no-installed-identity');
    check(reason === null && Object.values(checks).every(x => x === true), 'invalid-observation');
    checkWindow(step);
    observed++;
  }
  const status = failed.length ? 'failure-recorded' :
    (blocked.length || pending.length) ? 'incomplete' :
    record.kind === 'synthetic' ? 'synthetic-only' : 'record-consistent';
  return {
    status, observed, total: CASES.length, failed, blocked, pending,
    reasons: Object.fromEntries(record.steps.filter(s => s.reason !== null).map(s => [s.id, s.reason])),
    scope: 'isolated-IDE-preview', independentlyVerifiedDevice: false, fullParity: false,
  };
}

export async function hashFile(path) {
  const info = statSync(path);
  check(info.isFile() && info.size > 0, 'invalid-apk-input');
  const stream = createReadStream(path);
  const digest = createHash('sha256');
  for await (const bytes of stream) digest.update(bytes);
  return digest.digest('hex');
}

export async function run(argv) {
  const [op, path, apk] = argv;
  if (op === 'plan' && argv.length === 1) return { code: 0, result: CASES };
  if (op === 'template' && argv.length === 1) return { code: 0, result: blank() };
  check(op === 'check' && (argv.length === 2 || argv.length === 3), 'usage: template | plan | check TRACE.json [CANDIDATE.apk]');
  const info = statSync(path);
  check(info.isFile() && info.size <= 256 * 1024, 'bad-trace-input');
  const trace = JSON.parse(readFileSync(path, 'utf8'));
  check((trace?.candidate !== null) === Boolean(apk), 'supply-matching-apk');
  const result = inspect(trace, apk && await hashFile(apk));
  return { code: result.status === 'record-consistent' ? 0 : result.status === 'failure-recorded' ? 3 : 2,
    result };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const { code, result } = await run(process.argv.slice(2));
    console.log(JSON.stringify(result, null, 2));
    process.exitCode = code;
  } catch (e) {
    // Never dump input paths, Android output, handwritten evidence or exception chains.
    const reason = e.constructor === Error && /^(?:[a-z-]+|usage: .+)$/.test(e.message)
      ? e.message : 'invalid-input';
    console.error(JSON.stringify({ status: 'invalid', reason }));
    process.exitCode = 1;
  }
}
