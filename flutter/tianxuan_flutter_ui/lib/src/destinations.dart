// v0.46.0 typed navigation contracts. Verify with tool/check_routes.dart.
// Typed route payloads only. The host still owns navigation and authorization.

sealed class TxDestination {
  const TxDestination();
  TxRouteId get id;
}

enum TxRouteId {
  home,
  agent,
  workspace,
  workshopSettings,
  workshopEnvironmentSettings,
  workshopSigningSettings,
  workshopScriptEditor,
  workspaceExplorer,
  codeEditor,
  settings,
  settingsSearch,
  agentEcoSettings,
  linuxEnvSettings,
  appearanceSettings,
  systemDevSettings,
  aboutCommunity,
  sponsor,
  agentSettings,
  agentSubagentSettings,
  agentSkillSettings,
  mcpSettings,
  mcpMonitor,
  toolCenter,
  ccSwitch,
  toolDetail,
  distroManagement,
  storageMountSettings,
  storageUsage,
  appManagement,
  environmentVariableSettings,
  sshSettings,
  ftpSettings,
  modelProfiles,
  localLlm,
  modelEditor,
  quickPhrases,
  stats,
  permissionGuide,
  developer,
  liquidGlassCatalog,
  adbLogcat,
  a2uiPoc,
  knowledge,
  customIteration,
  terminal,
  browser,
  gitProjectChooser,
  gitRepository,
  workflow,
}

const rootDestinations = <TxDestination>[
  HomeRoute(),
  AgentRoute(),
  WorkspaceRoute(),
  SettingsRoute(),
];

final class HomeRoute extends TxDestination {
  const HomeRoute();
  @override
  TxRouteId get id => TxRouteId.home;
}

final class AgentRoute extends TxDestination {
  const AgentRoute();
  @override
  TxRouteId get id => TxRouteId.agent;
}

final class WorkspaceRoute extends TxDestination {
  const WorkspaceRoute();
  @override
  TxRouteId get id => TxRouteId.workspace;
}

final class WorkshopSettingsRoute extends TxDestination {
  const WorkshopSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.workshopSettings;
}

final class WorkshopEnvironmentSettingsRoute extends TxDestination {
  const WorkshopEnvironmentSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.workshopEnvironmentSettings;
}

final class WorkshopSigningSettingsRoute extends TxDestination {
  const WorkshopSigningSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.workshopSigningSettings;
}

final class WorkshopScriptEditorRoute extends TxDestination {
  const WorkshopScriptEditorRoute({
    required this.type,
  });
  final String type;
  @override
  TxRouteId get id => TxRouteId.workshopScriptEditor;
}

final class WorkspaceExplorerRoute extends TxDestination {
  const WorkspaceExplorerRoute({
    required this.projectName,
    this.initialPath = '',
  });
  final String projectName;
  final String initialPath;
  @override
  TxRouteId get id => TxRouteId.workspaceExplorer;
}

final class CodeEditorRoute extends TxDestination {
  const CodeEditorRoute({
    required this.projectName,
    required this.relativePath,
  });
  final String projectName;
  final String relativePath;
  @override
  TxRouteId get id => TxRouteId.codeEditor;
}

final class SettingsRoute extends TxDestination {
  const SettingsRoute();
  @override
  TxRouteId get id => TxRouteId.settings;
}

final class SettingsSearchRoute extends TxDestination {
  const SettingsSearchRoute();
  @override
  TxRouteId get id => TxRouteId.settingsSearch;
}

final class AgentEcoSettingsRoute extends TxDestination {
  const AgentEcoSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.agentEcoSettings;
}

final class LinuxEnvSettingsRoute extends TxDestination {
  const LinuxEnvSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.linuxEnvSettings;
}

final class AppearanceSettingsRoute extends TxDestination {
  const AppearanceSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.appearanceSettings;
}

final class SystemDevSettingsRoute extends TxDestination {
  const SystemDevSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.systemDevSettings;
}

final class AboutCommunityRoute extends TxDestination {
  const AboutCommunityRoute();
  @override
  TxRouteId get id => TxRouteId.aboutCommunity;
}

final class SponsorRoute extends TxDestination {
  const SponsorRoute();
  @override
  TxRouteId get id => TxRouteId.sponsor;
}

final class AgentSettingsRoute extends TxDestination {
  const AgentSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.agentSettings;
}

final class AgentSubagentSettingsRoute extends TxDestination {
  const AgentSubagentSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.agentSubagentSettings;
}

final class AgentSkillSettingsRoute extends TxDestination {
  const AgentSkillSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.agentSkillSettings;
}

final class McpSettingsRoute extends TxDestination {
  const McpSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.mcpSettings;
}

final class McpMonitorRoute extends TxDestination {
  const McpMonitorRoute();
  @override
  TxRouteId get id => TxRouteId.mcpMonitor;
}

