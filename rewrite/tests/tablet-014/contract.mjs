// Reuse only reviewed labels, controls and no-input gates; no older results.
import {
  APP, FILE, ORIGINAL, STEPS as controls013,
  STOP_GATES as pauses013, ready as foreground013,
} from '../tablet-013/contract.mjs';
export { APP, FILE, ORIGINAL };

export const SCHEMA = 'tianxuan.tablet.preview-014.v1';
export const IDENTITY = Object.freeze({
  package: APP, versionName: '0.1.4', versionCode: 5,
  apkSha256: '2dcd7a98447006722e3127da622a544819340284a03639c359d5e8df85e2b094',
  signerSha256: '82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250',
});
export const BUILD = Object.freeze({
  commit: '11eac7c44c15273806a609ec3ec5b0b831b3bcef', ...IDENTITY,
  apkBytes: 17909514,
  inputCheckSha256: '10efb2247f3cba9e607ab66d28442c0ef72ba545e574f3c104c85194d7a6cb30',
  sourceSha256: '8ce2048493a38a57657e27500416b648c04ca91b47759b4a489f8db4f85cd48e',
});
export const MARKER = 'TX014CHECK';
// UTF-8 of the original fixture (including its trailing LF), then MARKER, no LF.
export const EDITED = '7672fc8e42b5b6a5524bf10803a7a8a7f25b3f317ca480fa0f1c638649b06f88';
const step = (name, operation, observation, change = 'none') => ({
  step: name, operation, observation, change,
});
const tap = control => ({ kind: 'tap', control });
function control(name) {
  const { operation, observation } = controls013.find(item => item.step === name);
  return step(name, structuredClone(operation), structuredClone(observation));
}
const editor = (dirty, edited = true) => ({
  file: FILE, tabs: 1, editorVisible: true,
  textSha256: edited ? EDITED : ORIGINAL, markerOccurrences: edited ? 1 : 0,
  dirty, saveEnabled: dirty, saving: false, errorVisible: false,
});

// A modal or filter sheet can obscure the footer; do not transcribe stale totals.
const noFooter = new Set(['installed', 'runtime', 'finder', 'filter', 'runtimeAgain']);
export const STEPS = [
  step('installed', null, IDENTITY),
  ...['foreground', 'entries', 'runtime', 'dismiss', 'finder', 'filter'].map(control),
  { ...control('pick'), change: 'open' },
  step('reuse', tap('README.md:tree'), editor(false, false)),
  control('focus'),
  step('append', { kind: 'append', control: 'README.md:editor', value: MARKER }, editor(true)),
  step('compare', tap('草稿对比'), {
    file: FILE, caption: '上次读取或保存 → 当前草稿（非 Git）',
    added: 1, removed: 0, newLine: 4, prefix: '+', inserted: MARKER, ending: '文件末尾无换行',
  }),
  step('editor', tap('编辑'), editor(true)),
  step('save', tap('保存（Ctrl+S / ⌘S）'), editor(false), 'changed-save'),
  control('close'),
  step('reopen', tap('README.md:tree'), editor(false), 'open'),
  { ...control('runtime'), step: 'runtimeAgain' },
  step('dismissAgain', tap('关闭运行环境'), { dialogVisible: false, ...editor(false) }),
].map(row => ({ ...row, footerVisible: !noFooter.has(row.step) }));

export function footer(opens, saves) {
  return '本次临时示例 · 打开 ' + opens + ' 次 · 保存修改 ' + saves + ' 次';
}

// These negative observations are terminal. They never consume a counter change.
export const OPEN_REJECTED = Object.freeze({
  reason: 'read-rejected', file: FILE, tabs: 1, editorVisible: false,
  message: '无法作为 UTF-8 文本打开或保存。', saveEnabled: false,
});
export const SAVE_CONFLICT = Object.freeze({
  reason: 'save-conflict', ...editor(true), errorVisible: true,
  message: '文件或项目已变更。请先复制草稿，再重新打开文件。',
});
export const STOP_GATES = Object.fromEntries(
  Object.entries(pauses013).map(([key, gate]) => [key, { ...gate, example: null }]),
);
export const ready = (instance, example) => ({ ...foreground013(instance), example });
