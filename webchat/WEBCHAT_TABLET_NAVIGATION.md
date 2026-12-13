# 对话入口：WebChat 与平板预览的源码差异

**平板有“对话”按钮，没有接入原版会话列表。** [平板入口](https://github.com/xiaozhe7772222/tianxuan/blob/2a84916606e2f58dca830f483cdc88bcd6ee4636/tablet_app/lib/main.dart#L104-L110)只向 `IdeSurfaces.chat` 注入[本地会话预算预检](https://github.com/xiaozhe7772222/tianxuan/blob/2a84916606e2f58dca830f483cdc88bcd6ee4636/tablet_app/lib/session_budget_panel.dart#L196-L236)，不读取或发送对话。

| 用户操作 | v0.46.0 WebChat | 平板源码 2a84916 |
| --- | --- | --- |
| 进入、切换 | [单页入口](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L88-L94)配对后显示会话列表、智枢、工作区；[窄屏](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/styles.css#L1932-L2007) ≤1100px 切换智枢和工作区，列表是抽屉，不是独立 URL | 文件、编辑与草稿对比处理[隔离示例](https://github.com/xiaozhe7772222/tianxuan/blob/2a84916606e2f58dca830f483cdc88bcd6ee4636/tablet_app/lib/fixture_workspace.dart#L6-L29)，不是 WebChat 登记项目 |
| 搜索、选择 | [侧栏](src/components/ConversationSidebar.tsx#L29-L87)去首尾空白、忽略大小写做包含匹配，区分空列表和无匹配。[实际列表](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L260-L263)按更新时间倒序；[返回字段](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L486-L493)有标题但无摘要、末条消息，不能据前端可选字段宣称可搜正文 | 无会话查找、选中和消息详情；预算的“纯聊天”是估算选项 |
| 返回 | [桌面前后按钮](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/App.tsx#L116-L154)遍历至多 50 项已访问会话，跳过不在列表中的项；[窄屏关闭抽屉](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/App.tsx#L705-L723)不等于会话后退 | [工具面板返回](https://github.com/xiaozhe7772222/tianxuan/blob/2a84916606e2f58dca830f483cdc88bcd6ee4636/flutter/tianxuan_flutter_ui/lib/src/ide_shell.dart#L555-L569)回文件或当前编辑器，不是“返回会话列表” |

只作只读会话界面的需求输入。未改界面、权限或资源，未构建、运行服务或实机验证。逐项核对 Git 对象：原版 WebChat 22 项及两份路由源码，平板两处 lib 29 项、清单、pubspec 和预算测试，WebChat 分支 105 项。可在含这些提交的仓库离线复核：

```sh
export GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL=none
for rev in 4fd6a503b33ec1888824957bfdbbd71735716024 2a84916606e2f58dca830f483cdc88bcd6ee4636 29f3f975ce663529d6ac1a0bb543b210fc2c6747; do
  git rev-parse "$rev:webchat"
done
# 前两棵同为 b7e27fd6605149fee5f73468955545ee13b290d5；第三棵为 5fa32711775a84239c91284bcfa5273fd0d11a18。
```
