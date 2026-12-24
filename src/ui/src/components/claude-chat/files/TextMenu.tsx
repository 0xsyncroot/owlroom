import { useState, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { isMacHotkeyPlatform } from "../../../hotkeys/platform";
import { ContextMenu, type ContextMenuItem } from "../../shared/ContextMenu";
import { Icon } from "../../ui";
import { pasteInto } from "./clipboardFiles";

/** The right-click menu of a text field, with the system's own keys. */
export function useTextMenu() {
  const { t } = useTranslation("common");
  const [at, setAt] = useState<{ x: number; y: number; field: HTMLTextAreaElement } | null>(null);

  const items = (field: HTMLTextAreaElement): ContextMenuItem[] => {
    const nothing = field.selectionStart === field.selectionEnd;
    const key = (letter: string) => (isMacHotkeyPlatform() ? `⌘${letter}` : `Ctrl+${letter}`);
    const run = (command: "cut" | "copy") => () => {
      field.focus();
      document.execCommand(command);
    };
    return [
      { label: t("cut"), icon: <Icon name="cut" />, shortcut: key("X"), disabled: nothing, onSelect: run("cut") },
      { label: t("copy"), icon: <Icon name="copy" />, shortcut: key("C"), disabled: nothing, onSelect: run("copy") },
      {
        label: t("terminal_paste"),
        icon: <Icon name="paste" />,
        shortcut: key("V"),
        onSelect: () => pasteInto(field),
      },
      { type: "separator" },
      {
        label: t("select_all"),
        icon: <Icon name="select-all" />,
        shortcut: key("A"),
        disabled: field.value === "",
        onSelect: () => {
          field.focus();
          field.select();
        },
      },
    ];
  };

  return {
    onContextMenu: (e: MouseEvent<HTMLTextAreaElement>) => {
      e.preventDefault();
      e.stopPropagation();
      const field = e.currentTarget;
      // By the menu key there is no pointer.
      const box = field.getBoundingClientRect();
      const byKey = e.clientX === 0 && e.clientY === 0;
      setAt({ x: byKey ? box.left + 12 : e.clientX, y: byKey ? box.top + 12 : e.clientY, field });
    },
    menu: at && <ContextMenu x={at.x} y={at.y} items={items(at.field)} onClose={() => setAt(null)} />,
  };
}
