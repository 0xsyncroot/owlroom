import { useState, type MouseEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { useAppStore } from "../../stores/useAppStore";
import type { ClaudeChatEntry } from "../../types/claudeChat";
import { useSessionAgent } from "../claude-session/sessionAgent";
import { useClaudeCommand } from "../right-sidebar/overview/useClaudeCommand";
import { forkSession } from "../sessions/sessionActions";
import { ContextMenu, type ContextMenuItem } from "../shared/ContextMenu";
import { Icon } from "../ui";
import { asQuote, messageAt, type MessageAt } from "./messageText";
import { namesOf, type Person } from "./People";
import { forPeople } from "./teamTags";
import { groupTurns } from "./turns";

interface Shown extends MessageAt {
  x: number;
  y: number;
  /** As it was written. */
  source: string;
}

/** The menu of every message in a conversation: by right click, by the menu
 *  key, and by the "…" of a message. */
export function useMessageMenu(
  sessionId: string,
  workspaceId: string,
  entries: ClaudeChatEntry[],
  people: readonly Person[],
  /** Not on a paired machine: a fork belongs to who runs Claude. */
  canFork: boolean,
): { onContextMenu: (e: MouseEvent<HTMLElement>) => void; menu: ReactNode } {
  const { t } = useTranslation(["chat", "common"]);
  const [shown, setShown] = useState<Shown | null>(null);
  const { off, run } = useClaudeCommand(workspaceId, sessionId);
  const canRewind = useSessionAgent(sessionId) === "claude";

  const onContextMenu = (e: MouseEvent<HTMLElement>) => {
    // A picture has its own.
    if (e.defaultPrevented) return;
    const at = messageAt(e.target);
    const turn = at && groupTurns(entries).find(({ id }) => id === at.turnId);
    if (!turn) return;
    const written = at.byPerson
      ? (turn.prompt?.text ?? "")
      : turn.blocks.flatMap((b) => (b.type === "text" ? [b.entry.text] : [])).join("\n\n");
    const source = forPeople(written, namesOf(people));
    if (!source && !at.selected && !at.byPerson) return;
    e.preventDefault();
    const box = (e.target as Element).getBoundingClientRect();
    // By the menu key there is no pointer.
    const byKey = e.clientX === 0 && e.clientY === 0;
    setShown({
      ...at,
      source,
      x: byKey ? box.left : e.clientX,
      y: byKey ? box.bottom : e.clientY,
    });
  };

  const copy = (text: string) => () => writeText(text);
  const items = ({ byPerson, said, selected, source }: Shown): ContextMenuItem[] => [
    ...(selected
      ? [{ label: t("common:copy"), icon: <Icon name="copy" />, onSelect: copy(selected) }]
      : []),
    ...(source
      ? [
          {
            label: t("message_copy"),
            icon: <Icon name="copy" />,
            onSelect: copy(byPerson ? source : said || source),
          },
          // A person's message is plain text either way.
          ...(byPerson
            ? []
            : [
                {
                  label: t("message_copy_markdown"),
                  icon: <Icon name="file-text" />,
                  onSelect: copy(source),
                },
              ]),
        ]
      : []),
    ...(selected || source
      ? [
          { type: "separator" as const },
          {
            label: t("message_quote"),
            icon: <Icon name="quote" />,
            onSelect: () =>
              useAppStore.getState().setChatInputAppend(asQuote(selected || source)),
          },
        ]
      : []),
    ...(((byPerson && canRewind) || canFork) && (source || selected) ? [{ type: "separator" as const }] : []),
    ...(byPerson && canRewind
      ? [
          {
            label: t("message_rewind"),
            description: off ?? t("message_rewind_how"),
            icon: <Icon name="undo" />,
            disabled: off !== null,
            onSelect: () => run("/rewind"),
          },
        ]
      : []),
    ...(canFork
      ? [
          {
            label: t("message_fork"),
            description: t("message_fork_how"),
            icon: <Icon name="fork" />,
            onSelect: () => void forkSession(workspaceId, sessionId),
          },
        ]
      : []),
  ];

  return {
    onContextMenu,
    menu: shown && (
      <ContextMenu
        x={shown.x}
        y={shown.y}
        label={t("message_menu")}
        items={items(shown)}
        onClose={() => setShown(null)}
      />
    ),
  };
}

/** "…" of a message: its menu, below the button. */
export function MessageMore({ className }: { className?: string }) {
  const { t } = useTranslation("chat");
  return (
    <button
      type="button"
      className={className}
      aria-label={t("message_menu")}
      title={t("message_menu")}
      aria-haspopup="menu"
      onClick={(e) => {
        const box = e.currentTarget.getBoundingClientRect();
        e.currentTarget.dispatchEvent(
          new window.MouseEvent("contextmenu", {
            bubbles: true,
            cancelable: true,
            clientX: box.left,
            clientY: box.bottom + 2,
          }),
        );
      }}
    >
      <Icon name="more" size={14} />
    </button>
  );
}
