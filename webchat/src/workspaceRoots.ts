import type { WorkspaceItem } from "./types";

export const WORKSPACE_ROOT = "/workspace";
export const ROOT_LIST_ISSUE = "无法核对项目列表，请刷新或在天玄应用中查看。";

const REASONS = {
  alias: "登记名与目录名不同",
  nested: "多级项目目录",
  shared: "共享存储",
  reserved: "共享入口无法核对",
  duplicate: "项目名或路径重复",
  invalid: "无法核对项目",
} as const;

type RootStatus = "ready" | keyof typeof REASONS;
export type WorkspaceRow = WorkspaceItem & { readonly rootStatus?: RootStatus };

export function rootHint(status: RootStatus | undefined): string {
  return status === "ready" ? "" : REASONS[status ?? "invalid"] + "，请在天玄应用中查看。";
}

// v0.46.0 checks Kotlin Char values, not Unicode code points.
function validName(name: string): boolean {
  if (name.length === 0 || name.length > 64) return false;
  for (let i = 0; i < name.length; i++) {
    if (!/[\p{L}\p{Nd}]/u.test(name[i]) && !(i > 0 && "._-".includes(name[i]))) return false;
  }
  return true;
}

function review(row: WorkspaceItem, duplicate: boolean): RootStatus {
  const { name, path, isDirectory } = row;
  if (!isDirectory || !validName(name) || !path) return "invalid";
  if (duplicate) return "duplicate";
  // A guest /sdcard path and a registered /workspace path are not interchangeable.
  if (path === "/sdcard" || path.startsWith("/sdcard/")) return "shared";
  if (name === "sdcard" || path === "/workspace/sdcard" || path.startsWith("/workspace/sdcard/")) return "reserved";
  if (!path.startsWith("/workspace/") || path.trimEnd() !== path || /[\\\p{Cc}\p{Cs}]/u.test(path)) return "invalid";
  const parts = path.slice("/workspace/".length).split("/");
  if (parts.some(part => !part || part === "." || part === "..")) return "invalid";
  if (parts.length !== 1) return "nested";
  return parts[0] === name ? "ready" : "alias";
}

/** Root listing only. No filesystem access or path construction. This is not
 * registration, authorization or a promise that a project still exists. */
export function reviewWorkspaceRoots(items: readonly unknown[]): WorkspaceRow[] {
  const names = new Map<string, number>();
  const paths = new Map<string, number>();
  const rows = items.map((item): WorkspaceItem => {
    const raw = typeof item === "object" && item !== null && !Array.isArray(item)
      ? item as Record<string, unknown> : {};
    const name = typeof raw.name === "string" ? raw.name : "";
    const path = typeof raw.path === "string" ? raw.path : "";
    names.set(name, (names.get(name) ?? 0) + 1);
    paths.set(path, (paths.get(path) ?? 0) + 1);
    return { name, path, isDirectory: raw.isDirectory === true,
      ...(typeof raw.size === "number" ? { size: raw.size } : {}) };
  });
  return rows.map(row => {
    const duplicate = names.get(row.name) !== 1 || paths.get(row.path) !== 1;
    return Object.freeze({
      ...row,
      name: validName(row.name) ? row.name : "未识别项目",
      rootStatus: review(row, duplicate),
    });
  });
}
