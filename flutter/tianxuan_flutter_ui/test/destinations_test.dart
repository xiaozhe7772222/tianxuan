import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

void main() {
  test('four independent roots retain their source order', () {
    expect(rootDestinations.map((r) => r.id), [
      TxRouteId.home,
      TxRouteId.agent,
      TxRouteId.workspace,
      TxRouteId.settings,
    ]);
    expect(TxRouteId.values, hasLength(49));
  });

  test(
    'all eight routes with arguments preserve their values and defaults',
    () {
      const script = WorkshopScriptEditorRoute(type: 'FLUTTER');
      const explorer = WorkspaceExplorerRoute(projectName: 'one');
      const editor = CodeEditorRoute(projectName: 'two', relativePath: 'a/b');
      const tool = ToolDetailRoute(toolId: 'llama-cpp');
      const model = ModelEditorRoute();
      const terminal = TerminalRoute();
      const git = GitRepositoryRoute(projectName: 'three');
      final workflow = WorkflowRoute();

      expect(script.type, 'FLUTTER');
      expect([explorer.projectName, explorer.initialPath], ['one', '']);
      expect([editor.projectName, editor.relativePath], ['two', 'a/b']);
      expect(tool.toolId, 'llama-cpp');
      expect(model.modelId, isNull);
      expect([terminal.toolId, terminal.project], ['', '']);
      expect(git.projectName, 'three');
      expect(workflow.projectName, '');
      expect(workflow.workflowId, isNull);
      expect(workflow.initialVariables, isEmpty);
      expect(workflow.executionId, isNull);
    },
  );

  test(
    'workflow launch copies variables and preserves notification identity',
    () {
      final variables = {'branch': 'main'};
      final route = WorkflowRoute(
        projectName: 'three',
        workflowId: 'build',
        initialVariables: variables,
        executionId: 'run-1',
      );
      variables.clear();
      expect(route.initialVariables, {'branch': 'main'});
      expect(route.initialVariables.clear, throwsUnsupportedError);
      expect(route.executionId, 'run-1');
      expect(route.workflowId, 'build');
      expect(route.projectName, 'three');
    },
  );
}
