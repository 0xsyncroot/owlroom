import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { SlashCommand } from "../../services/tauri";
import { Icon } from "../ui";
import styles from "./SlashCommandPicker.module.css";

interface SlashCommandPickerProps {
  /** In the order of `filterSlashCommands`. */
  commands: SlashCommand[];
  selectedIndex: number;
  onSelect: (command: SlashCommand) => void;
  onHover: (index: number) => void;
  /** What was typed after the "/". */
  query?: string;
  /** The command opens something in the terminal. */
  opensTerminal?: (command: SlashCommand) => boolean;
  placement?: "above" | "below";
  /** For `aria-controls`; an option is `<id>-<index>`. */
  id?: string;
}

type Group = "command" | "skill";

const groupOf = (command: SlashCommand): Group =>
  command.group ?? (command.source === "builtin" ? "command" : "skill");

/** The commands behind "/": one line each, with what the chosen one does
 *  beside the list, or below it where there is no room. */
export function SlashCommandPicker({
  commands,
  selectedIndex,
  onSelect,
  onHover,
  query = "",
  opensTerminal,
  placement = "above",
  id,
}: SlashCommandPickerProps) {
  const { t } = useTranslation("chat");
  const listRef = useRef<HTMLDivElement>(null);
  const aboutRef = useRef<HTMLDivElement>(null);
  // It keeps the height it had with more in it, so nothing jumps while typing.
  const [height, setHeight] = useState(0);
  useLayoutEffect(() => {
    const now = listRef.current?.offsetHeight ?? 0;
    if (now > height) setHeight(now);
  }, [commands, height]);

  /** Beside the chosen line, inside the height of the list. */
  const placeAbout = () => {
    const list = listRef.current;
    const about = aboutRef.current;
    const line = list?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (!list || !about || !line) return;
    const lowest = Math.max(0, list.offsetHeight - about.offsetHeight);
    about.style.setProperty(
      "--line",
      `${Math.min(Math.max(0, line.offsetTop - list.scrollTop), lowest)}px`,
    );
  };
  useLayoutEffect(() => {
    const line = listRef.current?.querySelector('[aria-selected="true"]');
    line?.scrollIntoView?.({ block: "nearest" });
    placeAbout();
  }, [selectedIndex, commands]);

  if (commands.length === 0) return null;
  const selected = commands[selectedIndex];
  const group = (which: Group, title: string) => {
    const lines = commands.flatMap((command, i) => (groupOf(command) === which ? [{ command, i }] : []));
    if (lines.length === 0) return null;
    return (
      <div role="group" aria-label={title} className={styles.group}>
        <div className={styles.title} aria-hidden>
          {title}
        </div>
        {lines.map(({ command, i }) => (
          <div
            key={command.name}
            id={id && `${id}-${i}`}
            role="option"
            aria-selected={i === selectedIndex}
            className={styles.item}
            onClick={() => onSelect(command)}
            // Only when the mouse moves: the list also scrolls under it.
            onMouseMove={() => i !== selectedIndex && onHover(i)}
          >
            <span className={styles.name}>{marked(command.name, query)}</span>
            {opensTerminal?.(command) && (
              <Icon name="terminal" size={14} className={styles.terminal} />
            )}
          </div>
        ))}
      </div>
    );
  };

  return (
    <div
      className={styles.picker}
      data-placement={placement}
      onMouseDown={(e) => e.preventDefault()}
    >
      <div className={styles.row}>
        <div
          ref={listRef}
          id={id}
          className={styles.list}
          style={{ minHeight: height || undefined }}
          role="listbox"
          aria-label={t("slash_menu")}
          onScroll={placeAbout}
        >
          {group("command", t("slash_group_commands"))}
          {group("skill", t("slash_group_skills"))}
        </div>
        <div
          ref={aboutRef}
          className={styles.about}
          data-empty={(!selected?.description && !selected?.argument_hint) || undefined}
        >
          {selected?.argument_hint && <code className={styles.hint}>{selected.argument_hint}</code>}
          {selected?.description && <span className={styles.what}>{selected.description}</span>}
        </div>
      </div>
    </div>
  );
}

function marked(name: string, query: string): ReactNode {
  const at = query ? name.toLowerCase().indexOf(query.toLowerCase()) : -1;
  if (at < 0) return name;
  return (
    <>
      {name.slice(0, at)}
      <strong>{name.slice(at, at + query.length)}</strong>
      {name.slice(at + query.length)}
    </>
  );
}

/** The commands with this text in their name, in the order they are shown:
 *  commands before skills, and in each those that begin with it first. */
export function filterSlashCommands(commands: SlashCommand[], query: string): SlashCommand[] {
  const q = query.toLowerCase();
  const rank = (cmd: SlashCommand) => {
    const names = [cmd.name, ...(cmd.aliases ?? [])].map((name) => name.toLowerCase());
    const begins = names.some((name) => name.startsWith(q));
    if (!begins && !names.some((name) => name.includes(q))) return null;
    return (groupOf(cmd) === "command" ? 0 : 2) + (begins ? 0 : 1);
  };
  return commands
    .flatMap((cmd) => {
      const at = rank(cmd);
      return at === null ? [] : [{ cmd, at }];
    })
    .sort((a, b) => a.at - b.at)
    .map(({ cmd }) => cmd);
}
