#!/usr/bin/env node
// Read-only, release-pinned source inventory. No network, Git commands or execution of project code.
import { createHash } from 'node:crypto';
import { lstatSync, readdirSync, readFileSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const COMMIT = '4fd6a503b33ec1888824957bfdbbd71735716024';
const FINGERPRINT = '47ea2748fe4bd38d4b439286f654d162ccf03f98e43611b438f3dcc9926ad211';
const SRC = '/src/main/java/top/wkbin/tianxuan/';
const rt = 'runtime' + SRC + 'runtime/';
const model = 'core/model' + SRC + 'core/model/';
const db = 'core/database' + SRC + 'core/database/';
const fields = [
  [model + 'ExecutionMode', 'ExecutionMode', 'id shortLabel title summary requiredPrivilege capabilities'],
  [rt + 'privilege/PrivilegeManager', 'PrivilegeState', 'preferredMode effectiveMode availability reason shizukuAvailable rootAvailable'],
  [rt + 'RuntimeInstallRequest', 'RuntimeInstallRequest', 'distributionId registryRoute'],
  [rt + 'RuntimeInstallRequest', 'RootfsUpdateInfo', 'distroId imageReference currentVersion currentDigest latestDigest hasUpdate'],
  [rt + 'RuntimeInstallRequest', 'DistributionSpec', 'id displayName version imageReference'],
  [rt + 'DownloadProgress', 'DownloadProgress', 'downloadedBytes totalBytes phase'],
  [model + 'RuntimeState', 'Initializing', 'step progress detail transfer'],
  [model + 'RuntimeState', 'Error', 'throwable'],
  [model + 'RuntimeState', 'DistributionTransfer', 'distribution phase downloadedBytes totalBytes'],
  [model + 'InstalledDistro', 'InstalledDistro', 'id displayName sizeBytes installedAt isActive packageManager statusText'],
  [rt + 'rootfs/RootfsValidator', 'RootfsValidation', 'bashPath posixShellPath interpreterPath'],
  [rt + 'RuntimeHealth', 'RuntimeHealth', 'status osRelease architecture workspaceWritable detail'],
  [rt + 'LinuxRuntimeImpl', 'ExecutionLayout', 'rootfsDir emulatorBinary optDir'],
  [rt + 'LinuxRuntimeImpl', 'PreparedInteractive', 'distroId effectiveConfig command fallbackCommand hostEnvironment markerFile markerPath'],
  [rt + 'shell/ShellCommand', 'ShellCommand', 'commandLine workingDirectory environment timeoutMs onOutput useQemuCompatibility forcePty'],
  [rt + 'shell/CommandResult', 'CommandResult', 'exitCode stdout stderr durationMs timedOut aborted'],
  [rt + 'shell/LinuxSession', 'TerminalOutput', 'stream text'],
  [rt + 'shell/LinuxSession', 'SessionConfig', 'columns rows workingDirectory environment commandLine allowSttyResize showBanner'],
  [rt + 'shell/InteractiveLaunchSpec', 'InteractiveLaunchSpec', 'executable arguments workingDirectory environment'],
  [rt + 'shell/ProcessRegistry', 'ManagedProcess', 'id startedAt session toolId pid type'],
  [rt + 'terminal/TerminalSessionManager', 'TerminalSessionHandle', 'id label workingDirectory distributionId process'],
  [rt + 'terminal/TerminalSessionManager', 'TerminalRestoreFailure', 'id label message'],
  [db + 'TerminalSessionEntity', 'TerminalSessionEntity', 'id label workingDirectory createdAt sortOrder distributionId'],
  [db + 'StorageMountBindingEntity', 'StorageMountBindingEntity', 'id name hostPath guestPath enabled isSystemDefault'],
  [model + 'StorageMountBinding', 'StorageMountBinding', 'id name hostPath guestPath enabled isSystemDefault'],
];
const api = [
  ['LinuxRuntime', 'LinuxRuntime',
    'state activeDistroId installedDistros initialize restoreInstalledState updateRootfs checkRootfsUpdate healthCheck switchActiveDistro installDistro importDistro uninstallDistro resetSandbox refreshInstalledDistros execute startSession buildInteractiveLaunch startBackground stopBackground listBackground cleanupDeadBackground observeBackgroundLogs getBackgroundLogs clearBackgroundLogs shutdown withStorageCleanup rootfsPath rootfsVersion workspacePath'],
  ['shell/LinuxSession', 'LinuxSession', 'pid isAlive output write resize interrupt close'],
  ['shell/ProcessRegistry', 'ProcessRegistry', 'start stop stopAll cleanupDeadProcesses list observeLogs getLogs clearLogs'],
  ['shell/ShellExecutor', 'ShellExecutor', 'execute'],
  ['pty/PtyManager', 'PtyManager', 'nativeAvailable open openNative'],
  ['terminal/TerminalProcess', 'TerminalProcess', 'session isAlive finish write'],
];
function requireThat(value, msg) { if (!value) throw new Error(msg); }

// These bounded recognizers match the pinned declaration layouts, not general Kotlin.
export function declaration(source, name, kind) {
  const head = kind === 'fields'
    ? new RegExp('\\bclass ' + name + '(?: internal constructor)?\\(')
    : new RegExp('\\binterface ' + name + ' \\{');
  const start = head.exec(source);
  requireThat(start, 'missing declaration: ' + name);
  const rest = source.slice(start.index + start[0].length);
  const end = kind === 'api' ? rest.search(/^}/m)
    : rest.startsWith('\n') ? rest.search(/^[ \t]*\)/m) : rest.indexOf(')');
  requireThat(end >= 0, 'unterminated declaration: ' + name);
  const body = rest.slice(0, end);
  const pattern = kind === 'api' ? /^    (?:suspend )?(?:val|fun) (\w+)/gm : /\b(?:val|var) (\w+):/g;
  return [...body.matchAll(pattern)].map(match => {
    const line = source.slice(0, start.index + start[0].length + match.index).split('\n').length;
    return { line, key: match[1] };
  });
}

