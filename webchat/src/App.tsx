import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { request, setAuthToken, WebChatHttpError } from "./api";
import { ChatPanel } from "./components/ChatPanel";
import { ContextPane, type WorkspaceSaveStatus } from "./components/ContextPane";
import { ConversationSidebar } from "./components/ConversationSidebar";
import { Icon } from "./components/Icon";
import { LoginView } from "./components/LoginView";
import {
  createConversationDraft,
  isPersistedConversation,
} from "./conversationDraft";
import { conversationKey } from "./format";
import { useRealtime } from "./hooks/useRealtime";
import { normalizeQuickPhrases } from "./quickPhrases";
import { routeTaskEvent } from "./taskEventGate";
import { TaskUiState, type UiRun } from "./taskUiState";
import { prepareWorkspaceWrite } from "./workspaceWrite";
import { reviewWorkspaceRoots, ROOT_LIST_ISSUE, WORKSPACE_ROOT } from "./workspaceRoots";
import { CHILD_LIST_ISSUE, reviewWorkspaceChildren, type WorkspaceListItem } from "./workspaceChildren";
import { editorProjectContext, excludesEditorTarget, type CheckedProject } from "./workspaceSelection";
import type {
  ApprovalRequest,
  ApprovalResult,
  Attachment,
  BootstrapPayload,
  ChatMessage,
  Conversation,
  ConversationCreateTarget,
  ConversationMode,
  MobileSection,
  QuickPhrase,
  RealtimeEventData,
  RealtimeEventName,
  RunResult,
  WorkspaceFilePayload,
  WorkspaceInfo,
  WorkspaceListing,
} from "./types";

interface WorkspaceEditor {
  // The same path may be opened twice. The file object identifies one opening,
  // and each immutable editor snapshot identifies one revision of that opening.
  readonly file: { readonly path: string };
  readonly content: string;
  readonly dirty: boolean;
  // Once contradicted, only a new successful file opening can restore a binding.
  readonly targetLost?: true;
}

const TOKEN_STORAGE_KEY = "tianxuan_webchat_token";
const MOBILE_SECTION_ICON = {
  chat: "agent",
  workspace: "workspace",
} as const;
const CONVERSATION_MODES = new Set<ConversationMode>(["normal"]);

function normalizeConversationMode(mode: string | undefined): ConversationMode {
  return CONVERSATION_MODES.has(mode as ConversationMode)
    ? (mode as ConversationMode)
    : "normal";
}

function matchesRunReceipt(result: RunResult | null, run: UiRun, mode: ConversationMode): boolean {
  // POST acknowledges dispatch, never completion. Never substitute our own ID
  // for a missing field or coerce numeric identifiers into strings.
  return result?.taskId === run.taskId
    && (result.conversation === undefined || result.conversation?.id === run.conversationId)
    && (result.conversation?.mode === undefined || result.conversation.mode === mode)
    && (result.conversationMode === undefined || result.conversationMode === mode)
    && (result.turnId === undefined || (typeof result.turnId === "string"
      && result.turnId.length > 0 && result.turnId.length <= 256
      && result.turnId.trim() === result.turnId && !/[\u0000-\u001f\u007f]/u.test(result.turnId)));
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error ?? "请求失败");
}

function initialToken(): string {
  const queryToken = new URLSearchParams(window.location.search).get("token")?.trim();
  return queryToken || localStorage.getItem(TOKEN_STORAGE_KEY)?.trim() || "";
}

function createTaskId(): string {
  if (typeof crypto.randomUUID === "function") return crypto.randomUUID();
  return `web-${Date.now()}-${Math.random().toString(36).slice(2, 12)}`;
}

