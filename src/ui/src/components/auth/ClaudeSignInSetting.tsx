import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  getClaudeSignIn,
  isClaudeSignedIn,
  removeClaudeApiKey,
  switchClaudeApiKey,
  type ClaudeSignInStatus,
  type SavedClaudeKey,
} from "../../services/tauri/claudeSignIn";
import { isSameKey } from "../../stores/slices/claudeSessionsSlice";
import { useAppStore } from "../../stores/useAppStore";
import styles from "../settings/Settings.module.css";
import { SafeTrans } from "../shared/SafeTrans";
import { Button, SegmentedControl } from "../ui";
import { ApiKeyForm } from "./ApiKeyForm";
import { API_KEY_SETTINGS_FOCUS } from "./claudeAuth";
import { ClaudeCodeAuthSetting } from "./ClaudeCodeAuthSetting";
import own from "./ClaudeSignInSetting.module.css";

type Way = "claude-code" | "key";
/** What stands in the place of the key's row. */
type Place = "row" | "form" | "remove";

/** How new Claude sessions sign in: with Claude Code's own sign-in or with an
 *  API key, and everything there is to do with either. */
export function ClaudeSignInSetting() {
  const { t } = useTranslation("settings");
  const signIn = useAppStore((s) => s.claudeSignIn);
  const saved = signIn?.saved ?? null;
  const inUse = signIn?.in_use === true;
  const signedIn = useSignedIn();
  useFreshStatus();
  const [place, setPlace] = useState<Place>("row");
  // Without a saved key, choosing it only opens the form.
  const [typing, setTyping] = useState<"no" | "chosen" | "asked">("no");
  const [failure, setFailure] = useState<string | null>(null);
  // Saving the first key also chooses it: that must not come after another choice.
  const [checking, setChecking] = useState(false);
  // What the keyboard goes back to when a form or a question is over.
  const [back, setBack] = useState<"change" | "remove" | "way" | null>(null);
  const waysRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (back !== "way") return;
    waysRef.current?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
    setBack(null);
  }, [back, inUse]);

  const focus = useAppStore((s) => s.settingsFocus);
  const wantsKey = focus === API_KEY_SETTINGS_FOCUS;
  useEffect(() => {
    // Not before it is known whether there is a key to change.
    if (!wantsKey || !signIn) return;
    if (signIn.saved) setPlace("form");
    else setTyping("asked");
    useAppStore.getState().clearSettingsFocus();
  }, [wantsKey, signIn]);

  const change = async (status: Promise<ClaudeSignInStatus>) => {
    const { setClaudeSignIn } = useAppStore.getState();
    try {
      setFailure(null);
      setClaudeSignIn(await status);
      return true;
    } catch (error) {
      setFailure(String(error));
      return false;
    }
  };
  const choose = (way: Way) => {
    if (saved) void change(switchClaudeApiKey(way === "key"));
    else setTyping(way === "key" ? "chosen" : "no");
  };
  const remove = async () => {
    if (!(await change(removeClaudeApiKey()))) return;
    setPlace("row");
    setTyping("no");
    setBack("way");
  };

  const way: Way = inUse || (!saved && typing !== "no") ? "key" : "claude-code";
  return (
    <>
      <div className={`${styles.settingRow} ${own.row}`}>
        <div className={`${styles.settingInfo} ${own.info}`}>
          <div className={styles.settingLabel}>{t("sign_in_with")}</div>
          <div className={styles.settingDescription}>{t("sign_in_with_desc")}</div>
          <InUse saved={inUse ? saved : null} signedIn={signedIn} />
          {failure && (
            <div className={styles.authInlineError} role="alert">
              {failure}
            </div>
          )}
        </div>
        <div className={styles.settingControl} ref={waysRef}>
          <SegmentedControl<Way>
            aria-label={t("sign_in_with")}
            value={way}
            onChange={choose}
            options={[
              { value: "claude-code", label: t("sign_in_with_claude_code"), disabled: checking },
              { value: "key", label: t("sign_in_with_key"), disabled: checking },
            ]}
          />
        </div>
      </div>
      <ClaudeCodeAuthSetting />
      {saved && place === "row" && (
        <KeyRow
          saved={saved}
          inUse={inUse}
          focused={back === "way" ? null : back}
          onChange={() => setPlace("form")}
          onRemove={() => setPlace("remove")}
        />
      )}
      {saved && place === "remove" && (
        <div className={`${styles.settingRow} ${own.row}`}>
          <div className={`${styles.settingInfo} ${own.info}`}>
            <div className={styles.settingLabel}>{t("api_key_remove_title")}</div>
            <div className={styles.settingDescription}>
              {signedIn === false ? t("api_key_remove_signed_out") : t("api_key_remove_signed_in")}
            </div>
          </div>
          <div className={styles.settingControl}>
            <div className={styles.inlineControl}>
              <Button variant="destructive" size="sm" onClick={() => void remove()}>
                {t("api_key_remove")}
              </Button>
              <Button
                size="sm"
                autoFocus
                onClick={() => {
                  setPlace("row");
                  setBack("remove");
                }}
              >
                {t("auth_cancel")}
              </Button>
            </div>
          </div>
        </div>
      )}
      {(saved ? place === "form" : typing !== "no") && (
        <div className={`${styles.settingRow} ${own.formRow}`}>
          <div className={styles.settingInfo}>
            <div className={styles.settingLabel}>{t("sign_in_with_key")}</div>
            <div className={styles.settingDescription}>
              {saved?.last4 ? (
                <SafeTrans
                  t={t}
                  i18nKey="api_key_form_change"
                  values={{ last4: saved.last4 }}
                  components={{ strong: <strong /> }}
                />
              ) : (
                t(saved ? "api_key_form_change_short" : "api_key_form_new")
              )}
            </div>
          </div>
          <ApiKeyForm
            saved={saved}
            // Changing a key leaves the choice of the way as it is.
            turnOn={!saved}
            submitLabel={t("api_key_save")}
            size="sm"
            keyLabelHidden
            takeFocus={saved !== null || typing === "asked"}
            onChecking={setChecking}
            onSaved={() => {
              setTyping("no");
              setPlace("row");
              setBack(saved ? "change" : "way");
            }}
            onCancel={
              saved
                ? () => {
                    setPlace("row");
                    setBack("change");
                  }
                : undefined
            }
          />
        </div>
      )}
    </>
  );
}

