import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { save } from "@tauri-apps/plugin-dialog";
import {
  exportDocumentHtml,
  getDocumentExportFileName,
  openDocumentInBrowser,
  setDocumentArchived,
  setDocumentPinned,
} from "../../../services/tauri/documents";
import { useAppStore } from "../../../stores/useAppStore";
import {
  selectVisibleDocumentPane,
  type DocumentPaneState,
} from "../../../stores/slices/uiSlice";
import { ResizeHandle } from "../../layout/ResizeHandle";
import { SIDE_PANE_MIN_WIDTH } from "../../layout/sidePaneLayout";
import { useSidePane } from "../../layout/useSidePane";
import { DocumentFrame, type DocumentChoice, type DocumentSelection } from "../DocumentFrame";
import { LoadingLabel } from "../../ui";
import { DocumentMetaRow } from "./DocumentMetaRow";
import { DocumentPaneHeader } from "./DocumentPaneHeader";
import { useAcceptDocument } from "./useAcceptDocument";
import { DocumentSourceView } from "./DocumentSourceView";
import { useDocumentPaneData } from "./useDocumentPaneData";
import { focusChatPrompt } from "../../../utils/focusTargets";
import side from "../../layout/SidePane.module.css";
import styles from "./DocumentPane.module.css";

/** What a selection overlay (issue #1097, "Ask about this") gets. */
export interface DocumentSelectionSlotProps {
  /** The latest non-empty selection the frame reported. Untrusted text. */
  selection: DocumentSelection;
  /** The document and version on screen, to check the selection against. */
  shown: { documentId: string; version: number | null; title: string | null };
  /** Hide the overlay until the document reports a new selection. */
  dismiss: () => void;
}

export interface DocumentPaneProps {
  /** The pane state from `uiSlice` (`documentPane`). */
  pane: DocumentPaneState;
  /** Every selection the frame reports, `""` included (cleared). The quote
   *  is written by the document: treat it as untrusted. */
  onSelection?: (selection: DocumentSelection) => void;
  /** A bar pinned to the bottom of the document body while a selection is
   *  active. The frame reports no position for a selection, so this is not
   *  anchored to the selected text. */
  renderSelectionActions?: (props: DocumentSelectionSlotProps) => ReactNode;
  /** Choose clicked in one of the document's choice blocks (untrusted
   *  fields; see `DocumentChoice`). Without it Choose does nothing here. */
  onChoice?: (choice: DocumentChoice) => void;
}

/**
 * The document pane beside the chat (`AppLayout`'s slot). Shown only in the
 * workspace it was opened in (`selectVisibleDocumentPane`).
 */
export function DocumentPane(props: DocumentPaneProps) {
  const visible = useAppStore(selectVisibleDocumentPane);
  const workspaceId = useAppStore((s) => s.documentPaneWorkspaceId);
  if (visible === null) return null;
  // Keyed: another document is a new view, so a record never pairs with the wrong id.
  return (
    <DocumentPaneView
      key={visible.documentId}
      {...props}
      pane={visible}
      workspaceId={workspaceId}
    />
  );
}

/** The pane last hidden by a workspace switch (not closed). Showing it again
 *  on return does not move focus. */
let hiddenPane: DocumentPaneState | null = null;

