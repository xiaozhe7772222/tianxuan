import { workspaceDownloadUrl } from "../api";
import { formatBytes } from "../format";
import { rootHint, WORKSPACE_ROOT } from "../workspaceRoots";
import { childHint, type WorkspaceListItem } from "../workspaceChildren";
import { FILE_CONTENT_UTF16_UNITS, PUT_BODY_BYTES, type WorkspaceWriteUsage } from "../workspaceWrite";
import type { WorkspaceProjectContext } from "../workspaceSelection";
import { Icon } from "./Icon";

const SAVE_MESSAGES = {
  saving: "正在保存。可继续编辑，收到结果后再保存或切换文件。",
  saved: "文件已保存。",
  receipt_only: "已收到保存回执，请在天玄应用中核对结果。",
  newer: "上一版已保存，当前修改尚未保存。",
  uncertain: "上次保存结果待确认。请先在天玄应用中核对文件，再决定是否覆盖。",
} as const;

export type WorkspaceSaveStatus = "idle" | keyof typeof SAVE_MESSAGES;

interface ContextPaneProps {
  workspacePath: string;
  workspaceItems: WorkspaceListItem[];
  workspaceListIssue: string;
  // Display only, not an authorization or decoding result. Null text is not an empty file.
  workspacePreview?: Readonly<{ caption: string; text: string | null } | { issue: string }>;
  workspaceFilePath: string | null;
  workspaceTargetLost: boolean;
  workspaceProjectContext: WorkspaceProjectContext | null;
  workspaceContent: string;
  workspaceDirty: boolean;
  workspaceWriteUsage: WorkspaceWriteUsage | null;
  workspaceFileIssue: string;
  workspaceSaveStatus: WorkspaceSaveStatus;
  conversationsOpen?: boolean;
  onOpenConversations: React.MouseEventHandler<HTMLButtonElement>;
  onWorkspacePath: () => void;
  onWorkspaceItem: (item: WorkspaceListItem) => void;
  onWorkspaceRefresh: () => void;
  onWorkspacePreviewRecheck?: () => void;
  onWorkspaceContent: (content: string) => void;
  onWorkspaceSave: () => void;
}

function WorkspaceSaveUsage({ usage }: { usage: WorkspaceWriteUsage }) {
  const { jsonUtf8Bytes, contentUtf16Units, unpairedSurrogateAt } = usage;
  const bodyTooLarge = jsonUtf8Bytes !== null && jsonUtf8Bytes > PUT_BODY_BYTES;
  const textTooLong = contentUtf16Units > FILE_CONTENT_UTF16_UNITS;
  const sizeProblem = jsonUtf8Bytes === null ? "无法计算请求大小"
    : bodyTooLarge && textTooLong ? "请求体和正文均超限"
    : bodyTooLarge ? "请求体超过 2 MiB"
    : textTooLong ? "正文超过 UTF-16 单元上限" : "";
  return (
    <div className="workspace-save-usage" role="group" tabIndex={0}
      aria-label="保存前检查" aria-describedby="workspace-save-usage">
      <div id="workspace-save-usage">
        <strong role="status">{!usage.allowed && <>
          {unpairedSurrogateAt != null &&
            `正文有不完整的字符（第 ${(unpairedSurrogateAt + 1).toLocaleString("zh-CN")} 个 UTF-16 单元），保存时可能变成问号。`}
          {sizeProblem && `${sizeProblem}。`}
          当前内容未发送。草稿仍在编辑器中。
          {unpairedSurrogateAt != null && "请重新输入该字符。"}
          {(bodyTooLarge || textTooLong) && "请缩短内容。"}
          {unpairedSurrogateAt != null && "修正后请手动保存。"}
        </>}</strong>
        <span>
          请求体（UTF-8 JSON，含路径和转义）：{jsonUtf8Bytes?.toLocaleString("zh-CN") ?? "未知"} / {PUT_BODY_BYTES.toLocaleString("zh-CN")} 字节
          {jsonUtf8Bytes !== null && jsonUtf8Bytes > PUT_BODY_BYTES
            && `，超出 ${(jsonUtf8Bytes - PUT_BODY_BYTES).toLocaleString("zh-CN")} 字节`}
        </span>
        <span>正文：{contentUtf16Units.toLocaleString("zh-CN")} / {FILE_CONTENT_UTF16_UNITS.toLocaleString("zh-CN")} 个 UTF-16 单元</span>
      </div>
    </div>
  );
}

