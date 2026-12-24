import { useLayoutEffect, useMemo, useRef, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { usePreventScrollBounce } from "../../hooks/usePreventScrollBounce";
import { useStickyScroll } from "../../hooks/useStickyScroll";
import { useAppStore } from "../../stores/useAppStore";
import type { ChatMessage } from "../../types";
import type { DownloadableAttachment } from "../../utils/attachmentDownload";
import { ChatSearchBar } from "../chat/ChatSearchBar";
import { MessagesWithTurns } from "../chat/MessagesWithTurns";
import { OverlayScrollbar } from "../chat/OverlayScrollbar";
import { ScrollContext } from "../chat/ScrollContext";
import { ScrollToBottomPill } from "../chat/ScrollToBottomPill";
import { useOlderMessagesPagination } from "../chat/useOlderMessagesPagination";
import chatStyles from "../chat/ChatPanel.module.css";
import { Button, LoadingLabel } from "../ui";
import styles from "./ClaudeSession.module.css";

export interface ClaudeHistoryProps {
  sessionId: string;
  workspaceId: string;
  onForkTurn?: (checkpointId: string) => void;
  onAttachmentContextMenu: (e: MouseEvent, attachment: DownloadableAttachment) => void;
  onAttachmentClick: (e: MouseEvent, attachment: DownloadableAttachment) => void;
}

const NO_MESSAGES: ChatMessage[] = [];

/** The messages a session had before it became a terminal, read only. */
export function ClaudeHistory({
  sessionId,
  workspaceId,
  onForkTurn,
  onAttachmentContextMenu,
  onAttachmentClick,
  onBack,
}: ClaudeHistoryProps & { onBack: () => void }) {
  const { t } = useTranslation("chat");
  const scrollerRef = useRef<HTMLDivElement>(null);
  const promptsRef = useRef<Record<string, string[]>>({});
  const messages = useAppStore((s) => s.chatMessages[sessionId]) ?? NO_MESSAGES;
  const pagination = useAppStore((s) => s.chatPagination[sessionId]);
  const toolDisplayMode = useAppStore((s) => s.toolDisplayMode);
  const search = useAppStore((s) => s.chatSearch[workspaceId]);
  const isLoadingMore = pagination?.isLoadingMore ?? false;

  const {
    isAtBottom,
    scrollToBottom,
    handleContentChanged,
    markUserScrollIntent,
    suppressNextAutoScrollRef,
  } = useStickyScroll(scrollerRef);
  usePreventScrollBounce(scrollerRef);
  useOlderMessagesPagination({
    activeSessionId: sessionId,
    hasMore: pagination?.hasMore ?? false,
    historyRef: promptsRef,
    isLoadingMore,
    messagesContainerRef: scrollerRef,
    oldestMessageId: pagination?.oldestMessageId ?? null,
  });
  const scrollContext = useMemo(
    () => ({ handleContentChanged, suppressNextAutoScrollRef }),
    [handleContentChanged, suppressNextAutoScrollRef],
  );

  // Open at the latest message, as the chat did.
  useLayoutEffect(() => {
    const scroller = scrollerRef.current;
    if (scroller) scroller.scrollTop = scroller.scrollHeight;
  }, []);

  return (
    <div className={styles.history}>
      <div className={styles.historyNote}>
        {t("claude_history_note")}
        <Button size="sm" onClick={onBack}>
          {t("claude_back_to_session")}
        </Button>
      </div>
      <div className={chatStyles.messagesWrapper}>
        <ChatSearchBar workspaceId={workspaceId} scopeRef={scrollerRef} />
        <ScrollContext.Provider value={scrollContext}>
          <OverlayScrollbar targetRef={scrollerRef} onUserScrollIntent={markUserScrollIntent} />
          <div className={chatStyles.messages} ref={scrollerRef} tabIndex={0}>
            {isLoadingMore && (
              <div className={chatStyles.loadingOlder}>
                <LoadingLabel label={t("loading_older_messages")} />
              </div>
            )}
            <MessagesWithTurns
              messages={messages}
              workspaceId={workspaceId}
              sessionId={sessionId}
              isRunning={false}
              onForkTurn={onForkTurn}
              onAttachmentContextMenu={onAttachmentContextMenu}
              onAttachmentClick={onAttachmentClick}
              searchQuery={search?.open ? search.query : ""}
              globalOffset={(pagination?.totalCount ?? messages.length) - messages.length}
              toolDisplayMode={toolDisplayMode}
              liveTaskProgressNode={null}
              streamingThinkingNode={null}
              streamingMessageNode={null}
            />
          </div>
        </ScrollContext.Provider>
      </div>
      <ScrollToBottomPill visible={!isAtBottom} onClick={scrollToBottom} />
    </div>
  );
}
