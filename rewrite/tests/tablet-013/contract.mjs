// A narrow observation contract, not an automation or a full tablet test.
import { createHash } from 'node:crypto';

export const SCHEMA = 'tianxuan.tablet.preview-013.v1';
export const APP = 'top.wkbin.tianxuan.rewrite';
export const BUILD = Object.freeze({
  commit: '5edcdc0e342a4a1d804b4ac64fcf599199ae45df',
  package: APP,
  versionName: '0.1.3',
  versionCode: 4,
  apkSha256: 'f2218fa0302fbb269cc9fd64700ff67efd195ff2a7746ebb13508f4bf99c53ed',
  signerSha256: '82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250',
});
export const { commit, ...IDENTITY } = BUILD;
export const PROJECT = '示例工作区';
export const FILE = 'README.md';
export const MARKER = 'TX013CHECK';
const seed = '# 天玄 IDE 迁移预览\n\n在这一份隔离的示例里编辑、保存、重新打开文件。不会修改现有天玄。\n';
const digest = text => createHash('sha256').update(text, 'utf8').digest('hex');
export const ORIGINAL = digest(seed);
export const EDITED = digest(seed + MARKER);
const RUNTIME = '运行环境，尚未收到宿主检测结果';
const QUICK = '快速打开（Ctrl+P / ⌘P）';
const HINT = '筛选文件或文件夹';
const tap = control => ({ kind: 'tap', control });
const editor = (modified, dirty) => ({
  file: FILE, tabs: 1, editorVisible: true,
  textSha256: modified ? EDITED : ORIGINAL,
  markerOccurrences: modified ? 1 : 0,
  dirty, saveEnabled: dirty, saving: false, errorVisible: false,
});

// Each successful observation supplies exactly these fields. An absent host
// report hides the metric rows; "not checked" is not an observed Root grant.
export const STEPS = [
  ['installed', null, IDENTITY],
  ['foreground', null, {
    model: 'OPD2413', sdk: 36, abi: 'arm64-v8a', pageBytes: 4096,
    project: PROJECT, existingTabs: 0,
    notice: '迁移预览 · 仅操作隔离示例 · Rust 任务策略已加载',
  }],
  ['entries', null, { runtimeEntry: RUNTIME, quickEntry: QUICK }],
  ['runtime', tap(RUNTIME), {
    title: '运行环境 · 只读', host: '尚未收到宿主检测结果',
    notice: '此处不会申请授权、安装环境或修改设置。',
    metrics: 0, refreshControl: false, grantPrompt: false, close: '关闭运行环境',
  }],
  ['dismiss', tap('关闭运行环境'), { dialogVisible: false, project: PROJECT, quickEntry: QUICK }],
  ['finder', tap(QUICK), {
    title: '快速打开', filterHint: HINT, root: PROJECT, query: '',
    rows: ['src，文件夹', 'README.md，文件'],
  }],
  ['filter', { kind: 'type', control: HINT, value: 'README' }, {
    query: 'README', rows: ['README.md，文件'], selected: FILE,
  }],
  ['pick', tap('README.md，文件'), { finderVisible: false, ...editor(false, false) }],
  ['focus', tap('README.md:editor'), {
    file: FILE, focused: true, selectionStart: seed.length, selectionEnd: seed.length,
    textSha256: ORIGINAL,
  }],
  ['append', { kind: 'append', control: 'README.md:editor', value: MARKER }, editor(true, true)],
  ['compare', tap('草稿对比'), {
    file: FILE, caption: '上次读取或保存 → 当前草稿（非 Git）',
    added: 1, removed: 0, newLine: 4, prefix: '+', inserted: MARKER, ending: '文件末尾无换行',
  }],
  ['editor', tap('编辑'), editor(true, true)],
  ['save', tap('保存（Ctrl+S / ⌘S）'), editor(true, false)],
  ['close', tap('关闭当前文件'), {
    tabs: 0, editorVisible: false, savePrompt: false, treeFile: FILE,
  }],
  ['reopen', tap('README.md:tree'), editor(true, false)],
].map(([step, operation, observation]) => ({ step, operation, observation }));

// Stopped before an operation: no click, typing, launch, wake, unlock, or
// inspection of other apps. Unknown values are null rather than invented.
const unknown = { interactive: null, locked: null, foreground: null, hierarchy: null, matches: null, instance: null };
const awake = { ...unknown, interactive: true, locked: false };
const owned = { ...awake, foreground: APP };
export const STOP_GATES = {
  'screen-unknown': unknown,
  'screen-off': { ...unknown, interactive: false },
  'lock-unknown': { ...unknown, interactive: true },
  'locked': { ...unknown, interactive: true, locked: true },
  'no-focus': awake,
  'other-app': { ...awake, foreground: 'other' },
  'no-target-hierarchy': owned,
  'foreign-hierarchy': { ...owned, hierarchy: 'other' },
  'no-target': { ...owned, hierarchy: APP, matches: 0 },
  'ambiguous-target': { ...owned, hierarchy: APP, matches: 'many' },
  'process-unknown': { ...owned, hierarchy: APP, matches: 1 },
};
export const ready = instance => ({ ...owned, hierarchy: APP, matches: 1, instance });
