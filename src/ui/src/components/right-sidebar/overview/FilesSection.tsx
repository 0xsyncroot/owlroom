import { useState } from "react";
import { useTranslation } from "react-i18next";
import { openInEditor } from "../../../services/tauri";
import { useAppStore } from "../../../stores/useAppStore";
import type { Workspace } from "../../../types";
import type { ClaudeOverviewFile } from "../../../types/claudeOverview";
import { joinWorktreePath } from "../../file-viewer/editor-menubar/useEditorActions";
import { fileGlyphFor } from "../../files/fileGlyph";
import { ContextMenu } from "../../shared/ContextMenu";
import { Icon } from "../../ui";
import { insideProject } from "./overviewModel";
import { OverviewRow, OverviewSection, PathText, useFew } from "./OverviewParts";

interface FileMenu {
  x: number;
  y: number;
  path: string;
  /** As the tabs name it. Null outside the project. */
  inside: string | null;
}

/** What Claude wrote or changed in this session, newest first. */
export function FilesSection({
  workspace,
  files,
}: {
  workspace: Workspace;
  files: readonly ClaudeOverviewFile[];
}) {
  const { t } = useTranslation(["panel", "common"]);
  const { shown, more } = useFew(files);
  const [menu, setMenu] = useState<FileMenu | null>(null);
  if (files.length === 0) return null;
  const root = workspace.worktree_path;
  const local = !workspace.remote_connection_id;
  const openTab = (path: string) => useAppStore.getState().openFileTab(workspace.id, path);
  const tell = (error: unknown) => {
    console.error("[overview] file action", error);
    useAppStore.getState().addToast(t("panel:file_failed"));
  };
  const openEditor = (file: FileMenu) =>
    openInEditor(file.inside !== null && root ? joinWorktreePath(root, file.inside) : file.path);
  return (
    <OverviewSection title={t("panel:files")}>
      {shown.map(({ path }) => {
        const inside = insideProject(path, root);
        return (
          <OverviewRow
            key={path}
            icon={<Icon name={fileGlyphFor(path)} size={16} />}
            title={path}
            onClick={inside === null ? undefined : () => openTab(inside)}
            onContextMenu={(e) => {
              e.preventDefault();
              setMenu({ x: e.clientX, y: e.clientY, path, inside });
            }}
          >
            <PathText path={inside ?? path} />
          </OverviewRow>
        );
      })}
      {more}
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          onClose={() => setMenu(null)}
          items={[
            {
              label: t("panel:file_open"),
              disabled: menu.inside === null,
              onSelect: () => {
                if (menu.inside !== null) openTab(menu.inside);
              },
            },
            {
              label: t("panel:file_open_editor"),
              disabled: !local,
              onSelect: () => openEditor(menu).catch(tell),
            },
            {
              label: t("panel:file_copy_path"),
              onSelect: () => navigator.clipboard.writeText(menu.path).catch(tell),
            },
          ]}
        />
      )}
    </OverviewSection>
  );
}