export default function App() {
  const [authenticated, setAuthenticated] = useState(false);
  const [authenticating, setAuthenticating] = useState(false);
  const [loginError, setLoginError] = useState("");
  const [globalError, setGlobalError] = useState("");
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [selectedConversation, setSelectedConversation] = useState<Conversation | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [approvals, setApprovals] = useState<ApprovalRequest[]>([]);
  const [pendingSend, setPendingSend] = useState<{ origin: Conversation | null } | null>(null);
  const sending = pendingSend !== null && (
    pendingSend.origin === selectedConversation
    || (isPersistedConversation(pendingSend.origin)
      && conversationKey(pendingSend.origin) === conversationKey(selectedConversation))
  );
  const [tasks] = useState(() => new TaskUiState());
  const visibleRun = useSyncExternalStore(
    tasks.subscribe, () => tasks.current(String(selectedConversation?.id ?? "")),
  );
  const [workspaceInfo, setWorkspaceInfo] = useState<WorkspaceInfo | null>(null);
  const [workspacePath, setWorkspacePath] = useState("");
  const [workspaceItems, setWorkspaceItems] = useState<WorkspaceListItem[]>([]);
  const [workspaceListIssue, setWorkspaceListIssue] = useState("");
  const latestItems = useRef(workspaceItems);
  const [checkedProjects, setCheckedProjects] = useState<readonly CheckedProject[]>([]);
  const [workspaceEditor, setWorkspaceEditor] = useState<WorkspaceEditor | null>(null);
  const [workspaceFileIssue, setWorkspaceFileIssue] = useState("");
  const [workspaceSaveStatus, setWorkspaceSaveStatus] = useState<WorkspaceSaveStatus>("idle");
  const latestSave = useRef<WorkspaceSaveStatus>("idle");
  const latestEditor = useRef<WorkspaceEditor | null>(null);
  // Local observation only, scoped to this opening. Not a host version or a writer ID.
  const workspaceChangeNotice = useRef<symbol | null>(null);
  const pendingFileRead = useRef<{ path: string; notified: boolean } | null>(null);
  const pendingListing = useRef<{ foreground: boolean } | null>(null);
  const workspaceFilePath = workspaceEditor?.file.path ?? null;
  const workspaceProjectContext = useMemo(
    () => workspaceEditor?.targetLost ? null : editorProjectContext(checkedProjects, workspacePath, workspaceFilePath),
    [checkedProjects, workspacePath, workspaceFilePath, workspaceEditor?.targetLost],
  );
  const workspaceContent = workspaceEditor?.content ?? "";
  const workspaceDirty = workspaceEditor?.dirty ?? false;
  const workspaceWrite = useMemo(
    () => workspaceDirty && workspaceFilePath ? prepareWorkspaceWrite(workspaceFilePath, workspaceContent) : null,
    [workspaceDirty, workspaceFilePath, workspaceContent],
  );
  const [quickPhrases, setQuickPhrases] = useState<QuickPhrase[]>([]);
  const [mobileSection, setMobileSectionState] = useState<MobileSection>("chat");
  const [drawer, setDrawer] = useState<{ opener: HTMLButtonElement } | null>(null);
  const liveDrawer = useRef<typeof drawer>(null);
  const returnFocus = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLElement>(null);
  const scrimRef = useRef<HTMLButtonElement>(null);
  const conversationsOpen = drawer !== null;
  const [leftSidebarCollapsed, setLeftSidebarCollapsed] = useState(false);
  const [rightSidebarCollapsed, setRightSidebarCollapsed] = useState(false);
  const [toast, setToast] = useState("");
  const selectedRef = useRef<Conversation | null>(null);
  const creatingDrafts = useRef(new Set<Conversation | null>());
  const streamRef = useRef({ offline: false });
  const messageVersion = useRef(0);
  const conversationHistoryRef = useRef<string[]>([]);
  const conversationHistoryIndexRef = useRef(-1);
  const workspacePathRef = useRef("");
  const toastTimerRef = useRef<number | null>(null);
  const autoLoginToken = useRef(initialToken());

  function showError(error: unknown) {
    setGlobalError(errorMessage(error));
  }

  function showToast(message: string) {
    if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    setToast(message);
    toastTimerRef.current = window.setTimeout(() => setToast(""), 2600);
  }

  function applyConversationSnapshot(conversation: Conversation) {
    if (!isPersistedConversation(conversation)) return;
    setConversations((current) => [
      conversation,
      ...current.filter((item) => String(item.id) !== String(conversation.id)),
    ].sort((left, right) => Number(right.updatedAt ?? 0) - Number(left.updatedAt ?? 0)));
    if (String(selectedRef.current?.id ?? "") === String(conversation.id)) {
      selectedRef.current = conversation;
      setSelectedConversation(conversation);
    }
  }

  function recordConversationNavigation(conversation: Conversation | null) {
    if (!isPersistedConversation(conversation)) return;
    const key = conversationKey(conversation);
    const history = conversationHistoryRef.current;
    const index = conversationHistoryIndexRef.current;
    if (history[index] === key) return;
    const nextHistory = [...history.slice(0, index + 1), key].slice(-50);
    conversationHistoryRef.current = nextHistory;
    conversationHistoryIndexRef.current = nextHistory.length - 1;
  }

  function navigationTarget(direction: -1 | 1) {
    const conversationsByKey = new Map(
      conversations.map((conversation) => [conversationKey(conversation), conversation]),
    );
    const history = conversationHistoryRef.current;
    for (
      let index = conversationHistoryIndexRef.current + direction;
      index >= 0 && index < history.length;
      index += direction
    ) {
      const conversation = conversationsByKey.get(history[index]);
      if (conversation) return { conversation, index };
    }
    return null;
  }

  async function navigateConversationHistory(direction: -1 | 1) {
    const target = navigationTarget(direction);
    if (!target) return;
    conversationHistoryIndexRef.current = target.index;
    selectedRef.current = target.conversation;
    setSelectedConversation(target.conversation);
    setApprovals([]);
    await Promise.all([
      loadMessages(target.conversation),
      loadApprovals(target.conversation),
    ]);
  }

  async function loadMessages(conversation = selectedRef.current) {
    if (streamRef.current.offline || !conversation || !isPersistedConversation(conversation)
        || conversationKey(conversation) !== conversationKey(selectedRef.current)) return;
    const version = ++messageVersion.current;
    const current = () => version === messageVersion.current
      && conversationKey(conversation) === conversationKey(selectedRef.current);
    try {
      const payload = await request<ChatMessage[]>(`/conversations/${conversation.id}/messages`, {
        cache: "no-store",
        query: { mode: conversation.mode ?? "normal" },
      });
      if (current() && Array.isArray(payload)) setMessages(payload);
    } catch (error) {
      if (current()) showError(error);
    }
  }

  function selectedId() {
    return String(selectedRef.current?.id ?? "");
  }

  async function loadApprovals(conversation = selectedRef.current) {
    if (!conversation || !isPersistedConversation(conversation)) {
      setApprovals([]);
      return;
    }
    if (streamRef.current.offline || conversationKey(conversation) !== conversationKey(selectedRef.current)) return;
    const canApply = tasks.beginApprovalRead(String(conversation.id));
    try {
      const payload = await request<ApprovalRequest[]>(`/conversations/${conversation.id}/approvals`, {
        cache: "no-store",
      });
      if (canApply(selectedId())) setApprovals(Array.isArray(payload) ? payload : []);
    } catch {
      if (canApply(selectedId())) setApprovals([]);
    }
  }

  async function resolveApproval(requestId: string, approved: boolean) {
    const conversation = selectedRef.current;
    if (!conversation || !isPersistedConversation(conversation)
        || conversationKey(conversation) !== conversationKey(selectedConversation)) return;
    const id = String(conversation.id);
    const previous = tasks.current(id);
    const stream = streamRef.current;
    if (stream.offline || previous?.unresolvedSince !== undefined
        || !approvals.some(item => item.id === requestId)) return;
    try {
      const result = await request<ApprovalResult>(
        `/conversations/${conversation.id}/approvals/${encodeURIComponent(requestId)}`,
        {
          method: "POST",
          body: { approved },
        },
      );
      if (stream !== streamRef.current || result?.accepted !== true || tasks.current(id) !== previous) return;
      if (result.taskId && (!previous || result.taskId === previous.taskId)) {
        tasks.begin(id, result.taskId);
      }
      tasks.invalidateApprovals(id);
      if (selectedId() !== id) return;
      setApprovals((current) => current.filter((item) => item.id !== requestId));
      showToast(approved ? "已批准并继续执行" : "已拒绝执行");
      await loadMessages(conversation);
    } catch (error) {
      if (stream === streamRef.current && selectedId() === id && tasks.current(id) === previous) showError(error);
    }
  }

  async function loadConversations(preserveSelection = true) {
    const payload = await request<Conversation[]>("/conversations");
    const previousKey = preserveSelection ? conversationKey(selectedRef.current) : null;
    const nextConversations = (Array.isArray(payload) ? payload : [])
      .sort((left, right) => Number(right.updatedAt ?? 0) - Number(left.updatedAt ?? 0));
    const currentSelection = selectedRef.current;
    if (
      preserveSelection
      && currentSelection
      && !isPersistedConversation(currentSelection)
    ) {
      setConversations(nextConversations);
      setSelectedConversation(currentSelection);
      return;
    }
    const nextSelected = nextConversations.find((item) => conversationKey(item) === previousKey)
      ?? nextConversations[0]
      ?? null;
    const selectionChanged = conversationKey(nextSelected) !== previousKey;
    setConversations(nextConversations);
    selectedRef.current = nextSelected;
    setSelectedConversation(nextSelected);
    recordConversationNavigation(nextSelected);
    if (nextSelected) {
      if (selectionChanged) {
        setMessages([]);
        setApprovals([]);
      }
      await Promise.all([
        loadMessages(nextSelected),
        loadApprovals(nextSelected),
      ]);
    } else {
      setMessages([]);
      setApprovals([]);
    }
  }

  function checkWorkspaceTargets(path: string, rows: WorkspaceListItem[]) {
    const editor = latestEditor.current;
    if (editor && !editor.targetLost && excludesEditorTarget(path, rows, editor.file.path)) {
      // Keep this opening, all edits and any pending write. Replacing the
      // snapshot also revokes Save callbacks captured before this render.
      latestEditor.current = { ...editor, targetLost: true };
      setWorkspaceEditor(latestEditor.current);
      if (editor.dirty && pendingFileRead.current) {
        // The earlier discard decision predates the loss of the original target.
        pendingFileRead.current = null;
        setWorkspaceFileIssue("此前的切换确认已失效，请保留修改后重新选择文件。");
      }
      if (latestSave.current === "saved" || latestSave.current === "newer") updateWorkspaceSave("receipt_only");
    }
    if (pendingFileRead.current && excludesEditorTarget(path, rows, pendingFileRead.current.path)) {
      pendingFileRead.current = null;
      setWorkspaceFileIssue("列表已变化，未打开所选文件。请刷新后重新选择。");
    }
  }

  function showWorkspaceListing(path: string, rows: WorkspaceListItem[], issue = "") {
    if (!issue) {
      checkWorkspaceTargets(path, rows);
      if (path === WORKSPACE_ROOT) {
        setCheckedProjects(rows.filter(row => row.rootStatus === "ready").map(({ name, path }) => ({ name, path })));
      }
    }
    latestItems.current = rows;
    workspacePathRef.current = path;
    setWorkspacePath(path);
    setWorkspaceItems(rows);
    setWorkspaceListIssue(issue);
  }

  function rejectWorkspaceListing(requested: string) {
    // A bad reply must not switch the project associated with a new draft.
    if (requested === WORKSPACE_ROOT) showWorkspaceListing(WORKSPACE_ROOT, [], ROOT_LIST_ISSUE);
    else showWorkspaceListing(workspacePathRef.current, [], CHILD_LIST_ISSUE);
  }

  async function loadWorkspace(path = workspacePathRef.current, foreground = true) {
    // Bootstrap and SSE refreshes must not supersede a user's navigation.
    if (!path || (!foreground && pendingListing.current?.foreground)) return;
    if (foreground) pendingFileRead.current = null;
    const ticket = { foreground };
    pendingListing.current = ticket;
    try {
      const payload = await request<WorkspaceListing>("/workspaces", { query: { path } });
      if (pendingListing.current !== ticket) return;
      if (payload?.path !== path || !Array.isArray(payload.items)) {
        rejectWorkspaceListing(path);
        return;
      }
      showWorkspaceListing(path, path === WORKSPACE_ROOT
        ? reviewWorkspaceRoots(payload.items)
        : reviewWorkspaceChildren(path, payload.items));
    } catch {
      if (pendingListing.current === ticket) rejectWorkspaceListing(path);
    } finally {
      if (pendingListing.current === ticket) pendingListing.current = null;
    }
  }

  async function authenticate(token: string) {
    setLoginError("");
    setAuthenticating(true);
    try {
      await request("/session/bootstrap", { method: "POST", body: { token } });
      setAuthToken(token);
      localStorage.setItem(TOKEN_STORAGE_KEY, token);
      const bootstrap = await request<BootstrapPayload>("/bootstrap");
      const info = bootstrap?.workspace?.workspace ?? null;
      const rootPath = bootstrap?.workspace?.root?.path ?? info?.rootPath ?? "";
      setWorkspaceInfo(info);
      setQuickPhrases(normalizeQuickPhrases(bootstrap?.quickPhrases));
      workspacePathRef.current = rootPath;
      setWorkspacePath(rootPath);
      setAuthenticated(true);

      const url = new URL(window.location.href);
      if (url.searchParams.has("token")) {
        url.searchParams.delete("token");
        window.history.replaceState(null, "", `${url.pathname}${url.search}${url.hash}`);
      }
      await Promise.all([
        loadConversations(false),
        rootPath ? loadWorkspace(rootPath, false) : Promise.resolve(),
      ]);
    } catch (error) {
      setAuthToken("");
      localStorage.removeItem(TOKEN_STORAGE_KEY);
      setLoginError(errorMessage(error));
      setAuthenticated(false);
    } finally {
      setAuthenticating(false);
    }
  }

  function openConversations(event: React.MouseEvent<HTMLButtonElement>) {
    const opener = event.currentTarget;
    if (liveDrawer.current || !opener.isConnected || opener.disabled) return;
    returnFocus.current = null;
    const visit = { opener };
    liveDrawer.current = visit;
    setDrawer(visit);
  }

  function closeConversations(restore = true) {
    if (!drawer || liveDrawer.current !== drawer) return;
    liveDrawer.current = null;
    returnFocus.current = restore ? drawer.opener : null;
    setDrawer(null);
  }

  function onDrawerKeyDown(event: React.KeyboardEvent<HTMLElement>) {
    if (!drawer || liveDrawer.current !== drawer || event.key !== "Escape" || event.defaultPrevented ||
        event.repeat || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey ||
        event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
    const doc = event.currentTarget.ownerDocument;
    const active = doc.activeElement;
    if (!active || active !== event.target || !event.currentTarget.contains(active) || doc.hidden || !doc.hasFocus()) return;
    // The first Escape in a populated search field belongs to its native clear action.
    const field = active as HTMLInputElement;
    if (field.type === "search" && field.value) {
      event.stopPropagation();
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    closeConversations();
  }

  useEffect(() => {
    const panel = panelRef.current;
    if (!drawer) {
      // Wait for React to remove inert before restoring the exact opening button.
      const trigger = returnFocus.current;
      returnFocus.current = null;
      if (!trigger || !panel || !trigger.isConnected || trigger.disabled || !trigger.getClientRects().length) return;
      const doc = trigger.ownerDocument;
      const active = doc.activeElement;
      if (!doc.hidden && doc.hasFocus() && (active === doc.body || panel.contains(active) || active === scrimRef.current)) {
        trigger.focus({ preventScroll: true });
      }
      return;
    }
    const doc = drawer.opener.ownerDocument;
    const narrow = doc.defaultView?.matchMedia("(max-width: 1100px)");
    if (!narrow?.matches) {
      closeConversations(false);
      return;
    }
    if (!doc.hidden && doc.hasFocus() && (doc.activeElement === drawer.opener || doc.activeElement === doc.body)) {
      panel?.focus({ preventScroll: true });
    }
    const resize = () => { if (!narrow.matches) closeConversations(false); };
    narrow.addEventListener("change", resize);
    return () => narrow.removeEventListener("change", resize);
  }, [drawer]);

  function createConversation(target: ConversationCreateTarget) {
    setGlobalError("");
    const draftConversation = createConversationDraft(
      target.mode,
      Date.now(),
    );
    selectedRef.current = draftConversation;
    setSelectedConversation(draftConversation);
    setMessages([]);
    setApprovals([]);
    closeConversations();
  }

  async function selectConversation(conversation: Conversation) {
    selectedRef.current = conversation;
    setSelectedConversation(conversation);
    setMessages([]);
    setApprovals([]);
    recordConversationNavigation(conversation);
    closeConversations();
    await Promise.all([
      loadMessages(conversation),
      loadApprovals(conversation),
    ]);
  }

  async function deleteConversation(conversation: Conversation | null = selectedRef.current) {
    if (!conversation || !isPersistedConversation(conversation)) return;
    if (!window.confirm(`删除“${conversation.title || "当前对话"}”？此操作无法撤销。`)) return;
    try {
      await request(`/conversations/${conversation.id}`, { method: "DELETE" });
      const deletedRun = tasks.current(String(conversation.id));
      if (deletedRun) tasks.finish(deletedRun);
      await loadConversations(true);
      showToast("会话已删除");
    } catch (error) {
      showError(error);
    }
  }

  async function sendMessage(text: string, attachments: Attachment[]): Promise<boolean> {
    const stream = streamRef.current;
    if (stream.offline || tasks.current(selectedId())
        || conversationKey(selectedConversation) !== conversationKey(selectedRef.current)) return false;
    const origin = selectedRef.current;
    // Until a draft has an ID, tasks.current() alone cannot block a second click.
    const creating = !isPersistedConversation(origin);
    if (creating && creatingDrafts.current.has(origin)) return false;
    if (creating) creatingDrafts.current.add(origin);
    setGlobalError("");
    let placeholder: ChatMessage | null = null;
    let outgoing: UiRun | null = null;
    const submission = { origin };
    setPendingSend(submission);

    function markSendUncertain(run: UiRun) {
      if (stream !== streamRef.current) return;
      const current = tasks.current(run.conversationId);
      // A waiting hint may precede the response. It cannot settle a lost
      // submission. Never replace a stop request, a terminal or the next run.
      if (current === run || (current?.taskId === run.taskId
          && current.renderId === null && current.unresolvedSince === undefined)) {
        tasks.markUnconfirmed(current, Date.now(), "send_uncertain");
      }
    }

    try {
      let conversation = origin;
      if (!isPersistedConversation(conversation)) {
        const draftMode = normalizeConversationMode(conversation?.mode);
        const currentWorkspace = workspacePathRef.current.startsWith("/workspace/")
          ? workspacePathRef.current.split("/").slice(0, 3).join("/")
          : "";
        conversation = await request<Conversation>("/conversations", {
          method: "POST",
          body: {
            title: text.trim().split(/\r?\n/, 1)[0].slice(0, 48) || "图片任务",
            mode: draftMode,
            ...(currentWorkspace ? { workspace: currentWorkspace } : {}),
          },
        });
        if (typeof conversation?.id !== "string" || !/^[A-Za-z0-9_-]{1,256}$/.test(conversation.id)
            || (conversation.mode !== undefined && conversation.mode !== draftMode)) {
          throw new Error("无法核对新会话编号，未提交任务。请在天玄应用中查看。");
        }
        conversation = { ...conversation, mode: draftMode };
        if (selectedRef.current === origin) {
          selectedRef.current = conversation;
          setSelectedConversation(conversation);
          recordConversationNavigation(conversation);
        }
        applyConversationSnapshot(conversation);
      }
      if (!conversation) throw new Error("无法创建新对话");
      // A draft may have acquired its conversation ID across a disconnect.
      if (stream !== streamRef.current || tasks.current(String(conversation.id))) return false;
      const conversationMode = normalizeConversationMode(conversation.mode);
      const taskId = createTaskId();
      const userMessageCreatedAt = Date.now();
      const optimisticUserEntryId = `${taskId}-user`;
      const optimisticUserMessage: ChatMessage = {
        id: optimisticUserEntryId,
        type: 1,
        user: 1,
        content: {
          id: optimisticUserEntryId,
          text,
          ...(attachments.length ? { attachments } : {}),
        },
        createAt: userMessageCreatedAt,
      };
      placeholder = optimisticUserMessage;
      outgoing = tasks.begin(String(conversation.id), taskId);
      if (selectedId() === outgoing.conversationId) {
        messageVersion.current++;
        setApprovals([]);
        setMessages((current) => [...current, optimisticUserMessage]);
      }
      const result = await request<RunResult>(`/conversations/${conversation.id}/runs`, {
        method: "POST",
        body: {
          taskId,
          userMessage: text,
          userMessageCreatedAt,
          conversationMode,
          attachments,
        },
      });
      if (stream !== streamRef.current) return false;
      const current = tasks.current(outgoing.conversationId);
      if (current && (current.taskId !== taskId || current.unresolvedSince !== undefined)) return false;
      if (!matchesRunReceipt(result, outgoing, conversationMode)) {
        markSendUncertain(outgoing);
        return false;
      }
      if (current === outgoing) {
        if (result.conversation) applyConversationSnapshot({ ...result.conversation, mode: conversationMode });
        tasks.acknowledge(outgoing, result.turnId);
        if (selectedId() === outgoing.conversationId) void loadConversations(true).catch(showError);
      }
      // ChatPanel clears its draft on true. A late response belongs to its
      // originating conversation, not to the newly selected composer.
      return selectedId() === outgoing.conversationId;
    } catch (error) {
      if (!outgoing) {
        // No run was submitted; creation itself may still have reached the host.
        if (selectedRef.current === origin) showError(error);
      } else if (error instanceof WebChatHttpError && [401, 413, 431].includes(error.status)) {
        // v0.46.0 rejects these before startRun. Remove only our own local echo,
        // never a server replacement that happens to share its message ID.
        if (tasks.finish(outgoing) && selectedId() === outgoing.conversationId) {
          setMessages((current) => current.filter((message) => message !== placeholder));
          showError(error);
        }
      } else {
        // Even 400 may be returned after dispatch. Empty messages are not proof
        // that a session can be deleted. Do not probe, retry or clear history.
        markSendUncertain(outgoing);
      }
      return false;
    } finally {
      if (creating) creatingDrafts.current.delete(origin);
      setPendingSend((current) => current === submission ? null : current);
    }
  }

  async function cancelRun() {
    const stream = streamRef.current;
    if (stream.offline || !visibleRun?.renderId || visibleRun.conversationId !== selectedId()
        || tasks.current(visibleRun.conversationId) !== visibleRun) return;
    const at = Date.now();
    const pending = tasks.markUnconfirmed(visibleRun, at, "cancel_uncertain");
    if (!pending) return;
    setApprovals([]);
    try {
      const receipt = await request<{ cancelled?: unknown } | null>(
        `/tasks/${encodeURIComponent(visibleRun.taskId)}/cancel`, { method: "POST" },
      );
      // v0.46.0 reports whether a WebChat mapping existed, not whether the
      // asynchronous session-wide cancellation has finished.
      if (stream !== streamRef.current || typeof receipt?.cancelled !== "boolean") return;
      tasks.markUnconfirmed(pending, at, receipt.cancelled ? "cancel_requested" : "cancel_missing");
    } catch {
      // A lost response cannot prove either success or failure. Do not retry.
    }
  }

  function updateWorkspaceSave(status: WorkspaceSaveStatus) {
    // Update before the next render: two clicks can share one callback.
    latestSave.current = status;
    setWorkspaceSaveStatus(status);
  }

  function replaceWorkspaceEditor(next: WorkspaceEditor) {
    // Unresolved writes and change notices follow edits, not a new opening.
    const freshOpening = latestEditor.current?.file !== next.file;
    if (freshOpening) workspaceChangeNotice.current = null;
    if (freshOpening || (next.dirty && latestSave.current === "saved")) {
      updateWorkspaceSave("idle");
    }
    // Synchronous identity checks also protect callbacks captured before render.
    pendingFileRead.current = null;
    latestEditor.current = next;
    setWorkspaceEditor(next);
    setWorkspaceFileIssue("");
  }

  async function openWorkspaceFile(path: string) {
    if (latestSave.current === "saving") return;
    pendingFileRead.current = null;
    if (latestEditor.current?.dirty
        && !window.confirm("当前文件有未保存的修改。成功打开所选文件后将放弃这些修改，继续吗？")) return;
    pendingListing.current = null;
    const ticket = { path, notified: false };
    pendingFileRead.current = ticket;
    setWorkspaceFileIssue("");
    try {
      const payload = await request<WorkspaceFilePayload>("/workspaces/file", {
        query: { path, maxChars: 64_000 },
      });
      if (pendingFileRead.current !== ticket || ticket.notified) return;
      if (typeof payload?.content !== "string") {
        setWorkspaceFileIssue("未收到有效的文件内容，编辑器内容未变。");
        return;
      }
      replaceWorkspaceEditor({ file: { path }, content: payload.content, dirty: false });
    } catch {
      if (pendingFileRead.current === ticket && !ticket.notified) setWorkspaceFileIssue("读取文件失败，编辑器内容未变。");
    } finally {
      if (pendingFileRead.current === ticket) pendingFileRead.current = null;
    }
  }

  function workspaceParentPath(): string {
    const root = String(workspaceInfo?.rootPath ?? "").replace(/\/$/, "");
    const current = String(workspacePathRef.current).replace(/\/$/, "");
    if (!current || current === root) return current;
    const index = current.lastIndexOf("/");
    const parent = index > 0 ? current.slice(0, index) : "/";
    return root && !parent.startsWith(root) ? root : parent;
  }

  async function saveWorkspaceFile() {
    if (!workspaceEditor || workspaceEditor.targetLost || latestEditor.current !== workspaceEditor
        || latestItems.current !== workspaceItems || !workspaceWrite?.usage.allowed || latestSave.current === "saving") return;
    const switched = workspaceProjectContext?.current
      ? `正在浏览项目「${workspaceProjectContext.current}」。本次保存仍写入原项目「${workspaceProjectContext.source}」。` : "";
    const status = latestSave.current;
    const observed = workspaceChangeNotice.current;
    const uncertain = status === "uncertain" ? "上次保存结果待确认。" : "";
    const changed = observed ? "收到同一路径的变更通知，可能来自本页。当前版本未经核对。" : "";
    const review = uncertain || changed ? "请先在天玄应用中核对文件。" : "";
    if (switched || review) {
      if (!window.confirm(switched + uncertain + changed + review + "确定用当前草稿覆盖目标文件吗？")) return;
      if (latestEditor.current !== workspaceEditor || latestSave.current !== status) return;
      if (workspaceChangeNotice.current !== observed) {
        setWorkspaceFileIssue("确认期间收到新的变更通知，本次未发送。请核对后再保存。");
        return;
      }
      if (latestItems.current !== workspaceItems) return;
    }

    // A later notification belongs to the next decision, even during this PUT.
    workspaceChangeNotice.current = null;
    pendingFileRead.current = null;
    setWorkspaceFileIssue("");
    updateWorkspaceSave("saving");
    try {
      const receipt = await request<{ saved?: unknown } | null>("/workspaces/file", {
        method: "PUT",
        body: workspaceWrite.body,
      });
      if (receipt?.saved !== true) {
        updateWorkspaceSave("uncertain");
      } else if (latestEditor.current?.targetLost) {
        // The host acknowledged a write, but this may no longer identify the file.
        updateWorkspaceSave("receipt_only");
      } else if (latestEditor.current !== workspaceEditor) {
        updateWorkspaceSave("newer");
      } else {
        replaceWorkspaceEditor({ ...workspaceEditor, dirty: false });
        updateWorkspaceSave("saved");
      }
    } catch {
      // The host can write before a receipt is lost. Never retry automatically.
      updateWorkspaceSave("uncertain");
    }
  }

  function sameSelectedConversation(data: RealtimeEventData): boolean {
    const selected = selectedRef.current;
    return Boolean(
      selected
      && String(data.conversationId ?? "") === String(selected.id)
      && String(data.conversationMode ?? data.mode ?? "normal") === String(selected.mode ?? "normal"),
    );
  }

  function handleRealtimeEvent(
    eventName: Exclude<RealtimeEventName, "chat_task_event">,
    data: RealtimeEventData,
  ) {
    if (["conversation_created", "conversation_updated", "conversation_deleted"].includes(eventName)) {
      void loadConversations(true).catch(showError);
      return;
    }
    if (eventName === "messages_replaced" && sameSelectedConversation(data)) {
      if (!Array.isArray(data.messages)) return;
      messageVersion.current++;
      setMessages(data.messages);
      return;
    }
    if (eventName === "workspace_changed" && workspacePathRef.current) {
      const editor = latestEditor.current;
      if (editor && !editor.targetLost && data?.path === editor.file.path) {
        // Identical path events still represent separate observations; either can be our own echo.
        workspaceChangeNotice.current = Symbol();
      }
      const pending = pendingFileRead.current;
      if (pending && !pending.notified && data?.path === pending.path) {
        // The host supplies neither a version nor an ordering between GET and SSE.
        // A matching listing cannot establish which snapshot is in flight.
        pending.notified = true;
        setWorkspaceFileIssue("读取时收到所选文件的变更通知，未打开该文件。请重新选择。");
      }
      void loadWorkspace(workspacePathRef.current, false);
      return;
    }
  }

  function handleTaskEvent(raw: string) {
    const hint = routeTaskEvent("chat_task_event", raw, tasks.current);
    if (!hint || !tasks.receive(hint) || hint.conversationId !== selectedId()) return;
    // Both terminal kinds clear this run's controls; neither implies tool success.
    // Waiting retains the run identity and obtains approvals from the host.
    setApprovals([]);
    if (hint.action === "refresh_approvals") void loadApprovals();
  }

  function handleStreamGap(reconnected: boolean) {
    streamRef.current = { offline: !reconnected };
    if (!reconnected) {
      messageVersion.current++;
      tasks.markDisconnected(Date.now());
      setApprovals([]);
      return;
    }
    // v0.46.0 exposes only session-level reads, not a run status lookup or
    // event replay. A pending list or a message can never decide task state.
    const selected = selectedRef.current;
    if (!selected || !isPersistedConversation(selected)) return;
    void loadMessages(selected);
    void loadApprovals(selected);
  }

  const connectionStatus = useRealtime(authenticated, handleRealtimeEvent, handleTaskEvent, handleStreamGap);

  function selectMobileSection(section: MobileSection) {
    setMobileSectionState(section);
  }

  useEffect(() => {
    const token = autoLoginToken.current;
    if (token) void authenticate(token);
    return () => {
      if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    };
  }, []);

  useEffect(() => {
    const guard = (event: BeforeUnloadEvent) => {
      if (!workspaceDirty) return;
      event.preventDefault();
    };
    window.addEventListener("beforeunload", guard);
    return () => window.removeEventListener("beforeunload", guard);
  }, [workspaceDirty]);

  if (!authenticated) {
    return (
      <LoginView
        initialToken={autoLoginToken.current}
        busy={authenticating}
        error={loginError}
        onLogin={authenticate}
      />
    );
  }

  const previousConversation = navigationTarget(-1);
  const nextConversation = navigationTarget(1);

  return (
    <>
      <div
        className={[
          "app-view",
          conversationsOpen && "conversations-open",
          leftSidebarCollapsed && "left-sidebar-collapsed",
          rightSidebarCollapsed && "right-sidebar-collapsed",
        ].filter(Boolean).join(" ")}
        data-mobile-section={mobileSection}
      >
        <header className="desktop-navigation-bar">
          <nav className="desktop-navigation-group" aria-label="对话导航">
            <button
              className="topbar-icon"
              type="button"
              aria-label={leftSidebarCollapsed ? "展开左侧边栏" : "收起左侧边栏"}
              title={leftSidebarCollapsed ? "展开左侧边栏" : "收起左侧边栏"}
              aria-pressed={!leftSidebarCollapsed}
              onClick={() => setLeftSidebarCollapsed((collapsed) => !collapsed)}
            >
              <Icon name="panel-left" size={18} />
            </button>
            <button
              className="topbar-icon"
              type="button"
              aria-label="回退到上一会话"
              title="回退到上一会话"
              disabled={!previousConversation}
              onClick={() => void navigateConversationHistory(-1)}
            >
              <Icon name="arrow-left" size={18} />
            </button>
            <button
              className="topbar-icon"
              type="button"
              aria-label="前进到下一会话"
              title="前进到下一会话"
              disabled={!nextConversation}
              onClick={() => void navigateConversationHistory(1)}
            >
              <Icon name="arrow-right" size={18} />
            </button>
          </nav>
          <div className="desktop-navigation-group desktop-navigation-end">
            <button
              className="topbar-icon danger"
              type="button"
              aria-label="删除对话"
              title="删除对话"
              disabled={!isPersistedConversation(selectedConversation)}
              onClick={() => void deleteConversation()}
            >
              <Icon name="trash" size={16} />
            </button>
            <button
              className="topbar-icon"
              type="button"
              aria-label={rightSidebarCollapsed ? "展开右侧边栏" : "收起右侧边栏"}
              title={rightSidebarCollapsed ? "展开右侧边栏" : "收起右侧边栏"}
              aria-pressed={!rightSidebarCollapsed}
              onClick={() => setRightSidebarCollapsed((collapsed) => !collapsed)}
            >
              <Icon name="panel-right" size={18} />
            </button>
          </div>
        </header>
        <ConversationSidebar
          panelRef={panelRef}
          onDrawerKeyDown={conversationsOpen ? onDrawerKeyDown : undefined}
          conversations={conversations}
          selected={selectedConversation}
          connectionStatus={connectionStatus}
          onCreate={createConversation}
          onSelect={(conversation) => void selectConversation(conversation)}
          onDelete={(conversation) => deleteConversation(conversation)}
        />
        <ChatPanel
          conversation={selectedConversation}
          messages={messages}
          approvals={approvals}
          globalError={globalError}
          sending={sending}
          activeTaskId={visibleRun?.renderId ?? null}
          unresolvedSince={visibleRun?.unresolvedSince ?? null}
          unresolvedReason={visibleRun?.unresolvedReason}
          awaitingApproval={visibleRun?.renderId === null && visibleRun.unresolvedSince === undefined}
          offline={connectionStatus === "offline"}
          conversationsOpen={conversationsOpen}
          onOpenConversations={openConversations}
          onDelete={() => void deleteConversation()}
          onSend={sendMessage}
          onCancel={() => void cancelRun()}
          onResolveApproval={resolveApproval}
          onClearError={() => setGlobalError("")}
          onAttachmentError={showError}
          quickPhrases={quickPhrases}
        />
        <ContextPane
          workspacePath={workspacePath}
          workspaceItems={workspaceItems}
          workspaceListIssue={workspaceListIssue}
          workspaceFilePath={workspaceFilePath}
          workspaceTargetLost={workspaceEditor?.targetLost === true}
          workspaceProjectContext={workspaceProjectContext}
          workspaceContent={workspaceContent}
          workspaceDirty={workspaceDirty}
          workspaceWriteUsage={workspaceWrite?.usage ?? null}
          workspaceFileIssue={workspaceFileIssue}
          workspaceSaveStatus={workspaceSaveStatus}
          conversationsOpen={conversationsOpen}
          onOpenConversations={openConversations}
          onWorkspacePath={() => {
            const parent = workspaceParentPath();
            if (parent && parent !== workspacePathRef.current) void loadWorkspace(parent);
          }}
          onWorkspaceItem={(item) => {
            if (latestItems.current !== workspaceItems || !workspaceItems.includes(item)) return;
            const status = workspacePath === WORKSPACE_ROOT ? item.rootStatus : item.childStatus;
            if (status !== "ready") return;
            if (item.isDirectory) void loadWorkspace(item.path);
            else void openWorkspaceFile(item.path);
          }}
          onWorkspaceRefresh={() => void loadWorkspace()}
          onWorkspaceContent={(content) => {
            const current = latestEditor.current;
            if (!workspaceEditor || !current || current.file !== workspaceEditor.file) return;
            replaceWorkspaceEditor({ ...current, content, dirty: true });
          }}
          onWorkspaceSave={() => void saveWorkspaceFile()}
        />

        <nav className="mobile-nav" aria-label="Web Chat 区域" inert={conversationsOpen}>
          {(["chat", "workspace"] as MobileSection[]).map((section) => (
            <button
              className={mobileSection === section ? "active" : ""}
              type="button"
              onClick={() => selectMobileSection(section)}
              key={section}
            >
              <Icon name={MOBILE_SECTION_ICON[section]} size={18} />
              <span>{{ chat: "智枢", workspace: "工作区" }[section]}</span>
            </button>
          ))}
        </nav>
        <button
          className="conversation-scrim"
          type="button"
          aria-label="关闭对话列表"
          ref={scrimRef}
          onKeyDown={conversationsOpen ? onDrawerKeyDown : undefined}
          onClick={() => closeConversations()}
        />
      </div>
      {toast && <div className="toast" role="status">{toast}</div>}
    </>
  );
}
