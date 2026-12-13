// No ZIP extraction, signature invocation, bridge loading, network or shell.
// Matching all APK bytes against the reviewed hash is distinct from checking a
// tablet installation and from independently re-verifying the signing key.
import { createHash } from 'node:crypto';
import {
  closeSync, constants, fstatSync, lstatSync, openSync, readFileSync, realpathSync,
} from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { BUILD, ORIGINAL } from './contract.mjs';

const sha = b => createHash('sha256').update(b).digest('hex');
function need(ok) { if (!ok) throw new Error('check-failed'); }
function readRegular(file, max, exact = false) {
  const path = resolve(file);
  const before = lstatSync(path);
  need(before.isFile() && realpathSync(path) === path && before.size > 0 &&
    (exact ? before.size === max : before.size <= max));
  const fd = openSync(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const opened = fstatSync(fd);
    need(opened.isFile() && before.dev === opened.dev && before.ino === opened.ino && opened.size === before.size);
    const bytes = readFileSync(fd);
    const end = fstatSync(fd);
    need(bytes.length === opened.size && opened.size === end.size &&
      opened.mtimeMs === end.mtimeMs && opened.ctimeMs === end.ctimeMs);
    return bytes;
  } finally { closeSync(fd); }
}
function ledger(bytes) {
  const rows = bytes.toString('utf8').trimEnd().split('\n').map(line => {
    const m = /^([a-f0-9]{64})  (.+)$/.exec(line);
    need(m);
    return [m[2],m[1]];
  });
  const result = new Map(rows);
  need(result.size === rows.length);
  return result;
}

export function records() {
  const base = new URL('../../build-evidence/ide-preview-dcd02aa/',import.meta.url);
  const read = file => readRegular(fileURLToPath(new URL(file,base)),1024*1024);
  const root = read('RECEIPTS.sha256');
  need(sha(root) === BUILD.receiptsSha256);
  const sealed = ledger(root);
  function fixed(name) {
    const bytes = read(name);
    need(sha(bytes) === sealed.get(name));
    return bytes;
  }
  const gate = JSON.parse(fixed('input-check.json'));
  const apk = JSON.parse(fixed('apk-checks.json'));
  const delta = JSON.parse(fixed('apk-delta.json'));
  const files = ledger(fixed('source.sha256'));
  const aot = ledger(fixed('aot-inputs.sha256'));
  const entries = ledger(fixed('apk-entries.sha256'));
  need(sealed.get('input-check.json') === BUILD.inputCheckSha256 &&
    sealed.get('source.sha256') === BUILD.sourceSha256 && gate.sourceSha256 === BUILD.sourceSha256 &&
    gate.commit === BUILD.commit && gate.version === BUILD.versionName+'+'+BUILD.versionCode &&
    !gate.deviceVerified && files.size === gate.files && gate.files === 125 && aot.size === 1206);
  need(apk.sourceCommit === BUILD.commit && apk.apkBytes === BUILD.apkBytes && apk.apkSha256 === BUILD.apkSha256 &&
    apk.signerCertificateSha256 === BUILD.signerSha256 && apk.zipEntries === 64 && entries.size === apk.zipEntries &&
    apk.packageBadging[0].startsWith("package: name='"+BUILD.package+"' versionCode='"+BUILD.versionCode+
      "' versionName='"+BUILD.versionName+"' ") &&
    delta.newApkSha256 === BUILD.apkSha256 && delta.samePreviewSigner === true);
  for (const library of ['libapp.so','libflutter.so','libtianxuan_android_bridge.so']) {
    need(entries.get('lib/arm64-v8a/'+library) === apk.nativeLibraries[library].apkSha256);
  }
  for (const path of ['tablet_app/lib/main.dart','tablet_app/lib/fixture_workspace.dart',
    'tablet_app/lib/fixture_evidence.dart', ...['quick_open','editor_viewport','file_matches','ide_shell',
    'in_file_search','line_navigation','source_lines','workspace_views']
      .map(k => 'flutter/tianxuan_flutter_ui/lib/src/'+k+'.dart')]) {
    need(files.has(path) && aot.get('source/'+path) === files.get(path));
  }
  // Reject reuse of these public hashes as per-step proof. A different hash
  // is not itself proof of authenticity.
  return new Set([ORIGINAL,BUILD.apkSha256,BUILD.signerSha256,BUILD.receiptsSha256,
    gate.uiSha256,delta.oldApkSha256,...Object.values(apk.nativeLibraries).map(v=>v.sourceSha256),
    ...sealed.values(),...files.values(),...aot.values(),...entries.values(),
    ...ledger(fixed('reused-inputs.sha256')).values(),
    ...ledger(fixed('staged-inputs.sha256')).values()]);
}

export function verifyArchive(path) {
  if (path === undefined) return false;
  need(typeof path === 'string' && path.length > 0 && !path.startsWith('--'));
  need(sha(readRegular(path,BUILD.apkBytes,true)) === BUILD.apkSha256);
  return true;
}