/** The file with the key may have changed outside the app, or be damaged. */
function useFreshStatus() {
  useEffect(() => {
    let gone = false;
    const before = useAppStore.getState().claudeSignInChangedAt;
    getClaudeSignIn()
      .then((now) => {
        const { claudeSignIn, claudeSignInChangedAt, setClaudeSignIn } = useAppStore.getState();
        // A change made here since then is newer.
        if (gone || claudeSignInChangedAt !== before) return;
        const isSame =
          claudeSignIn?.in_use === now.in_use && isSameKey(claudeSignIn.saved, now.saved);
        if (!isSame) setClaudeSignIn(now);
      })
      .catch((error) => console.error("[claude-sign-in]", error));
    return () => {
      gone = true;
    };
  }, []);
}

/** Whether Claude Code itself is signed in: true, false, null when it does
 *  not say, and "asking" before the first answer. */
function useSignedIn(): boolean | null | "asking" {
  const [signedIn, setSignedIn] = useState<boolean | null | "asking">("asking");
  const login = useAppStore((s) => s.claudeLogin);
  const method = useAppStore((s) => s.claudeAuthMethod);
  const latest = useRef(0);
  const ask = useCallback(async () => {
    const asked = ++latest.current;
    const answer = await isClaudeSignedIn().catch(() => null);
    if (asked === latest.current) setSignedIn(answer);
  }, []);
  useEffect(() => {
    // The browser is not done yet.
    if (!login) void ask();
  }, [ask, login, method]);
  useEffect(() => {
    const onFocus = () => void ask();
    window.addEventListener("focus", onFocus);
    return () => {
      latest.current = -1;
      window.removeEventListener("focus", onFocus);
    };
  }, [ask]);
  return signedIn;
}

/** The way that new sessions really take. `saved` is the key in use. */
function InUse({ saved, signedIn }: { saved: SavedClaudeKey | null; signedIn: boolean | null | "asking" }) {
  const { t } = useTranslation("settings");
  if (saved) {
    return (
      <div className={styles.authInlineSuccess}>
        {saved.last4 ? (
          <SafeTrans
            t={t}
            i18nKey="sign_in_uses_key"
            values={{ last4: saved.last4 }}
            components={{ strong: <strong /> }}
          />
        ) : (
          t("sign_in_uses_key_short")
        )}
      </div>
    );
  }
  switch (signedIn) {
    case true:
      return <div className={styles.authInlineSuccess}>{t("sign_in_uses_claude_code")}</div>;
    case false:
      return <div className={own.status}>{t("sign_in_uses_nothing")}</div>;
    case "asking":
      return <div className={own.status}>{t("sign_in_checking")}</div>;
    case null:
      return <div className={own.status}>{t("sign_in_unknown")}</div>;
  }
}

interface KeyRowProps {
  saved: SavedClaudeKey;
  inUse: boolean;
  /** The button that the keyboard comes back to. */
  focused: "change" | "remove" | null;
  onChange: () => void;
  onRemove: () => void;
}

function KeyRow({ saved, inUse, focused, onChange, onRemove }: KeyRowProps) {
  const { t } = useTranslation("settings");
  return (
    <div className={`${styles.settingRow} ${own.row}`}>
      <div className={`${styles.settingInfo} ${own.info}`}>
        <div className={styles.settingLabel}>{t("sign_in_with_key")}</div>
        <div className={`${styles.settingDescription} ${own.where}`}>
          {saved.last4 ? (
            <SafeTrans
              t={t}
              i18nKey="api_key_saved"
              values={{ last4: saved.last4, host: saved.host }}
              components={{ strong: <strong /> }}
            />
          ) : (
            t("api_key_saved_short", { host: saved.host })
          )}
        </div>
        {!inUse && <div className={own.status}>{t("api_key_idle")}</div>}
        {inUse && saved.check === "accepted" && (
          <div className={styles.authInlineSuccess}>{t("api_key_accepted")}</div>
        )}
        {inUse && saved.check === "unchecked" && (
          <div className={own.status}>{t("api_key_unchecked")}</div>
        )}
        {inUse && <div className={styles.settingDescription}>{t("api_key_billed")}</div>}
      </div>
      <div className={styles.settingControl}>
        <div className={styles.inlineControl}>
          <Button size="sm" autoFocus={focused === "change"} onClick={onChange}>
            {t("api_key_change")}
          </Button>
          <Button variant="destructive" size="sm" autoFocus={focused === "remove"} onClick={onRemove}>
            {t("api_key_remove")}
          </Button>
        </div>
      </div>
    </div>
  );
}
