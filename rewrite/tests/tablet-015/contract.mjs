// A read-only receipt vocabulary, not a script to interact with a device.
import { createHash } from 'node:crypto';
import { APP, STOP_GATES, footer, ready } from '../tablet-014/contract.mjs';

export { APP, STOP_GATES, footer, ready };
export const SCHEMA = 'tianxuan.tablet.preview-015.v1';
export const IDENTITY = Object.freeze({
  package: APP, versionName: '0.1.5', versionCode: 6,
  apkSha256: '8707b88fdbd4e7857af8cea4c42da232a8ee51230c0f6040ad1d898d9348e5b1',
  signerSha256: '82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250',
});
export const BUILD = Object.freeze({
  commit: 'dcd02aa81b62c27e18b6c8481f6bd4b52a484100', ...IDENTITY, apkBytes: 17975050,
  inputCheckSha256: '7505c8a86376fb8a9c3cbd02df612f5fc417da5f71dcc80ddefe2fdc6800ed80',
  sourceSha256: 'd3d33cc47d6a89d2f7d6a9daefc62131e74666d79fe8240f9d53fa9d1e9fc3da',
  receiptsSha256: '0c33d39fedfcfd1173d08764dff5e9c1e1b5a4ff3a3da12586222cf227278a4f',
});

export const FILE = 'src/main.rs';
// Exact synthetic seed in tablet_app/lib/fixture_workspace.dart, including the last LF.
export const SEED = 'fn main() {\n    println!("TianXuan IDE preview");\n}\n';
export const ORIGINAL = createHash('sha256').update(SEED, 'utf8').digest('hex');
const PROJECT = '示例工作区';
const SEARCH = '文件内查找（Ctrl+F / ⌘F）';
const NEXT = '下一处（Enter）';
const PICKER = '快速打开（Ctrl+P / ⌘P）';
const lines = SEED.split('\n').length;
const gutter = n => '跳转到行，当前第 ' + n + ' 行，共 ' + lines + ' 行';
const tap = control => ({ kind:'tap', control });
const query = value => ({ kind:'replace', control:'in-file-query', value });
const line = value => ({ kind:'replace', control:'jump-number', value });
const step = (step, operation, observation, footer = null) => ({ step, operation, observation, footer });

function find(query, index = 0) {
  const hits = [];
  if (query) {
    for (let i = SEED.indexOf(query); i !== -1; i = SEED.indexOf(query, i + query.length)) hits.push(i);
  }
  const at = hits[index];
  let status = query ? '未找到匹配项' : '输入要查找的文字，区分大小写';
  if (at !== undefined) {
    const prefix = SEED.slice(0,at);
    const line = prefix.split('\n').length, column = at - prefix.lastIndexOf('\n');
    status = '第 ' + (index+1) + ' 处，共 ' + hits.length + ' 处，第 ' + line + ' 行，第 ' + column + ' 列';
  }
  return {
    query, composing:false, complete:true, count:(at === undefined ? 0 : index+1) + '/' + hits.length,
    status, previousEnabled:hits.length>0, nextEnabled:hits.length>0,
  };
}
const editor = {
  file:FILE, tabs:1, textSha256:ORIGINAL, editorVisible:true, dirty:false,
  saveEnabled:false, saving:false, errorVisible:false, searchEntry:SEARCH,
};
const jump = (value, enabled, error) => ({
  title:'跳转到行', stats:lines+' 行  '+SEED.length+' 字符', value, composing:false,
  goEnabled:enabled, error,
});
const selected = SEED.indexOf('IDE');
const clean = footer(1,0);

// Count only completed opens. Search replaces text in the query field, never the editor.
// Dialogs/IME may cover the footer. A null footer means no observation, not a zero count.
export const STEPS = [
  step('installed', null, IDENTITY),
  step('foreground', null, {
    model:'OPD2413', sdk:36, abi:'arm64-v8a', pageBytes:4096, project:PROJECT, existingTabs:0,
    notice:'迁移预览 · 仅操作隔离示例 · Rust 任务策略已加载', quickEntry:PICKER,
  }, footer(0,0)),
  step('finder', tap(PICKER), {
    title:'快速打开', directory:PROJECT, query:'', rows:['src，文件夹','README.md，文件'],
  }),
  step('folder', tap('src，文件夹'), {
    title:'快速打开', directory:'src', query:'', rows:['main.rs，文件'], selected:FILE,
  }),
  step('open', tap('main.rs，文件'), { ...editor, finderVisible:false }, clean),
  step('find', tap(SEARCH), find('')),
  step('first', query('in'), find('in')),
  step('next', tap(NEXT), find('in',1)),
  step('wrap', tap(NEXT), find('in')),
  step('previous', tap('上一处（Shift+Enter）'), find('in',1)),
  step('miss', query('ide'), find('ide')),
  step('match', query('IDE'), find('IDE')),
  step('closeFind', tap('关闭文件内查找（Esc）'), {
    ...editor, findVisible:false, selectionStart:selected, selectionEnd:selected+3, gutter:gutter(2),
  }, clean),
  step('jump', tap(gutter(2)), jump('',false,null)),
  step('rejectFive', line('5'), jump('5',false,'请输入 1 到 4 的整数')),
  step('acceptFour', line('4'), jump('4',true,null)),
  step('go', tap('前往该行'), {
    ...editor, jumpVisible:false, selectionStart:SEED.length, selectionEnd:SEED.length, gutter:gutter(4),
  }, clean),
];