final class ToolCenterRoute extends TxDestination {
  const ToolCenterRoute();
  @override
  TxRouteId get id => TxRouteId.toolCenter;
}

final class CcSwitchRoute extends TxDestination {
  const CcSwitchRoute();
  @override
  TxRouteId get id => TxRouteId.ccSwitch;
}

final class ToolDetailRoute extends TxDestination {
  const ToolDetailRoute({
    required this.toolId,
  });
  final String toolId;
  @override
  TxRouteId get id => TxRouteId.toolDetail;
}

final class DistroManagementRoute extends TxDestination {
  const DistroManagementRoute();
  @override
  TxRouteId get id => TxRouteId.distroManagement;
}

final class StorageMountSettingsRoute extends TxDestination {
  const StorageMountSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.storageMountSettings;
}

final class StorageUsageRoute extends TxDestination {
  const StorageUsageRoute();
  @override
  TxRouteId get id => TxRouteId.storageUsage;
}

final class AppManagementRoute extends TxDestination {
  const AppManagementRoute();
  @override
  TxRouteId get id => TxRouteId.appManagement;
}

final class EnvironmentVariableSettingsRoute extends TxDestination {
  const EnvironmentVariableSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.environmentVariableSettings;
}

final class SshSettingsRoute extends TxDestination {
  const SshSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.sshSettings;
}

final class FtpSettingsRoute extends TxDestination {
  const FtpSettingsRoute();
  @override
  TxRouteId get id => TxRouteId.ftpSettings;
}

final class ModelProfilesRoute extends TxDestination {
  const ModelProfilesRoute();
  @override
  TxRouteId get id => TxRouteId.modelProfiles;
}

final class LocalLlmRoute extends TxDestination {
  const LocalLlmRoute();
  @override
  TxRouteId get id => TxRouteId.localLlm;
}

final class ModelEditorRoute extends TxDestination {
  const ModelEditorRoute({
    this.modelId,
  });
  final String? modelId;
  @override
  TxRouteId get id => TxRouteId.modelEditor;
}

final class QuickPhrasesRoute extends TxDestination {
  const QuickPhrasesRoute();
  @override
  TxRouteId get id => TxRouteId.quickPhrases;
}

final class StatsRoute extends TxDestination {
  const StatsRoute();
  @override
  TxRouteId get id => TxRouteId.stats;
}

final class PermissionGuideRoute extends TxDestination {
  const PermissionGuideRoute();
  @override
  TxRouteId get id => TxRouteId.permissionGuide;
}

final class DeveloperRoute extends TxDestination {
  const DeveloperRoute();
  @override
  TxRouteId get id => TxRouteId.developer;
}

final class LiquidGlassCatalogRoute extends TxDestination {
  const LiquidGlassCatalogRoute();
  @override
  TxRouteId get id => TxRouteId.liquidGlassCatalog;
}

final class AdbLogcatRoute extends TxDestination {
  const AdbLogcatRoute();
  @override
  TxRouteId get id => TxRouteId.adbLogcat;
}

final class A2uiPocRoute extends TxDestination {
  const A2uiPocRoute();
  @override
  TxRouteId get id => TxRouteId.a2uiPoc;
}

final class KnowledgeRoute extends TxDestination {
  const KnowledgeRoute();
  @override
  TxRouteId get id => TxRouteId.knowledge;
}

final class CustomIterationRoute extends TxDestination {
  const CustomIterationRoute();
  @override
  TxRouteId get id => TxRouteId.customIteration;
}

final class TerminalRoute extends TxDestination {
  const TerminalRoute({
    this.toolId = '',
    this.project = '',
  });
  final String toolId;
  final String project;
  @override
  TxRouteId get id => TxRouteId.terminal;
}

final class BrowserRoute extends TxDestination {
  const BrowserRoute();
  @override
  TxRouteId get id => TxRouteId.browser;
}

final class GitProjectChooserRoute extends TxDestination {
  const GitProjectChooserRoute();
  @override
  TxRouteId get id => TxRouteId.gitProjectChooser;
}

final class GitRepositoryRoute extends TxDestination {
  const GitRepositoryRoute({
    required this.projectName,
  });
  final String projectName;
  @override
  TxRouteId get id => TxRouteId.gitRepository;
}

final class WorkflowRoute extends TxDestination {
  WorkflowRoute({
    this.projectName = '',
    this.workflowId,
    Map<String, String> initialVariables = const {},
    this.executionId,
  }) : initialVariables = Map.unmodifiable(initialVariables);
  final String projectName;
  final String? workflowId;
  final Map<String, String> initialVariables;
  final String? executionId;
  @override
  TxRouteId get id => TxRouteId.workflow;
}
