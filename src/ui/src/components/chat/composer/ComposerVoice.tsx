import { useTranslation } from "react-i18next";
import { VoiceMeter } from "../VoiceMeter";
import { Icon, LoadingLabel } from "../../ui";
import type { useComposerVoice } from "./useComposerVoice";
import styles from "./ComposerSendControls.module.css";

export type ComposerVoice = ReturnType<typeof useComposerVoice>;

/** What dictation is doing, or why it doesn't work. */
export function VoiceStatus({
  voiceState,
  openVoiceSettings,
}: {
  voiceState: ComposerVoice;
  openVoiceSettings: () => void;
}) {
  const { t } = useTranslation("chat");
  const { voice, voiceErrorOpensSettings, useDynamicMeter } = voiceState;
  return (
    <>
      {voice.state === "recording" && (
        <VoiceMeter
          elapsedSeconds={voice.elapsedSeconds}
          useDynamicMeter={useDynamicMeter}
        />
      )}
      {voice.state === "starting" && (
        <div className={styles.voiceStatusText}>
          <LoadingLabel label={t("voice_starting")} />
        </div>
      )}
      {voice.state === "transcribing" && (
        <div className={styles.voiceStatusText}>
          <LoadingLabel
            label={
              voice.activeProvider?.name
                ? t("voice_transcribing_with", { provider: voice.activeProvider.name })
                : t("voice_transcribing")
            }
          />
        </div>
      )}
      {voice.state === "error" && voice.error && (
        voiceErrorOpensSettings ? (
          <button
            type="button"
            className={styles.voiceErrorBtn}
            onClick={openVoiceSettings}
            title={voice.error}
          >
            <Icon name="warning" size={14} className={styles.voiceErrorIcon} aria-hidden="true" />
            <span className={styles.voiceErrorText}>{voice.error}</span>
          </button>
        ) : (
          <button
            type="button"
            className={styles.voiceErrorBtn}
            onClick={() => voice.cancel()}
            title={`${voice.error ?? ""}\n\n${t("voice_error_dismiss_hint")}`}
          >
            <Icon name="warning" size={14} className={styles.voiceErrorIcon} aria-hidden="true" />
            <span className={styles.voiceErrorText}>{voice.error}</span>
          </button>
        )
      )}
    </>
  );
}

export function VoiceButton({
  voiceState,
  disabled,
}: {
  voiceState: ComposerVoice;
  disabled: boolean;
}) {
  const { voice, voiceButtonLabel, voiceButtonTooltip } = voiceState;
  return (
    <button
      type="button"
      className={`${styles.voiceBtn} ${voice.state === "recording" ? styles.voiceBtnRecording : ""} ${voice.state === "transcribing" || voice.state === "starting" ? styles.voiceBtnTranscribing : ""}`}
      onClick={() => {
        if (voice.state === "recording") voice.stop();
        else if (
          voice.state === "transcribing" ||
          voice.state === "starting"
        )
          voice.cancel();
        else void voice.start();
      }}
      disabled={disabled}
      data-tooltip={voiceButtonTooltip}
      aria-label={voiceButtonLabel}
    >
      {voice.state === "transcribing" ? (
        <Icon name="close" />
      ) : voice.state === "starting" ? (
        <Icon name="voice" />
      ) : (
        <Icon name="voice" />
      )}
    </button>
  );
}
