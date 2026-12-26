import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { openUrl } from "../../services/tauri/shell";
import {
  isClaudeSignedIn,
  signInInTerminal,
  switchClaudeApiKey,
  type SaveClaudeKeyReply,
  type SavedClaudeKey,
} from "../../services/tauri/claudeSignIn";
import { useAppStore } from "../../stores/useAppStore";
import { ApiKeyForm } from "../auth/ApiKeyForm";
import { LOGIN_CANCELLED, loginErrorText, useClaudeAuthLogin } from "../auth/claudeAuth";
import { ClaudeAuthCodeForm } from "../auth/ClaudeAuthCodeForm";
import { SafeTrans } from "../shared/SafeTrans";
import { Button, Mascot, SegmentedControl } from "../ui";
import session from "./ClaudeSession.module.css";
import styles from "./ClaudeSignInCard.module.css";

interface ClaudeSignInCardProps {
  sessionId: string;
  workspaceId: string;
  /** Show Claude's own sign-in, which the next start of the session has. */
  onTerminal: () => void;
}

/**
 * What a session shows while nobody is signed in to Claude on this machine:
 * the ways to sign in. It goes away when one of them works, wherever that
 * happens, and the session starts.
 */
export function ClaudeSignInCard({ sessionId, workspaceId, onTerminal }: ClaudeSignInCardProps) {
  const { t } = useTranslation("chat");
  const [way, setWay] = useState<"subscription" | "key">("subscription");
  const [sawKey, setSawKey] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  // A key that is saved comes into use: not after another choice.
  const [checking, setChecking] = useState(false);
  useAskAgain(sessionId, workspaceId);

  const openTerminal = async () => {
    try {
      await signInInTerminal(sessionId);
      onTerminal();
    } catch (error) {
      setFailure(String(error));
    }
  };
  const title = t("sign_in_title");
  return (
    <div className={`${session.end} ${styles.card}`} role="group" aria-label={title}>
      <Mascot pose="needs-you" size={64} />
      <h2 className={session.endTitle}>{title}</h2>
      <p className={session.endHint}>{t("sign_in_hint")}</p>
      <SegmentedControl
        className={styles.ways}
        aria-label={t("sign_in_ways")}
        value={way}
        onChange={(next) => {
          setWay(next);
          if (next === "key") setSawKey(true);
        }}
        options={[
          { value: "subscription", label: t("sign_in_subscription"), disabled: checking },
          { value: "key", label: t("sign_in_api_key") },
        ]}
      />
      {way === "subscription" && <Subscription />}
      {/* What was typed is still there after a look at the other way. */}
      {sawKey && (
        <div className={styles.keep} hidden={way !== "key"}>
          <ApiKey sessionId={sessionId} onChecking={setChecking} />
        </div>
      )}
      <div className={styles.other}>
        <Button variant="ghost" size="sm" disabled={checking} onClick={() => void openTerminal()}>
          {t("sign_in_terminal")}
        </Button>
        <p className={styles.note}>{t("sign_in_terminal_hint")}</p>
        {failure && (
          <p className={styles.error} role="alert">
            {failure}
          </p>
        )}
      </div>
    </div>
  );
}

/** Somebody may sign in outside the app. A workspace that sleeps is not
 *  asked: it opens when the person comes back to the session. */
function useAskAgain(sessionId: string, workspaceId: string) {
  const sleeping = useAppStore(
    (s) => s.workspaces.find((w) => w.id === workspaceId)?.sleeping === true,
  );
  useEffect(() => {
    if (sleeping) return;
    let gone = false;
    let asking = false;
    const ask = async () => {
      if (asking) return;
      asking = true;
      try {
        const signedIn = await isClaudeSignedIn(sessionId);
        if (signedIn && !gone) useAppStore.getState().clearClaudeSessionEnd(sessionId);
      } catch (error) {
        console.error("[claude-sign-in]", error);
      } finally {
        asking = false;
      }
    };
    const onFocus = () => void ask();
    onFocus();
    window.addEventListener("focus", onFocus);
    return () => {
      gone = true;
      window.removeEventListener("focus", onFocus);
    };
  }, [sessionId, sleeping]);
}