function DocumentPaneView({
  pane,
  workspaceId,
  onSelection,
  renderSelectionActions,
  onChoice,
}: DocumentPaneProps & { workspaceId: string | null }) {
  const { t } = useTranslation("documents");
  const { documentId, compareTo } = pane;
  const openDocumentPane = useAppStore((s) => s.openDocumentPane);
  const closeDocumentPane = useAppStore((s) => s.closeDocumentPane);
  const openDocumentInLibrary = useAppStore((s) => s.openDocumentInLibrary);
  const openDocuments = useAppStore((s) => s.openDocuments);
  const addToast = useAppStore((s) => s.addToast);
  const desiredWidth = useAppStore((s) => s.documentPaneWidth);
  const setDocumentPaneWidth = useAppStore((s) => s.setDocumentPaneWidth);
  const sidebarVisible = useAppStore((s) => s.sidebarVisible);

  const { record, latest, shown, error, reload } = useDocumentPaneData(pane, workspaceId);
  const { accept, accepting } = useAcceptDocument(documentId, shown, reload);
  const [sourceOpen, setSourceOpen] = useState(false);
  const [selection, setSelection] = useState<DocumentSelection | null>(null);
  const titleId = useId();

  const sectionRef = useRef<HTMLElement>(null);
  const openerRef = useRef<HTMLElement | null>(null);

  const { wrapperRef, layout, style } = useSidePane(desiredWidth);

  // Focus moves into the pane when it opens or shows another document; the
  // element that had focus before is where closing returns it.
  // Coming back to the workspace shows the pane again without taking focus.
  const paneRef = useRef(pane);
  const shownRef = useRef(shown);
  useEffect(() => {
    paneRef.current = pane;
    shownRef.current = shown;
  });
  useEffect(() => {
    const restored = hiddenPane !== null && hiddenPane === paneRef.current;
    hiddenPane = null;
    if (restored) return;
    const active = document.activeElement;
    if (active instanceof HTMLElement && !wrapperRef.current?.contains(active)) {
      openerRef.current = active;
    }
    sectionRef.current?.focus();
  }, [documentId, wrapperRef]);
  useEffect(
    () => () => {
      // Unmounted while the store still holds this pane: hidden, not closed.
      // A following pane is pinned to what it showed, so events missed while
      // hidden come back as the "newer version" control, not a silent jump.
      const current = useAppStore.getState().documentPane;
      if (current === null || current !== paneRef.current) return;
      if (current.version === null && shownRef.current !== null) {
        const pinned = { ...current, version: shownRef.current };
        useAppStore.setState({ documentPane: pinned });
        hiddenPane = pinned;
      } else {
        hiddenPane = current;
      }
    },
    [],
  );

  // Another document opens in the rendered view.
  useEffect(() => {
    setSourceOpen(false);
  }, [documentId]);

  // A selection belongs to one frame; the frame does not report a cleared
  // selection when it is replaced.
  useEffect(() => {
    setSelection(null);
  }, [documentId, shown, sourceOpen]);

  const close = useCallback(() => {
    wrapperRef.current?.previousElementSibling?.removeAttribute("inert");
    closeDocumentPane();
    // Back to the trigger; if it is gone (opened from the library, or shown
    // again after a workspace switch), to the chat composer.
    const opener = openerRef.current;
    if (opener?.isConnected && opener !== document.body) {
      opener.focus();
      if (document.activeElement === opener) return;
    }
    focusChatPrompt();
  }, [closeDocumentPane, wrapperRef]);

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    e.preventDefault();
    e.stopPropagation();
    close();
  };

  const handleSelection = useCallback(
    (next: DocumentSelection) => {
      setSelection(next.quote === "" ? null : next);
      onSelection?.(next);
    },
    [onSelection],
  );

  type FailureKey =
    | "pane.export_failed"
    | "pane.open_in_browser_failed"
    | "pane.update_failed";
  const fail = (key: FailureKey) => (err: unknown) => {
    console.warn(key, err);
    addToast(t(key));
  };

  const exportHtml = async () => {
    if (shown === null) return;
    try {
      const fileName = await getDocumentExportFileName(documentId, shown);
      const path = await save({
        defaultPath: fileName,
        filters: [{ name: "HTML", extensions: ["html"] }],
      });
      if (!path) return;
      await exportDocumentHtml(documentId, shown, path);
    } catch (err) {
      fail("pane.export_failed")(err);
    }
  };

  let body: ReactNode;
  if (shown === null) {
    body = error ? (
      <div className={styles.status} role="alert">
        {t("pane.load_error")}
      </div>
    ) : (
      <div className={styles.status}>
        <LoadingLabel />
      </div>
    );
  } else if (sourceOpen) {
    body = <DocumentSourceView documentId={documentId} version={shown} />;
  } else {
    body = (
      // Fill mode: the frame fills the pane body and the document scrolls
      // inside it. Height messages are not used here: a document's reported
      // height is never below the frame's own, so sizing from it only grows.
      <DocumentFrame
        documentId={documentId}
        version={shown}
        title={record?.title ?? t("pane_title")}
        className={styles.frame}
        onSelection={handleSelection}
        onChoice={onChoice}
      />
    );
  }

  return (
    <div
      ref={wrapperRef}
      className={`${side.wrapper} ${layout.mode === "full" ? side.full : ""}`}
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
          onResizeEnd={setDocumentPaneWidth}
        />
      )}
      <section
        ref={sectionRef}
        className={`${side.pane} ${styles.region}`}
        data-testid="document-pane"
        aria-labelledby={titleId}
        tabIndex={-1}
        onKeyDown={onKeyDown}
      >
        <DocumentPaneHeader
          documentId={documentId}
          record={record}
          shown={shown}
          latest={latest}
          full={layout.mode === "full"}
          clearTitleBar={layout.mode === "full" && !sidebarVisible}
          sourceOpen={sourceOpen}
          titleId={titleId}
          onSelectVersion={(n) => openDocumentPane(documentId, n === latest ? null : n, compareTo)}
          onShowLatest={() => openDocumentPane(documentId, null, compareTo)}
          onHistory={() => {
            openDocumentInLibrary(documentId, shown);
            openDocuments();
          }}
          onToggleSource={() => setSourceOpen((open) => !open)}
          onOpenInBrowser={() => {
            if (shown === null) return;
            openDocumentInBrowser(documentId, shown).catch(fail("pane.open_in_browser_failed"));
          }}
          onExport={() => void exportHtml()}
          onTogglePinned={() => {
            if (!record) return;
            setDocumentPinned(documentId, !record.pinned).then(reload, fail("pane.update_failed"));
          }}
          onToggleArchived={() => {
            if (!record) return;
            setDocumentArchived(documentId, !record.archived).then(
              reload,
              fail("pane.update_failed"),
            );
          }}
          onClose={close}
          onAccept={accept}
          accepting={accepting}
        />
        {record && <DocumentMetaRow record={record} />}
        <div className={styles.body}>
          {body}
          {selection !== null && renderSelectionActions && (
            <div className={styles.selectionSlot} data-testid="document-pane-selection-slot">
              {renderSelectionActions({
                selection,
                shown: { documentId, version: shown, title: record?.title ?? null },
                dismiss: () => setSelection(null),
              })}
            </div>
          )}
        </div>
      </section>
    </div>
  );
}
