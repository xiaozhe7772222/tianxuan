// Current preview only. A completed trace does not establish whole-app parity.
export const BASE = '4fd6a503b33ec1888824957bfdbbd71735716024';
export const APP = 'top.wkbin.tianxuan.rewrite';
export const MARKER = 'TX-预览-42-🌙';
export const CASES = [
  ['install', '仅在已获准的目标平板确认候选包与既有版本各自独立。', [
    '仅安装独立包', '安装后身份与候选一致', '既有版本及数据未变', '未授予额外权限']],
  ['launch', '冷启动独立包，等到可交互的文件列表。', [
    '显示示例工作区', '显示仅操作隔离示例提示', '显示Rust任务策略已加载', '未出现库加载或策略错误']],
  ['tree', '核对项目文件，刷新目录，选择 src，返回上一级。', [
    '目录排在文件前', '根列表仅src和README.md', '子目录显示main.rs', '返回根目录且刷新不重复']],
  ['open', '选择 README.md 并再次从文件栏打开同一路径。', [
    '仅一个README标签', '显示隔离示例说明', '未改动时保存禁用', '焦点不在隐藏面板']],
  ['draft', '在 README.md 末尾追加合成标记 ' + MARKER + '。', [
    '标记未损坏', '显示未保存', '可保存', '键盘未遮住当前编辑行']],
  ['cancel-close', '关闭当前文件，在“保存修改？”选择“继续编辑”。', [
    '弹窗路径为README.md', '三种选择可用', '仍有未保存标记和完整草稿']],
  ['switch', '打开 src/main.rs，再选 README.md 标签。', [
    'main.rs内容属于示例', '两个独立标签', '未保存草稿未被重新读取覆盖']],
  ['rotate', '保持草稿，切换横竖方向，恢复原方向。', [
    '实际横屏与竖屏各一次', '标签和草稿均保留', '无重复标签', '无溢出或触摸错位']],
  ['resume', '在进程存活时切到后台再回到应用。', [
    '同一进程', '同一示例项目', '活动标签和草稿保留']],
  ['save', '点“保存 (Ctrl+S)”，等保存结束，再关闭 README.md。', [
    '没有保存失败提示', '未保存状态清除', '保存再次禁用', '关闭无二次确认']],
  ['reopen', '同一进程内重新打开 README.md。', [
    '重新读取后标记仅出现一次', '文字及表情完整', 'main.rs内容未变']],
  ['discard', '追加 DISCARD-ONLY，关闭后选择“放弃修改”，重新打开。', [
    '原标记保留', '放弃的文字不存在', '未保存状态清除']],
  ['save-close', '追加 SAVE-CLOSE，关闭后选择“保存并关闭”，再重开。', [
    '保存后标签关闭', '重开时两条保留标记各一次', '没有放弃的文字']],
  ['system-back', '追加 BACK-ONLY，收起输入法，触发系统返回并选“继续编辑”。', [
    '先提示保存', '未退出应用', 'BACK-ONLY草稿保留']],
  ['wide', '在可用宽度至少 840dp 的窗口收起并重新展开文件栏。', [
    '文件树与编辑器并排', '收起再展开不丢草稿', '亮色浅底与可辨选中态', '不显示未接入工具的假入口']],
  ['medium', '将实际窗口缩至 600dp 至不足 840dp。', [
    '显示纵向导航栏', '文件与编辑可切换', '编辑状态未丢失', '无截断或遮挡']],
  ['compact', '将实际窗口缩至不足 600dp，收起软键盘并保证可用高至少 280dp。', [
    '底部面板切换可见', '无纵向导航栏', '文件栏不遮挡编辑', '草稿完整']],
  ['ime', '窄窗中打开输入法，测试“切换面板”，再收起输入法。', [
    '输入法打开时使用切换面板菜单', '当前行可见', '收起后导航恢复', '软键盘输入无丢失']],
  ['keyboard', '连接实体键盘，聚焦编辑器，按 Ctrl+S，关闭再打开。', [
    '快捷键仅保存活动文件', '重开确认BACK-ONLY存在', '没有额外输入字符']],
  ['empty', '仅清空隔离示例 README.md，保存，关闭后重新打开。', [
    '空文本可保存', '重开内容确实为空', '没有恢复旧稿', '未触碰真实工程']],
  ['focus', '切换面板、文件栏和活动标签，检查焦点与可访问性树。', [
    '隐藏面板不可接收点击', '隐藏面板不获焦点', '隐藏面板不在读屏树', '保存与关闭可区分']],
  ['finish', '查看本次测试中独立包的异常与状态，关闭示例。', [
    '无闪退', '无ANR', '无Flutter布局溢出', '无意外权限或外部服务访问', '既有应用未变']],
].map(([id, action, checks]) => ({ id, action, checks }));

export const BLOCKERS = [
  'device-unavailable', 'permission-not-granted', 'no-resizable-window',
  'no-hardware-keyboard', 'no-visibility', 'earlier-failure', 'not-implemented', 'different-build',
];
export const FAULTS = [
  'crash', 'anr', 'incorrect-content', 'layout', 'focus', 'storage', 'native-bridge',
  'unexpected-permission', 'wrong-package', 'unintended-side-effect', 'other',
];

