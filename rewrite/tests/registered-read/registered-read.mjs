// Frozen cross-language fixture verifier. No commands, devices, network, path discovery or privilege requests.
import { createHash } from 'node:crypto';
import { constants, openSync, closeSync, fstatSync, readSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export const SCHEMA = 'tianxuan.registered_chroot_read.v1';
export const CAPABILITY = 'read_registered_os_release_id';
export const FIXTURE_SHA256 = '9cd9b572dc2ddea0624767eb0af178b0f884254c5c6d22c236888b47789c9032';
export const MISSING = Object.freeze(['registration','directory_handle','release_handle','release_id']);
export const DENIED = Object.freeze(['not_authorized','wrong_backend','different_registration',
  'authorization_changed','wrong_directory','wrong_release_file','metadata_unavailable','oversized',
  'unreadable','changed_during_read','malformed_release','unexpected_release_id']);
const MAX_RECORD = 640;
const MAX_BATCH = (MAX_RECORD + 1) * (1 + MISSING.length + DENIED.length);
const MAX_U64 = (1n << 64n) - 1n;
const exact = (v, keys) => v !== null && typeof v === 'object' && !Array.isArray(v) &&
  keys.length === Object.keys(v).length && keys.every(k => Object.hasOwn(v,k));
function requireFact(condition, reason) { if (!condition) throw new Error(reason); }
const id = (x,limit,os = false) => typeof x === 'string' && x.length >= 1 && x.length <= limit &&
  /^[a-z0-9]/.test(x) && !(os ? /[^a-z0-9_.-]/ : /[^a-z0-9_-]/).test(x);
function u64(x,nonzero) {
  if (typeof x !== 'string' || x.length < 1 || x.length > 20 || /[^0-9]/.test(x)) return false;
  const n = BigInt(x);
  return String(n) === x && n <= MAX_U64 && (!nonzero || n !== 0n);
}
function identity(v) {
  if (!exact(v,['registrationLabel','distroId','osId','rootfs','release'])) return false;
  if (!id(v.registrationLabel,64) || !id(v.distroId,32) || !id(v.osId,64,true)) return false;
  const { rootfs, release } = v;
  return exact(rootfs,['device','inode']) && exact(release,['source','device','inode']) &&
    ['etc','usr_lib'].includes(release.source) &&
    [rootfs,release].every(o=>u64(o.device,false) && u64(o.inode,true)) &&
    (rootfs.device !== release.device || rootfs.inode !== release.inode);
}

// Accept only the compact, unescaped ASCII wire profile emitted by the v1 Rust encoder.
// Neither this decoding function nor a receipt authenticates its issuer.
export function decode(bytes) {
  requireFact(Buffer.isBuffer(bytes) && bytes.length > 0 && bytes.length <= MAX_RECORD,'size');
  requireFact(bytes.every(x => x >= 0x21 && x <= 0x7e),'encoding');
  const raw=bytes.toString('ascii');
  let row;
  try { row=JSON.parse(raw); } catch { throw new Error('json'); }
  requireFact(JSON.stringify(row) === raw,'ambiguous-json');
  requireFact(exact(row,['schema','capability','status','verifiedBackend','identity','reason']) &&
    row.schema === SCHEMA && row.capability === CAPABILITY,'envelope');
  if (row.status === 'supported') {
    requireFact(row.reason === null && row.verifiedBackend === 'registered_chroot' &&
      identity(row.identity),'supported-payload');
    Object.freeze(row.identity.rootfs);Object.freeze(row.identity.release);Object.freeze(row.identity);
  } else {
    const reasons=row.status === 'missing' ? MISSING : row.status === 'denied' ? DENIED : [];
    requireFact(reasons.includes(row.reason) && row.verifiedBackend === null && row.identity === null,
      'negative-payload');
  }
  return Object.freeze(row);
}

// Synthetic consumer contract only. Match all eight registration leaves; do not infer active runtime state.
function sameIdentity(a,b) {
  return identity(a) && identity(b) && ['registrationLabel','distroId','osId'].every(k=>a[k]===b[k]) &&
    ['rootfs','release'].every(k=>a[k].device===b[k].device && a[k].inode===b[k].inode) &&
    a.release.source===b.release.source;
}
export function projection(bytes, expectedRegistration, completionEpoch, currentEpoch) {
  const snapshot = read => Object.freeze({ read, activeBackend:null, root:null, shizuku:null,
    workspaceRead:null, workspaceWrite:null, commandExecution:null, pty:null, health:null });
  if (!u64(currentEpoch,true) || completionEpoch !== currentEpoch || !identity(expectedRegistration)) {
    return snapshot('unconfirmed');
  }
  let row;
  try { row=decode(bytes); } catch { return snapshot('invalid'); }
  if (row.status !== 'supported') return snapshot(row.status);
  return snapshot(sameIdentity(row.identity,expectedRegistration) ? 'metadata-match' : 'unconfirmed');
}

export function verifyFixture(bytes) {
  requireFact(Buffer.isBuffer(bytes) && bytes.length > 0 && bytes.length <= MAX_BATCH &&
    bytes.at(-1) === 10 && bytes.every(b=>b === 10 || (b >= 0x21 && b <= 0x7e)),'fixture-framing');
  const rows=bytes.subarray(0,-1).toString('ascii').split('\n').map(line=>decode(Buffer.from(line,'ascii')));
  const expected=[['supported',null],...MISSING.map(reason=>['missing',reason]),
    ...DENIED.map(reason=>['denied',reason])];
  requireFact(rows.length === expected.length && rows.every((r,i)=>
    r.status === expected[i][0] && r.reason === expected[i][1]),'fixture-coverage');
  const hash=createHash('sha256').update(bytes).digest('hex');
  requireFact(hash === FIXTURE_SHA256,'fixture-digest');
  return { scope:'synthetic-registered-metadata-only', bytes:bytes.length, sha256:hash,
    total:rows.length, supported:1, missing:MISSING.length, denied:DENIED.length,
    verifiedDevice:false, verifiedExecution:false, verifiedRoot:false };
}

function readFixture(path) {
  const fd=openSync(path,constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const start=fstatSync(fd);
    requireFact(start.isFile() && start.size > 0 && start.size <= MAX_BATCH,'input');
    const data=Buffer.alloc(start.size);
    let p=0;
    while (p < data.length) {
      const n=readSync(fd,data,p,data.length-p,null);
      requireFact(n > 0,'short-read');
      p+=n;
    }
    const end=fstatSync(fd);
    requireFact(end.size===start.size && end.mtimeMs===start.mtimeMs && end.ctimeMs===start.ctimeMs,'changed');
    return data;
  } finally { closeSync(fd); }
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    requireFact(process.argv.length === 3,'usage');
    console.log(JSON.stringify(verifyFixture(readFixture(process.argv[2]))));
  } catch {
    // Do not disclose local paths, host data, registration or input content, even on error.
    console.error(JSON.stringify({status:'rejected',scope:'synthetic-fixtures-only'}));
    process.exitCode=1;
  }
}
