import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'agent/agent_desk.dart';
import 'bridge/chat_bridge.dart';
import 'bridge/workspace_bridge.dart';
import 'browser/browser_bridge.dart';
import 'browser/browser_desk.dart';
import 'browser/settings_desk.dart';
import 'host/host_status.dart';
import 'terminal/git_pane.dart';
import 'terminal/terminal_desk.dart';
import 'visual/zhuque_dock.dart';
import 'workspace/workspace_desk.dart';

void main() => runApp(const TianXuanFlutterApp());

class TianXuanFlutterApp extends StatelessWidget {
  const TianXuanFlutterApp({super.key});
  @override
  Widget build(BuildContext context) => MaterialApp(
    title: '天玄 · 朱雀',
    debugShowCheckedModeBanner: false,
    theme: zhuqueTheme(Brightness.light),
    darkTheme: zhuqueTheme(Brightness.dark),
    home: const _TianXuanWorkbench(),
  );
}

class _TianXuanWorkbench extends StatefulWidget {
  const _TianXuanWorkbench();
  @override
  State<_TianXuanWorkbench> createState() => _TianXuanWorkbenchState();
}

class _TianXuanWorkbenchState extends State<_TianXuanWorkbench> {
  late final _workspace = WorkspaceController()..start();
  late final _chat = ChatController()..start();
  late final _browser = BrowserController()..start();

  @override
  void dispose() {
    _browser.dispose();
    _chat.dispose();
    _workspace.dispose();
    super.dispose();
  }

  Future<void> _openOriginalWorkbench() async {
    try {
      await openNativeWorkbench();
    } on PlatformException {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(const SnackBar(content: Text('原工作台未能打开')));
      }
    }
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _workspace,
    builder: (context, _) {
      final project = _workspace.state.project;
      return ZhuqueDock(
        title: project?.name,
        initialStar: DockStar.workspace,
        onTitleTap: _openOriginalWorkbench,
        sessionRailBuilder: (openChat) =>
            SessionRail(controller: _chat, onSelect: openChat),
        panes: {
          DockStar.chat: Builder(
            builder: (context) => AgentDesk(
              controller: _chat,
              onOpenNative: _openOriginalWorkbench,
              externalSessions: ZhuqueDock.sessionsVisibleOf(context),
            ),
          ),
          DockStar.workspace: WorkspaceDesk(
            controller: _workspace,
            onNativeWorkspace: _openOriginalWorkbench,
          ),
          DockStar.terminal: TerminalDesk(projectId: project?.id),
          DockStar.workflow: WorkflowDesk(
            controller: _chat,
            onOpenNative: _openOriginalWorkbench,
          ),
          DockStar.git: TxGitPane(projectId: project?.id),
          DockStar.browser: BrowserDesk(controller: _browser),
          DockStar.settings: SettingsDesk(controller: _browser),
          DockStar.diagnostics: TianXuanHostStatus(
            workspaceName: project?.name,
          ),
        },
      );
    },
  );
}