export function loadSource(root) {
  requireThat(lstatSync(root).isDirectory(), 'expected a clean release directory');
  const files = new Map();
  let total = 0;
  function visit(dir, prefix, depth) {
    requireThat(depth < 40, 'directory depth limit');
    for (const ent of readdirSync(dir, { withFileTypes: true })) {
      if (depth === 0 && ent.name === '.git') continue;
      const name = prefix + ent.name;
      requireThat(!/[\t\r\n]/.test(name), 'unexpected path characters');
      const path = join(dir, ent.name);
      if (ent.isDirectory()) { visit(path, name + '/', depth + 1); continue; }
      requireThat(ent.isFile(), 'not a regular file: ' + name);
      const size = lstatSync(path).size;
      total += size;
      requireThat(files.size < 2000 && total <= 40 * 1024 * 1024, 'not a clean v0.46.0 tree');
      const data = readFileSync(path);
      const blob = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
      const text = data.includes(0) ? undefined : data.toString('utf8');
      files.set(name, { blob, text });
    }
  }
  visit(root, '', 0);
  return files;
}

export function fingerprint(files) {
  const records = [...files].map(([name, f]) => Buffer.from(name + '\0' + f.blob + '\n'));
  const hash = createHash('sha256');
  for (const record of records.sort(Buffer.compare)) hash.update(record);
  return hash.digest('hex');
}

// Broad lexical inventory. Comments, docs, tests and unrelated names can match too.
export function hits(name, text) {
  const backend = /proot|chroot|link2symlink|\.l2s\b/i;
  const runtime = /\blinuxRuntime\b|\bLinuxRuntime\b|\bShellCommand\b|\bSessionConfig\b|\b(forcePty|useQemuCompatibility|buildInteractiveLaunch|startSession|startBackground|verifyProjectMount|reconcilePersistedMode|withStorageCleanup)\b/;
  const terms = backend.test(name) ? ['path'] : [];
  const calls = [];
  if (text !== undefined) {
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i++) {
      if (backend.test(lines[i])) terms.push(i + 1);
      if (runtime.test(lines[i])) calls.push(i + 1);
    }
  }
  return { terms, calls };
}

export function verify(files) {
  const digest = fingerprint(files);
  requireThat(files.size === 1860 && digest === FINGERPRINT,
    'not the exact v0.46.0 file set: ' + files.size + ' files, fingerprint ' + digest);
  const references = new Map();
  function check(path, name, expected, kind) {
    const file = path + '.kt';
    const src = files.get(file)?.text;
    requireThat(src, 'missing source: ' + file);
    const entries = declaration(src, name, kind);
    requireThat(entries.map(x => x.key).join(' ') === expected, 'contract drift: ' + name);
    if (!references.has(file)) references.set(file, []);
    references.get(file).push(name + ':' + entries.map(x => x.key + '@' + x.line).join(','));
    return entries.length;
  }
  const models = fields.map(([path, name, keys]) => check(path, name, keys, 'fields'));
  const members = api.map(([path, name, keys]) => check(rt + path, name, keys, 'api'));
  const index = ['path\tgit_blob\tbackend_path_or_lines\truntime_lexical_lines\tcontracts'];
  let binary = 0, backendFiles = 0, runtimeFiles = 0;
  for (const path of [...files.keys()].sort()) {
    const { text, blob } = files.get(path);
    if (text === undefined) binary++;
    const { terms, calls } = hits(path, text);
    if (terms.length) backendFiles++;
    if (calls.length) runtimeFiles++;
    if (terms.length || calls.length || references.has(path)) {
      index.push([path, blob, terms.join(',') || '-', calls.join(',') || '-', references.get(path)?.join(';') ?? '-'].join('\t'));
    }
  }
  const summary = {
    revision: COMMIT, fingerprint: digest, files: files.size, binary, indexed: index.length - 1,
    backendFiles, runtimeFiles, interfaces: api.length, interfaceMembers: members.reduce((a, b) => a + b),
    linuxRuntimeMembers: members[0], models: models.length, fields: models.reduce((a, b) => a + b),
  };
  return { summary, index: index.join('\n') + '\n' };
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  try {
    const [root, mode, ...extra] = process.argv.slice(2);
    requireThat(root && (!mode || mode === '--tsv') && !extra.length,
      'usage: node ops/verify_oneplus_runtime.mjs CLEAN_V0.46.0_SOURCE [--tsv]');
    const result = verify(loadSource(root));
    if (mode === '--tsv') process.stdout.write(result.index);
    else {
      const fixture = new URL('./oneplus-runtime-v0.46.0.tsv', import.meta.url);
      requireThat(readFileSync(fixture, 'utf8') === result.index, 'source index and committed fixture disagree');
      console.log(JSON.stringify(result.summary));
    }
  } catch (err) {
    console.error(err.message);
    process.exitCode = 1;
  }
}
