import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { save } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openRemoteFileInBrowser, readWorkspaceFileBytes } from "../../services/tauri";
import { useAppStore } from "../../stores/useAppStore";
import type { FileBufferState, FileViewerPreviewMode } from "../../stores/slices/fileTreeSlice";
import { tooltipWithHotkey } from "../../hotkeys/display";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import { downloadAttachment } from "../../utils/attachmentDownload";
import { FilePathContextMenu } from "../files/FilePathContextMenu";
import { IconButton } from "../shared/IconButton";
import { SegmentedControl } from "../shared/SegmentedControl";
import { Icon } from "../ui";
import styles from "./FileBar.module.css";

interface FileBarProps {
  workspaceId: string;
  path: string;
  buffer: FileBufferState | undefined;
  dirty: boolean;
  badge?: ReactNode;
  /** Outside of the project: there is nothing to save or to rename. */
  isAgentFile: boolean;
  /** Null for what has only one way to be shown. */
  mode: FileViewerPreviewMode | null;
  onMode: (mode: FileViewerPreviewMode) => void;
  /** For a web page that is shown. */
  onReload?: () => void;
  onSave?: () => void;
  saving: boolean;
  /** It is on another machine. */
  isRemote?: boolean;
  onRename?: (path: string) => void;
}

/** Where the open file is, and what can be done with it. */
export function FileBar(props: FileBarProps) {
  const { workspaceId, path, buffer, dirty, isAgentFile, mode, saving } = props;
  const { t } = useTranslation(["chat", "modals", "common"]);
  const keybindings = useAppStore((s) => s.keybindings);
  const addToast = useAppStore((s) => s.addToast);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const slash = path.lastIndexOf("/") + 1;
  const name = path.slice(slash);
  const isText = !!buffer?.loaded && !buffer.loadError && !buffer.isBinary && !buffer.imageBytesB64;

  const withKey = (text: string) =>
    tooltipWithHotkey(
      text,
      "file-viewer.toggle-markdown-preview",
      keybindings,
      isMacHotkeyPlatform(),
    );

  const copy = () =>
    writeText(buffer?.buffer ?? "").then(
      () => addToast(t("modals:editor_toast_copied_contents")),
      (error) => addToast(t("modals:editor_toast_copy_failed", { error: String(error) })),
    );

  const download = async () => {
    try {
      const file = await readWorkspaceFileBytes(workspaceId, path);
      if (file.truncated) throw new Error(t("file_too_large"));
      const saved = await downloadAttachment(
        { filename: name, media_type: "", data_base64: file.bytes_b64 },
        { save },
      );
      if (saved) addToast(t("file_save_success"));
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      addToast(t("file_save_failed", { error: reason }));
    }
  };

  return (
    <div className={styles.bar}>
      <span className={styles.path} title={path}>
        <span className={styles.folder}>{path.slice(0, slash)}</span>
        <span className={styles.name}>{name}</span>
      </span>
      {dirty && <span className={styles.dirty} role="img" aria-label={t("file_dirty_aria")} />}
      {props.badge}
      <div className={styles.actions}>
        {mode && (
          <SegmentedControl
            ariaLabel={t("file_view_mode_aria")}
            value={mode}
            onChange={props.onMode}
            options={[
              {
                value: "preview",
                icon: <Icon name="eye" size={14} />,
                tooltip: withKey(t("file_tooltip_markdown_preview")),
              },
              {
                value: "source",
                icon: <Icon name="code" size={14} />,
                tooltip: withKey(t("file_tooltip_source")),
              },
            ]}
          />
        )}
        {props.onReload && (
          <IconButton onClick={props.onReload} tooltip={t("file_reload")}>
            <Icon name="refresh" size={14} />
          </IconButton>
        )}
        {props.onSave && (
          <IconButton onClick={props.onSave} tooltip={t("file_tooltip_save")} disabled={saving}>
            <Icon name="save" size={14} />
          </IconButton>
        )}
        {props.isRemote && !isAgentFile && (
          <IconButton
            onClick={() =>
              openRemoteFileInBrowser(workspaceId, path).catch((error) => addToast(String(error)))
            }
            tooltip={t("modals:files_menu_open_browser")}
          >
            <Icon name="open-external" size={14} />
          </IconButton>
        )}
        {!isAgentFile && (
          <IconButton onClick={() => void download()} tooltip={t("file_download")}>
            <Icon name="download" size={14} />
          </IconButton>
        )}
        {isText && (
          <IconButton onClick={() => void copy()} tooltip={t("file_copy")}>
            <Icon name="copy" size={14} />
          </IconButton>
        )}
        {!isAgentFile && props.onRename && (
          <IconButton
            tooltip={t("common:more")}
            aria-haspopup="menu"
            onClick={(event) => {
              const button = event.currentTarget.getBoundingClientRect();
              setMenu({ x: button.left, y: button.bottom + 4 });
            }}
          >
            <Icon name="more" size={14} />
          </IconButton>
        )}
      </div>
      {menu && (
        <FilePathContextMenu
          workspaceId={workspaceId}
          target={{ path, isDirectory: false, exists: true }}
          x={menu.x}
          y={menu.y}
          isOpen
          onRenameRequest={(target) => props.onRename?.(target.path)}
          onClose={() => setMenu(null)}
        />
      )}
    </div>
  );
}
