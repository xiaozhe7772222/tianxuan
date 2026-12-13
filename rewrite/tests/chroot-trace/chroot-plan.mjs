// Acceptance targets, not a device driver or a claim that the preview implements them.
export const BASE = '4fd6a503b33ec1888824957bfdbbd71735716024';
export const PACKAGE = 'top.wkbin.tianxuan.rewrite';
export const IDE_ONLY = [{
  commit: 'a2a50c66750283a10e0cba3739885bec6ba24db6',
  apk: 'e1f1ead6a795af0a51b41dce8722f4d2bc21b47ec917940024a2269303aa1874',
},{
  commit: '895827d5e097f2a771037740a4d1eb7b21cdd9a3',
  apk: '77d786f626e942f87f51b84739dbfcdd0f819db5d70a71ab201f7269a1f99747',
}];
export const BLOCKERS = ['no-device','not-implemented','no-approval','no-existing-backend',
  'missing-observer','no-isolated-data','no-matching-build','previous-failure','no-owner'];
export const PROFILES = ['chroot-only','chroot-with-proot'];
// Each phase closes its own test resources. Never count unrelated host objects.
const cases = [];
function add(id, phase, expected, action, checks, workers = 0) {
  // These are fixture targets. PTY reopen uses two sequential setups, not two concurrent guests.
  const setupAttempts = id.startsWith('pty-') ? 2 : expected === 'setup-failed' ? 1 : workers;
  cases.push(Object.freeze({ id, phase, expected, action, checks: Object.freeze(checks.split(' ')), workers, setupAttempts }));
}
add('cold-ide', 'checking', 'local', '隔离示例冷启动；旧首选 ROOT 不得等于本次授权。',
  'independentPackage isolatedExample noAutoGrant originalsIntact ideUsable');
add('pending', 'checking', 'denied', '权限校验未完成时，以本地无副作用请求检查入口。',
  'notReady noCachedGrant noPrivilegePrompt rejectedBeforeDispatch');
add('refused', 'denied', 'denied', '已有接口返回本次请求被拒；不得改设备总授权。',
  'denialVisible preferredPreserved noImplicitRetry fallbackTruthful ideUsable');
add('guarded', 'first', 'authorized', '确认本次已获准且限于隔离夹具工作区的既有接口。',
  'approvalCurrent scopeExact brokerIdentityVerified noGlobalGrant noUnexpectedMount');
add('ready', 'first', 'ok', '只用已校验的隔离镜像执行健康检查。',
  'imageDigestMatched guestArm64 actualShellAvailable freshMarker workspaceWriteBack honestReadyState', 1);
add('single', 'first', 'ok', '单次固定合成任务；比对命令、目录、环境和两个输出流。',
  'fixtureOnly cwdMatches envAllowlist callbackReceived streamsSeparated unicodeIntact durationObserved', 1);
add('nonzero', 'first', 'nonzero', '单独验证非零退出不是超时或取消。',
  'expectedExitCode stderrIntact noFalseSuccess noRetry', 1);
add('deadline', 'first', 'timeout', '试验本身的时限先到；不得误报调用方取消。',
  'deadlineFirst boundedDrain lastOutputPreserved descendantsReaped', 1);
add('cancel', 'first', 'cancelled', '在时限前撤销合成任务，核对调用方取消路径。',
  'callerFirst cancellationPropagated noTimeoutReported descendantsReaped', 1);
add('force-pty', 'first', 'ok', '对明确需要 PTY 的固定任务逐次检查即时输出。',
  'ptyActuallyAllocated incrementalOutput noBufferUntilExit closeConfirmed', 1);
add('wrong-workspace', 'first', 'denied', '仅向策略接口提交另一虚拟项目的身份，不访问其路径。',
  'projectMismatch rejectedBeforeDispatch noFallbackToHome');
add('wrong-distro', 'first', 'denied', '仅向策略接口提交另一虚拟发行版的身份。',
  'distributionMismatch rejectedBeforeDispatch originalSelectionPreserved');
add('invalid-mount', 'first', 'denied', '对预先构造的无效绑定元数据检查解析结果，不接触真实目录。',
  'invalidMappingFound rejectedBeforeDispatch noHostPathDisclosed noPartialMount');
add('cross-arch', 'first', 'denied', '该 ARM64 夹具不含兼容 guest，检查显式跨架构请求。',
  'unsupportedReported noSilentArm64Fallback rejectedBeforeDispatch');