function Subscription() {
  const { t } = useTranslation(["chat", "settings"]);
  const { authState, startAuthLogin, cancelAuthLogin, submitAuthCode } = useClaudeAuthLogin();
  // The button that a person pressed is replaced: the keyboard goes on.
  const [pressed, setPressed] = useState(false);

  if (authState.status === "running") {
    const { manualUrl } = authState;
    return (
      // The keys make the buttons new ones, which take the focus.
      <div key="waiting" className={styles.way}>
        <p className={session.endHint} role="status">
          {t("sign_in_waiting")}
        </p>
        {manualUrl && (
          <>
            {/* A real link: its address can be copied when no browser opens. */}
            <a
              className={styles.link}
              href={manualUrl}
              onClick={(event) => {
                event.preventDefault();
                void openUrl(manualUrl);
              }}
            >
              {t("settings:auth_manual_url")}
            </a>
            <ClaudeAuthCodeForm onSubmit={submitAuthCode} />
          </>
        )}
        <div className={styles.actions}>
          <Button
            autoFocus={pressed}
            onClick={() => {
              setPressed(true);
              void cancelAuthLogin();
            }}
          >
            {t("settings:auth_cancel")}
          </Button>
        </div>
      </div>
    );
  }
  return (
    <div key="start" className={styles.way}>
      {authState.status === "error" && authState.error !== LOGIN_CANCELLED && (
        <p className={styles.error} role="alert">
          {loginErrorText(authState.error)}
        </p>
      )}
      <p className={session.endHint}>{t("sign_in_subscription_hint")}</p>
      <div className={styles.actions}>
        <Button
          variant="primary"
          autoFocus={pressed}
          onClick={() => {
            setPressed(true);
            void startAuthLogin();
          }}
        >
          {t("sign_in_start")}
        </Button>
      </div>
    </div>
  );
}

interface ApiKeyProps {
  sessionId: string;
  onChecking: (checking: boolean) => void;
}

function ApiKey({ sessionId, onChecking }: ApiKeyProps) {
  const { t } = useTranslation("chat");
  const saved = useAppStore((s) => s.claudeSignIn?.saved ?? null);
  const [other, setOther] = useState(false);
  const [cancelled, setCancelled] = useState(false);

  const start = ({ status, host }: SaveClaudeKeyReply) => {
    const unchecked = status.saved?.check === "unchecked";
    useAppStore.getState().setClaudeKeyUnchecked(sessionId, unchecked ? host : null);
  };
  if (saved && !other) {
    return <SavedKey saved={saved} takeFocus={cancelled} onOther={() => setOther(true)} />;
  }
  return (
    <div className={`${styles.way} ${styles.form}`}>
      <p className={session.endHint}>{t("sign_in_key_hint")}</p>
      <ApiKeyForm
        saved={saved}
        turnOn
        submitLabel={t("sign_in_key_save")}
        takeFocus={other}
        onChecking={onChecking}
        onSaved={start}
        onCancel={
          saved
            ? () => {
                setCancelled(true);
                setOther(false);
              }
            : undefined
        }
      />
    </div>
  );
}

interface SavedKeyProps {
  saved: SavedClaudeKey;
  /** Come back from the form to the button that opened it. */
  takeFocus: boolean;
  onOther: () => void;
}

function SavedKey({ saved: { last4, host }, takeFocus, onOther }: SavedKeyProps) {
  const { t } = useTranslation("chat");
  const [failure, setFailure] = useState<string | null>(null);
  const turnOn = async () => {
    try {
      useAppStore.getState().setClaudeSignIn(await switchClaudeApiKey(true));
    } catch (error) {
      setFailure(String(error));
    }
  };
  return (
    <div className={styles.way}>
      <p className={session.endHint}>
        {last4 ? (
          <SafeTrans
            t={t}
            i18nKey="sign_in_key_saved"
            values={{ last4, host }}
            components={{ strong: <strong /> }}
          />
        ) : (
          t("sign_in_key_saved_short", { host })
        )}
      </p>
      {failure && (
        <p className={styles.error} role="alert">
          {failure}
        </p>
      )}
      <div className={styles.actions}>
        <Button variant="primary" onClick={() => void turnOn()}>
          {t("sign_in_key_use")}
        </Button>
        <Button autoFocus={takeFocus} onClick={onOther}>
          {t("sign_in_key_other")}
        </Button>
      </div>
    </div>
  );
}
