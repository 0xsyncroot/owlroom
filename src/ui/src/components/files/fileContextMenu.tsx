import { Icon } from "../ui";
import i18n from "../../i18n";
import type { ContextMenuItem } from "../shared/ContextMenu";

export interface FileContextTarget {
  path: string;
  isDirectory: boolean;
  exists: boolean;
}

export interface FileContextMenuCallbacks {
  newFile?: () => void;
  newFileShortcut?: string;
  /** Beside the chat, or a folder in the file manager. Left out where the
   *  file is open already. */
  open?: () => void | Promise<void>;
  /** In the program that this computer has for such files. For a file of
   *  another machine that is the browser. */
  openInDefaultApp: () => void | Promise<void>;
  reveal: () => void | Promise<void>;
  copyPath: () => void | Promise<void>;
  copyRelativePath: () => void | Promise<void>;
  rename: () => void;
  delete: () => void;
}

export function displayNameForPath(path: string): string {
  const stripped = path.replace(/\/+$/g, "");
  return stripped.split("/").pop() || stripped || path;
}

export function validatePathName(name: string): string | null {
  const trimmed = name.trim();
  if (!trimmed) return i18n.t("modals:files_name_required");
  if (trimmed === "." || trimmed === "..") return i18n.t("modals:files_name_reserved");
  if (trimmed.includes("\0")) return i18n.t("modals:files_name_null_bytes");
  if (trimmed.includes("/") || trimmed.includes("\\")) {
    return i18n.t("modals:files_name_separators");
  }
  return null;
}

export function buildFileContextMenuItems(
  target: FileContextTarget,
  callbacks: FileContextMenuCallbacks,
  lookOnly = false,
): ContextMenuItem[] {
  const missing = !target.exists;
  const open: ContextMenuItem[] = callbacks.open
    ? [
        {
          label: target.isDirectory
            ? i18n.t("modals:files_menu_open_folder")
            : i18n.t("modals:files_menu_open"),
          icon: <Icon name={target.isDirectory ? "open-external" : "file"} size={16} />,
          onSelect: callbacks.open,
          disabled: missing,
        },
      ]
    : [];
  const openInDefaultApp: ContextMenuItem[] = target.isDirectory
    ? []
    : [
        {
          label: i18n.t(
            lookOnly ? "modals:files_menu_open_browser" : "modals:files_menu_open_default",
          ),
          icon: <Icon name="open-external" size={16} />,
          onSelect: callbacks.openInDefaultApp,
          disabled: missing,
        },
      ];
  const copyRelativePath: ContextMenuItem = {
    label: i18n.t("modals:files_menu_copy_relative_path"),
    icon: <Icon name="copy" size={16} />,
    onSelect: callbacks.copyRelativePath,
  };
  // A folder of another machine doesn't open in this one's file manager.
  if (lookOnly) {
    return target.isDirectory
      ? [copyRelativePath]
      : [...open, ...openInDefaultApp, copyRelativePath];
  }
  return [
    ...(callbacks.newFile
      ? [
          {
            label: i18n.t("modals:files_menu_new_file"),
            icon: <Icon name="file-new" size={16} />,
            shortcut: callbacks.newFileShortcut,
            onSelect: callbacks.newFile,
            closeOnSelect: false,
          } satisfies ContextMenuItem,
          { type: "separator" } satisfies ContextMenuItem,
        ]
      : []),
    ...open,
    ...openInDefaultApp,
    {
      label: i18n.t("modals:files_menu_reveal"),
      icon: <Icon name="folder-open" size={16} />,
      onSelect: callbacks.reveal,
      disabled: missing,
    },
    { type: "separator" },
    {
      label: i18n.t("modals:files_menu_copy_path"),
      icon: <Icon name="copy" size={16} />,
      onSelect: callbacks.copyPath,
      disabled: missing,
    },
    copyRelativePath,
    { type: "separator" },
    {
      label: i18n.t("modals:files_menu_rename"),
      icon: <Icon name="file-edit" size={16} />,
      onSelect: callbacks.rename,
      disabled: missing,
      closeOnSelect: false,
    },
    {
      label: i18n.t("modals:files_menu_delete"),
      icon: <Icon name="delete" size={16} />,
      onSelect: callbacks.delete,
      disabled: missing,
      variant: "danger",
      closeOnSelect: false,
    },
  ];
}
