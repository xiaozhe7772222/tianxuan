import {createHash} from 'node:crypto';
import {closeSync,constants,fstatSync,lstatSync,openSync,readFileSync,realpathSync} from 'node:fs';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {BUILD,ORIGINAL} from './contract.mjs';
import {BUILD as OLD} from '../tablet-015/contract.mjs';

const sha=b=>createHash('sha256').update(b).digest('hex');
function requireMatch(ok) {if (!ok) throw Error('hash');}
function regular(path,size) {
  const p=resolve(path), st=lstatSync(p);
  requireMatch(realpathSync(p)===p && st.isFile() && st.size===size);
  const fd=openSync(p,constants.O_NOFOLLOW|constants.O_RDONLY|constants.O_NONBLOCK);
  try {
    const opened=fstatSync(fd);
    requireMatch(opened.isFile() && st.dev===opened.dev && st.ino===opened.ino && opened.size===size);
    const bytes=readFileSync(fd), end=fstatSync(fd);
    requireMatch(end.size===size && bytes.length===size && end.ctimeMs===opened.ctimeMs);
    return bytes;
  } finally {closeSync(fd);}
}

export function archive(path) {
  if (path===undefined) return false;
  requireMatch(typeof path==='string' && path && !path.startsWith('--'));
  requireMatch(sha(regular(path,BUILD.apkBytes))===BUILD.apkSha256);
  return true;
}

// Public hashes, including those from the previous APK, are not private observations.
export function published() {
  const base=new URL('../../build-evidence/ide-preview-a99442f/',import.meta.url);
  const read=name=>{
    const p=fileURLToPath(new URL(name,base)), n=lstatSync(p).size;
    requireMatch(n>0 && n<=1024*1024);
    return regular(p,n);
  };
  const top=read('RECEIPTS.sha256');
  requireMatch(sha(top)===BUILD.receiptsSha256);
  const hashes=new Set([ORIGINAL,BUILD.receiptsSha256,...Object.values(OLD)]);
  const files=new Map();
  for (const line of top.toString().trimEnd().split('\n')) {
    const [digest,name]=line.split('  ');
    requireMatch(/^[a-zA-Z0-9.-]+$/.test(name) && !files.has(name));
    const bytes=read(name);
    requireMatch(sha(bytes)===digest);
    files.set(name,bytes);
    hashes.add(digest);
    for (const h of bytes.toString().match(/[0-9a-f]{64}/g)??[]) hashes.add(h);
  }
  const meta=JSON.parse(files.get('apk-checks.json')), delta=JSON.parse(files.get('apk-delta.json'));
  requireMatch(files.size===11 && sha(files.get('input-check.json'))===BUILD.inputCheckSha256 &&
    sha(files.get('source.sha256'))===BUILD.sourceSha256 && meta.sourceCommit===BUILD.commit &&
    meta.apkSha256===BUILD.apkSha256 && meta.apkBytes===BUILD.apkBytes &&
    meta.signerCertificateSha256===BUILD.signerSha256 && delta.oldApkSha256===OLD.apkSha256 &&
    delta.newApkSha256===BUILD.apkSha256 && OLD.apkBytes===BUILD.apkBytes && OLD.apkSha256!==BUILD.apkSha256 &&
    meta.packageBadging[0].startsWith("package: name='"+BUILD.package+"' versionCode='7' versionName='0.1.6' "));
  return hashes;
}
