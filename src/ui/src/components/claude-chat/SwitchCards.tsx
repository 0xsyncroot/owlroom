import { useEffect, useId, useRef } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { dateFormat } from "../../utils/intlFormats";
import { subagentModelLabel } from "../../utils/subagentModel";
import { useClaudeOverview } from "../right-sidebar/overview/useClaudeOverview";
import { formatTime } from "../scheduler/calendarFormat";
import { agentName, useSessionAgent } from "../claude-session/sessionAgent";
import { switchAgent } from "../claude-session/switchAgent";
import { Surface } from "../ui";
import type { DockCard } from "./dockCards";
import { DockActions, DockNote } from "./DockNote";
import styles from "./DockNote.module.css";

const WEEK_DAYS = 7;

/** "Resets at 7:00 PM", or on which day. */
export function resetsText(t: TFunction<"chat">, untilMs: number | null, now: number, lang: string): string | null {
  if (untilMs === null) return null;
  const time = formatTime(untilMs, lang);
  const day = new Date(untilMs).setHours(0, 0, 0, 0);
  const days = Math.round((day - new Date(now).setHours(0, 0, 0, 0)) / 86_400_000);
  if (days <= 0) return t("agent_resets_at", { time });
  // The same weekday a week later would read as the wrong one.
  const name = days < WEEK_DAYS ? { weekday: "long" as const } : { day: "numeric" as const, month: "long" as const };
  return t("agent_resets_on", { day: dateFormat(lang, name).format(untilMs), time });
}

interface SwitchCardProps {
  sessionId: string;
  card: Extract<DockCard, { kind: "confirm" | "limit" | "back" }>;
  asks: boolean;
  working: boolean;
  onScreen: boolean;
  /** A choice was made: the keyboard goes back to the message box. */
  onDone: () => void;
}

/** Offers another agent for the session, or asks before one takes over. */
export function SwitchCard({ card, onDone, ...props }: SwitchCardProps) {
  const { t, i18n } = useTranslation("chat");
  const { sessionId } = props;
  const agent = agentName(useSessionAgent(sessionId));
  const close = (key: string) => () => {
    useAppStore.getState().closeSessionCard(sessionId, key);
    onDone();
  };
  switch (card.kind) {
    case "confirm":
      return <ConfirmSwitch asked={card.asked} agent={agent} onDone={onDone} {...props} />;
    case "limit": {
      const model = card.model && subagentModelLabel(card.model);
      const detail = [
        resetsText(t, card.untilMs, Date.now(), i18n.language),
        model && t("agent_limit_model_hint"),
      ].filter(Boolean);
      return (
        <DockNote
          title={model ? t("agent_limit_model_title", { model }) : t("agent_limit_title", { agent })}
          detail={detail.join(" · ") || null}
          actions={card.others.map((other, i) => ({
            label: t("agent_use", { agent: agentName(other) }),
            primary: i === 0,
            onClick: () => {
              void switchAgent(sessionId, other);
              onDone();
            },
          }))}
          onClose={close(card.key)}
        />
      );
    }
    case "back":
      return (
        <DockNote
          title={t("agent_limit_over", { agent: agentName("claude") })}
          actions={[
            {
              label: t("agent_back", { agent: agentName("claude") }),
              onClick: () => {
                void switchAgent(sessionId, "claude");
                onDone();
              },
            },
          ]}
          onClose={close(card.key)}
        />
      );
  }
}

const STILL = {
  asking: "agent_still_asking",
  working: "agent_still_working",
  background: "agent_still_background",
} as const;

/** The agent would lose what it is at. */
function ConfirmSwitch({
  sessionId,
  asked,
  agent,
  asks,
  working,
  onScreen,
  onDone,
}: Omit<SwitchCardProps, "card"> & {
  asked: Extract<DockCard, { kind: "confirm" }>["asked"];
  agent: string;
}) {
  const { t } = useTranslation("chat");
  const [titleId, detailId] = [useId(), useId()];
  const stayRef = useRef<HTMLButtonElement>(null);
  const tasks = useClaudeOverview(sessionId)?.tasks;
  // As far as this window knows. Before anything ends the host looks again.
  const background = asked.busy === "background" && (tasks?.some(({ status }) => status === "running") ?? true);
  const busy = asks ? "asking" : working ? "working" : background ? "background" : null;
  const to = agentName(asked.to);

  useEffect(() => {
    if (onScreen) stayRef.current?.focus();
  }, [onScreen, asked]);

  const stay = () => {
    useAppStore.getState().setSessionSwitchAsked(sessionId, null);
    onDone();
  };
  return (
    <Surface
      className={styles.note}
      role="group"
      aria-labelledby={titleId}
      aria-describedby={busy ? detailId : undefined}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        // Not the Escape that stops the agent.
        e.preventDefault();
        e.stopPropagation();
        stay();
      }}
    >
      <div className={styles.text}>
        <span id={titleId} role="status">
          {t(busy ? STILL[busy] : "agent_finished", { agent })}
        </span>
        {busy && (
          <span id={detailId} className={styles.detail}>
            {t("agent_switch_stops", { agent: to })}
          </span>
        )}
      </div>
      <DockActions
        actions={[
          { label: t("agent_stay", { agent }), onClick: stay, ref: stayRef },
          {
            label: busy ? t("agent_stop_and_switch") : t("agent_use", { agent: to }),
            primary: true,
            onClick: () => {
              void switchAgent(sessionId, asked.to, busy !== null);
              onDone();
            },
          },
        ]}
      />
    </Surface>
  );
}
