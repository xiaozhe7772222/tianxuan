import { useMemo, useState } from "react";
import { conversationKey, relativeDate } from "../format";
import type { ConnectionStatus, Conversation, ConversationCreateTarget } from "../types";
import { Icon } from "./Icon";

interface ConversationSidebarProps {
  panelRef?: React.Ref<HTMLElement>;
  onDrawerKeyDown?: React.KeyboardEventHandler<HTMLElement>;
  conversations: Conversation[];
  selected: Conversation | null;
  connectionStatus: ConnectionStatus;
  onCreate: (target: ConversationCreateTarget) => void;
  onSelect: (conversation: Conversation) => void;
  onDelete: (conversation: Conversation) => Promise<void>;
}

const STATUS_LABELS: Record<ConnectionStatus, string> = {
  online: "已连接天玄",
  offline: "连接中断，正在重试",
  connecting: "正在连接实时消息",
};

function displayTitle({ title }: Conversation): string {
  return typeof title === "string" && title.trim() ? title : "新会话";
}

export function ConversationSidebar({
  panelRef,
  onDrawerKeyDown,
  conversations,
  selected,
  connectionStatus,
  onCreate,
  onSelect,
  onDelete,
}: ConversationSidebarProps) {
  const [search, setSearch] = useState("");
  const query = search.trim().toLowerCase();
  const hasConversations = conversations.length > 0;
  const visible = useMemo(() => conversations.filter((conversation) => (
    !query || [displayTitle(conversation), conversation.summary, conversation.lastMessage]
      .some((value) => String(value ?? "").toLowerCase().includes(query))
  )), [conversations, query]);

  return (
    <aside
      className="conversation-pane"
      id="conversation-pane"
      ref={panelRef}
      tabIndex={onDrawerKeyDown ? -1 : undefined}
      aria-label="智枢会话"
      onKeyDown={onDrawerKeyDown}
    >
      <div className="conversation-toolbar">
        <div className="search-field">
          <Icon name="search" size={17} />
          <input
            type="search"
            aria-label="搜索智枢会话"
            placeholder="搜索会话"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
          {search && (
            <button className="search-clear" type="button" aria-label="清除搜索" onClick={() => setSearch("")}>
              <Icon name="x" size={14} />
            </button>
          )}
        </div>
        <button
          className="sidebar-round-button primary"
          type="button"
          aria-label="新建智枢任务"
          title="新建智枢任务"
          onClick={() => onCreate({ mode: "normal" })}
        >
          <Icon name="plus" size={18} />
        </button>
      </div>

      <div className="conversation-list" aria-live="polite">
        <div className="conversation-section-header">
          <Icon name="agent" size={14} />
          <span>智枢会话</span>
          <small>{visible.length}</small>
        </div>
        {!visible.length && (
          <div className="list-empty">
            <Icon name={hasConversations ? "search" : "agent"} size={24} />
            <strong>{hasConversations ? "没有找到相关会话" : "还没有会话"}</strong>
            <span>{hasConversations ? "换个关键词试试" : "点击右上角开始任务"}</span>
          </div>
        )}
        {visible.map((conversation) => {
          const active = conversationKey(conversation) === conversationKey(selected);
          const title = displayTitle(conversation);
          return (
            <div className={`conversation-item-row${active ? " active" : ""}`} key={conversationKey(conversation)}>
              <button
                className="conversation-item"
                type="button"
                aria-current={active ? "true" : undefined}
                onClick={() => onSelect(conversation)}
              >
                <span className="conversation-item-heading">
                  <strong>{title}</strong>
                  <time>{relativeDate(conversation.updatedAt)}</time>
                </span>
              </button>
              <button
                className="conversation-delete-button"
                type="button"
                aria-label={`删除“${title}”`}
                title="删除会话"
                onClick={() => void onDelete(conversation)}
              >
                <Icon name="trash" size={14} />
              </button>
            </div>
          );
        })}
      </div>

      <footer className="connection-footer">
        <span className={`connection-dot ${connectionStatus === "connecting" ? "" : connectionStatus}`} />
        <span>{STATUS_LABELS[connectionStatus]}</span>
      </footer>
    </aside>
  );
}
