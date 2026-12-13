import type { WorkspaceRow } from "./workspaceRoots";

export const CHILD_LIST_ISSUE = "无法核对目录，请刷新或在天玄应用中查看。";

const REASONS = {
  trailing: "名称末尾有空白",
  separator: "名称包含反斜杠",
  mismatch: "路径与名称或目录不符",
  duplicate: "条目重复",
  invalid: "无法核对条目",
} as const;
type ChildStatus = "ready" | keyof typeof REASONS;
export type WorkspaceListItem = WorkspaceRow & { readonly childStatus?: ChildStatus };

export function childHint(status: ChildStatus | undefined): string {
  return status === "ready" ? "" : REASONS[status ?? "invalid"] + "，请在天玄应用中查看。";
}

// v0.46.0 parseWorkspacePath replaces backslashes and trims the *whole*
// path. Leading or repeated spaces inside a filename are not trimmed.
// Test the final code point without altering the string sent to the host.
const TRAILING_SPACE = /[\p{Z}\u0009-\u000d\u001c-\u001f]$/u;
const INVALID = /[\/\p{Cc}\p{Cs}]/u;
function checkName(name: string): ChildStatus {
  if (!name || name === "." || name === "..") return "invalid";
  if (name.includes("\\")) return "separator";
  if (TRAILING_SPACE.test(name)) return "trailing";
  return INVALID.test(name) ? "invalid" : "ready";
}

/** Non-root listings only. A child must be one exact segment under the
 * requested directory. Never reconstruct a request from its display name. */
export function reviewWorkspaceChildren(parent: string, items: readonly unknown[]): WorkspaceListItem[] {
  const names = new Map<string, number>();
  const paths = new Map<string, number>();
  const rows = items.map(item => {
    const raw = typeof item === "object" && item !== null && !Array.isArray(item)
      ? item as Record<string, unknown> : {};
    const name = typeof raw.name === "string" ? raw.name : "";
    const path = typeof raw.path === "string" ? raw.path : "";
    names.set(name, (names.get(name) ?? 0) + 1);
    paths.set(path, (paths.get(path) ?? 0) + 1);
    return { name, path, isDirectory: raw.isDirectory, size: raw.size };
  });
  const prefix = parent + "/";
  return rows.map(({ name, path, isDirectory, size }) => {
    let childStatus = checkName(name);
    if (typeof isDirectory !== "boolean") childStatus = "invalid";
    if (childStatus === "ready") {
      if (names.get(name) !== 1 || paths.get(path) !== 1) childStatus = "duplicate";
      else if (!path.startsWith(prefix) || path.slice(prefix.length) !== name) childStatus = "mismatch";
    }
    return Object.freeze({
      name: !name || INVALID.test(name) || name.includes("\\") ? "未识别条目" : name,
      path, isDirectory: isDirectory === true, childStatus,
      ...(typeof size === "number" && Number.isFinite(size) && size >= 0 ? { size } : {}),
    });
  });
}
