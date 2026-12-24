import { useTranslation } from "react-i18next";
import { Button, Icon, LoadingLabel } from "../../ui";
import { VoiceButton, VoiceStatus, type ComposerVoice } from "./ComposerVoice";
import styles from "./ComposerSendControls.module.css";

interface ComposerSendControlsProps {
  voiceState: ComposerVoice;
  openVoiceSettings: () => void;
  isRunning: boolean;
  workspaceEnvironmentPreparing: boolean;
  /** The composer holds text or attachments. */
  hasContent: boolean;
  onSend: () => void;
  onStop: () => void | Promise<void>;
  /** A stop has been in flight long enough to show (`usePendingStop`). */
  stopPending?: boolean;
  /** A press on Stop would be ignored right now (`usePendingStop`). */
  stopBlocked?: boolean;
  sendButtonLabel: string;
  sendButtonTooltip: string;
}

/**
 * The right end of the composer toolbar: voice status, the mic button,
 * and the send button (Stop and Queue while the agent runs).
 */
export function ComposerSendControls({
  voiceState,
  openVoiceSettings,
  isRunning,
  workspaceEnvironmentPreparing,
  hasContent,
  onSend,
  onStop,
  stopPending = false,
  stopBlocked = false,
  sendButtonLabel,
  sendButtonTooltip,
}: ComposerSendControlsProps) {
  const { t } = useTranslation("chat");

  return (
    <>
      <VoiceStatus voiceState={voiceState} openVoiceSettings={openVoiceSettings} />
      <VoiceButton
        voiceState={voiceState}
        disabled={isRunning || workspaceEnvironmentPreparing}
      />
      {isRunning ? (
        // While the agent runs: Stop (destructive) and Queue (the one
        // primary action; the normal send path queues mid-turn).
        <>
          <Button
            variant="destructive"
            size="md"
            icon={<Icon name="stop" size={14} />}
            className={styles.runningBtn}
            onClick={onStop}
            disabled={workspaceEnvironmentPreparing}
            // Not `disabled`: a focused Stop keeps keyboard focus. The hook
            // ignores presses while a stop is in flight, for its first 3 s.
            aria-disabled={stopBlocked ? true : undefined}
            aria-busy={stopPending ? true : undefined}
            data-tooltip={sendButtonTooltip}
            aria-label={sendButtonLabel}
          >
            {stopPending ? <LoadingLabel label={t("composer_stop")} /> : t("composer_stop")}
          </Button>
          <Button
            variant="primary"
            size="md"
            className={styles.runningBtn}
            onClick={onSend}
            disabled={workspaceEnvironmentPreparing || !hasContent}
            data-tooltip={t("composer_queue_tooltip")}
          >
            {t("composer_queue")}
          </Button>
        </>
      ) : (
        <button
          className={styles.sendBtn}
          onClick={onSend}
          disabled={workspaceEnvironmentPreparing || !hasContent}
          data-tooltip={sendButtonTooltip}
          aria-label={sendButtonLabel}
        >
          <Icon name="send" />
        </button>
      )}
    </>
  );
}