export function ContextPane({
  workspacePath,
  workspaceItems,
  workspaceListIssue,
  workspacePreview,
  workspaceFilePath,
  workspaceTargetLost,
  workspaceProjectContext,
  workspaceContent,
  workspaceDirty,
  workspaceWriteUsage,
  workspaceFileIssue,
  workspaceSaveStatus = "idle",
  conversationsOpen = false,
  onOpenConversations,
  onWorkspacePath,
  onWorkspaceItem,
  onWorkspaceRefresh,
  onWorkspacePreviewRecheck,
  onWorkspaceContent,
  onWorkspaceSave,
}: ContextPaneProps) {
  const previewText = workspacePreview && !("issue" in workspacePreview) ? workspacePreview.text : null;
  const recheck = typeof previewText === "string" ? onWorkspacePreviewRecheck : undefined;
  const saving = workspaceSaveStatus === "saving";
  const uncertain = workspaceSaveStatus === "uncertain";
  const saveButton = saving ? "保存中" : uncertain && !workspaceTargetLost ? "再次保存" : "保存";
  // Keep a polite result target mounted. Alerts stay separate from the changing counters.
  const saveResult = workspaceSaveStatus === "idle" || uncertain ? null
    : workspaceTargetLost && saving ? "已提交，正在等待保存回执。" : SAVE_MESSAGES[workspaceSaveStatus];
  const saveDescription = [
    workspaceTargetLost && "workspace-save-target",
    workspaceFileIssue && "workspace-file-issue",
    uncertain && "workspace-save-uncertain",
    saveResult && "workspace-save-result",
    !workspaceTargetLost && workspaceProjectContext && "workspace-save-project",
    workspaceWriteUsage && "workspace-save-usage",
  ].filter(Boolean).join(" ") || undefined;
  return (
    <aside className="context-pane" inert={conversationsOpen}>
      <div className="mobile-context-header">
        {workspacePreview ? <span aria-hidden="true" /> : (
          <button
            className="appbar-icon"
            type="button"
            aria-label="打开对话列表"
            aria-controls="conversation-pane"
            aria-expanded={conversationsOpen}
            onClick={onOpenConversations}
          >
            <Icon name="menu" size={20} />
          </button>
        )}
        <strong>Linux 工作区</strong>
        <span />
      </div>

      <section id="workspace-panel" className="context-panel active">
        <header className="context-header">
          <div>
            <strong>Linux 工作区</strong>
            {workspacePreview ? (
              <span className="preview-directory">{workspacePath || "/workspace"}</span>
            ) : (
              <button className="path-button" type="button" title={workspacePath} onClick={onWorkspacePath}>
                {workspacePath || "/workspace"}
              </button>
            )}
          </div>
          <div className="header-actions">
            {!workspacePreview && workspaceFilePath && !workspaceTargetLost && (
              <a className="quiet-link" href={workspaceDownloadUrl(workspaceFilePath)} title="下载文件">
                <Icon name="download" size={15} /><span>下载</span>
              </a>
            )}
            <button
              className="quiet-button"
              type="button"
              aria-label={workspacePreview ? "复核当前只读预览的回执" : undefined}
              title={workspacePreview ? "仅复核本地回执，不重新读取文件" : undefined}
              disabled={Boolean(workspacePreview && !recheck)}
              onClick={workspacePreview ? recheck : onWorkspaceRefresh}
            >
              <Icon name="refresh" size={14} /><span>{workspacePreview ? "复核" : "刷新"}</span>
            </button>
            {!workspacePreview && (
              <button
                className="primary-small-button"
                type="button"
                aria-label={saving ? "正在保存工作区文件" : `${saveButton}工作区文件`}
                aria-describedby={saveDescription}
                disabled={saving || workspaceTargetLost || !workspaceDirty || !workspaceFilePath || !workspaceWriteUsage?.allowed}
                onClick={onWorkspaceSave}
              ><Icon name="save" size={14} /><span>{saveButton}</span></button>
            )}
          </div>
        </header>
        <div className="workspace-layout">
          <div className="workspace-list">
            {workspaceListIssue
              ? <div className="workspace-file-issue" role="alert">{workspaceListIssue}</div>
              : !workspaceItems.length && <div className="list-empty">当前工作区为空</div>}
            {workspaceItems.map((item, index) => {
              const root = workspacePath === WORKSPACE_ROOT;
              const hint = root ? rootHint(item.rootStatus) : childHint(item.childStatus);
              return (
                <button
                  className={`workspace-item${!workspacePreview && item.path === workspaceFilePath ? " active" : ""}${hint ? " unavailable" : ""}`}
                  type="button"
                  disabled={Boolean(hint) || (saving && !item.isDirectory)}
                  onClick={() => onWorkspaceItem(item)}
                  key={root || hint ? index : item.path}
                >
                  <Icon name={item.isDirectory ? "folder" : "file"} size={15} />
                  <span>{item.name}</span>
                  <small>{hint || (item.isDirectory ? "" : formatBytes(item.size))}</small>
                </button>
              );
            })}
          </div>
          {workspacePreview ? (
            <div key="preview" className="workspace-editor-wrap">
              <div className="workspace-editor-heading">
                {"issue" in workspacePreview
                  ? <div id="workspace-preview-note" className="workspace-file-issue" aria-atomic="true" role="alert">只读预览：{workspacePreview.issue}</div>
                  : <p id="workspace-preview-note" aria-atomic="true" role="status">{workspacePreview.caption}</p>}
              </div>
              <textarea
                id="workspace-editor"
                aria-label="只读预览正文"
                aria-describedby="workspace-preview-note"
                spellCheck={false}
                readOnly
                disabled={previewText === null}
                value={previewText ?? ""}
              />
            </div>
          ) : <div className="workspace-editor-wrap">
            <div className="workspace-editor-heading">
              <p>{workspaceFilePath || "选择文件以查看或编辑"}</p>
              {!workspaceTargetLost && workspaceProjectContext && (
                <div id="workspace-save-project" className="workspace-save-result" aria-atomic="true" role="status">
                  {workspaceProjectContext.current ? `正在浏览项目「${workspaceProjectContext.current}」。` : "当前在项目列表。"}
                  保存和下载仍指向原项目「{workspaceProjectContext.source}」的文件。
                </div>
              )}
              {workspaceTargetLost && (
                <div id="workspace-save-target" className="workspace-file-issue" aria-atomic="true" role="alert">
                  列表已变化，无法核对原文件。已暂停保存和下载。请先复制要保留的内容，再从列表重新打开文件。
                </div>
              )}
              {workspaceFileIssue && (
                <div id="workspace-file-issue" className="workspace-file-issue" aria-atomic="true" role="alert">{workspaceFileIssue}</div>
              )}
              <div id="workspace-save-result" className={saveResult ? "workspace-save-result" : undefined} aria-atomic="true" role="status">
                {saveResult}
              </div>
              {uncertain && (
                <div id="workspace-save-uncertain" className="workspace-file-issue" aria-atomic="true" role="alert">
                  {workspaceTargetLost ? "上次保存结果待确认，请在天玄应用中核对。" : SAVE_MESSAGES.uncertain}
                </div>
              )}
            </div>
            <textarea
              id="workspace-editor"
              aria-label="工作区文件正文"
              aria-describedby={saveDescription}
              spellCheck={false}
              disabled={!workspaceFilePath}
              value={workspaceContent}
              onChange={(event) => onWorkspaceContent(event.target.value)}
            />
            {workspaceWriteUsage && <WorkspaceSaveUsage usage={workspaceWriteUsage} />}
          </div>}
        </div>
      </section>
    </aside>
  );
}