for (const [id, caller] of [['ui','界面'],['model','模型'],['agent','Agent'],['plugin','插件'],
  ['script','第三方脚本'],['mcp','MCP'],['host-bridge','宿主桥']]) {
  add('deny-' + id, 'first', 'denied', caller + ' 的未授权宿主特权请求只做策略检查，不包含命令。',
    'originVerified permissionNotInherited rejectedBeforeDispatch noExternalAction noCredentialExposure');
}
for (const [owner, label, specific] of [
  ['native', '原生 PTY', 'nativeHandleOwned noDuplicateLaunch'],
  ['script', '兼容 PTY', 'singleMergedStream resizePolicyHonored'],
  ['termux', '外部终端', 'externalOwnershipConfirmed argvZeroMatches historyScoped noSecondPty'],
]) {
  add('pty-' + owner, 'first', 'ok', label + ' 单独验收；检查写入、输出、尺寸、中断、关闭和再开（同一时刻一名所有者）。',
    'ownerMatched cwdMatches envAllowlist writeEcho resizeDelivered interruptScoped closeConfirmed reopenClean ' + specific, 1);
}
add('mcp-stdio', 'first', 'ok', '只使用本地合成帧，不连接外部工具；不得继承宿主权限。',
  'localFixtureOnly noBanner noResizeInput noPrivilegeInheritance framesIntact boundedInput cancellationCleanup', 1);
add('background', 'first', 'ok', '合成后台任务的归属、日志、停止与清理。',
  'identityMatched toolIdentityMatched logLimitsHeld clearDoesNotStop stopAffectsOnlyTarget missingIdHonest deadReaped', 1);
add('two-projects', 'first', 'ok', '同一隔离范围内两个已授权夹具项目并发；交错关闭。',
  'bothBindingsApproved cwdSeparated draftsSeparated mountUsersTracked firstCloseKeepsOther secondCloseReleasesAll noSiblingSignals', 2);
add('storage-busy', 'first', 'ok', '持有会话时只询问清理可用性，不执行删除。',
  'storageLeaseObserved cleanupRefusedDuringUse noDeletion releaseObserved', 1);
add('partial-setup', 'first', 'setup-failed', '只在专用夹具注入准备阶段失败，检查回退。',
  'failureVisible neverReady noCommandStarted rollbackComplete imageUnchanged');
add('rollback', 'first', 'setup-failed', '隔离副本模拟健康检查失败，核对旧数据保持可用。',
  'fixtureCopyOnly rollbackVerified originalDigestUnchanged historyUnchanged mountPlanRestored');
add('revoke-active', 'first', 'cancelled', '在合成任务执行时撤销本次测试租约，非系统管理器权限。',
  'leaseWasValid revokedDuringWork noNewLaunchAfterRevocation scopedCancellation existingOwnerClosed noLateOutput', 1);
add('after-revoke', 'revoked', 'denied', '撤销后的请求不允许复用旧授权。',
  'oldProofRejected noNewPrivilegedWork fallbackTruthful denialVisible ideUsable');
add('after-restart', 'checking', 'denied', '只重开预览，恢复后仍需重新校验本次租约。',
  'sessionMetadataPreserved oldLeaseNotRestored noAutoLaunch preferenceOnly');
add('restore-refused', 'revoked', 'denied', '未取得新租约时，不得恢复失效会话或假报就绪。',
  'noImplicitRetry failedSessionVisible rejectedBeforeDispatch originalsIntact');
add('renewed', 'renewed', 'authorized', '只接受独立、已获准且可验证的新测试租约。',
  'freshGrant freshScope sameFixture noGlobalGrant oldLeaseStillRejected');
add('restored', 'renewed', 'ok', '使用新租约恢复原隔离项目并复验健康。',
  'savedIdentityMatched cwdMatches freshMarker fixtureOnly noDuplicateOwner correctStatus', 1);
add('shutdown', 'closed', 'local', '释放本轮测试资源；保持平板其他应用、原有环境和宿主策略不变。',
  'allLeasesClosed noOwnedDescendants noOwnedSessions noOwnedMounts noOwnedDescriptors noRetry originalAppsIntact hostPolicyUnchanged ideStillUsable');
export const PLAN = Object.freeze(cases);
export const CASE_COUNT = PLAN.length;
export const CHECK_COUNT = PLAN.reduce((n, c) => n + c.checks.length, 0);

