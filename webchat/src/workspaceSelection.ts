import type { WorkspaceListItem } from "./workspaceChildren";
import { WORKSPACE_ROOT } from "./workspaceRoots";

// Only call for the latest successful, matching listing. It describes one
// directory level, not the entire tree. Absence here is not proof of deletion.
export function excludesEditorTarget(
  directory: string, rows: readonly WorkspaceListItem[], filePath: string,
): boolean {
  const prefix = directory + "/";
  if (!filePath.startsWith(prefix)) return false;
  const slash = filePath.indexOf("/", prefix.length);
  const childPath = slash === -1 ? filePath : filePath.slice(0, slash);
  return !rows.some(row => row.path === childPath && row.isDirectory === (slash !== -1)
    && (directory === WORKSPACE_ROOT ? row.rootStatus : row.childStatus) === "ready");
}

export type CheckedProject = Readonly<Pick<WorkspaceListItem, "name" | "path">>;
export interface WorkspaceProjectContext {
  readonly source: string;
  readonly current: string | null;
}

// Labels come only from checked root rows. Never derive a registered name
// from a guest path or use these display labels to construct a write target.
export function editorProjectContext(
  projects: readonly CheckedProject[], directory: string, file: string | null,
): WorkspaceProjectContext | null {
  if (!file) return null;
  const source = projects.find(project => file.startsWith(project.path + "/"));
  if (!source) return null;
  if (directory === WORKSPACE_ROOT) return { source: source.name, current: null };
  const current = projects.find(project => directory === project.path || directory.startsWith(project.path + "/"));
  return current && current.path !== source.path ? { source: source.name, current: current.name } : null;
}
