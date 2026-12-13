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
