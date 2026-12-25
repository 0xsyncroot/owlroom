import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { SessionTabs } from "../chat/SessionTabs";
import { ResizeHandle } from "../layout/ResizeHandle";
import side from "../layout/SidePane.module.css";
import { SIDE_PANE_MIN_WIDTH } from "../layout/sidePaneLayout";
import { useSidePane } from "../layout/useSidePane";
import { IconButton } from "../shared/IconButton";
import { Button, Icon } from "../ui";
import { ChangesView } from "../diff/ChangesView";
import { FileViewer } from "./FileViewer";
import styles from "./FilePane.module.css";

/** The open files and what git says has changed, beside the chat or over it. */
export function FilePane({ workspaceId }: { workspaceId: string }) {
  const { t } = useTranslation("chat");
  const width = useAppStore((s) => s.filePaneWidth);
  const setWidth = useAppStore((s) => s.setFilePaneWidth);
  const cover = useAppStore((s) => s.filePaneFull);
  const setCover = useAppStore((s) => s.setFilePaneFull);
  const clearFile = useAppStore((s) => s.clearActiveFileTab);
  const showsFile = useAppStore((s) => s.activeFileTabByWorkspace[workspaceId] != null);
  const hide = () => {
    clearFile(workspaceId);
    useAppStore.getState().setDiffSelectedFile(null);
  };
  const sidebarVisible = useAppStore((s) => s.sidebarVisible);
  const sessionId = useAppStore((s) => s.selectedSessionIdByWorkspaceId[workspaceId] ?? null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const { wrapperRef, layout, style, fits } = useSidePane(width, cover);
  const full = layout.mode === "full";

  // Who picks another session wants to see it.
  const shown = useRef(sessionId);
  useEffect(() => {
    if (shown.current !== sessionId) setCover(false);
    shown.current = sessionId;
  }, [sessionId, setCover]);
  // The next file opens beside the chat again.
  useEffect(() => () => setCover(false), [setCover]);

  return (
    <div
      ref={wrapperRef}
      className={`${side.wrapper} ${full ? side.full : ""}`}
      style={style}
      data-layout={layout.mode}
    >
      {layout.mode === "side" && (
        <ResizeHandle
          direction="horizontal"
          targetRef={wrapperRef}
          cssVar="--side-pane-w"
          min={SIDE_PANE_MIN_WIDTH}
          max={layout.max}
          invert
          onResizeEnd={setWidth}
        />
      )}
      <section className={side.pane} data-testid="file-pane" aria-label={t("file_pane")}>
        <header
          className={`${styles.header} ${full && !sidebarVisible ? side.clearTitleBar : ""}`}
          data-tauri-drag-region
        >
          <div className={styles.tabs}>
            <SessionTabs
              workspaceId={workspaceId}
              show="files"
              renaming={renaming}
              onRenaming={setRenaming}
            />
          </div>
          <div className={styles.actions}>
            {full ? (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => (fits ? setCover(false) : hide())}
              >
                <Icon name="shrink" size={14} />
                {t("file_show_session")}
              </Button>
            ) : (
              <>
                <IconButton onClick={() => setCover(true)} tooltip={t("file_expand")}>
                  <Icon name="expand" size={14} />
                </IconButton>
                <IconButton onClick={hide} tooltip={t("file_hide")}>
                  <Icon name="close" size={14} />
                </IconButton>
              </>
            )}
          </div>
        </header>
        {showsFile ? (
          <FileViewer onRename={setRenaming} />
        ) : (
          <ChangesView workspaceId={workspaceId} />
        )}
      </section>
    </div>
  );
}
