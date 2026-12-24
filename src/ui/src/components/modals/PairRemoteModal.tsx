import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { pairRemoteServer } from "../sidebar/remoteConnectionActions";
import { Modal } from "./Modal";
import { RemoteConnectForm } from "./RemoteConnectForm";

/**
 * Pair with a specific server (picked from Nearby, or a saved server whose
 * certificate changed). `modalData`: `host`, `port`, `name`, and optional
 * `fingerprintPrefix` — the prefix advertised over mDNS, which the Rust
 * side checks before sending the token.
 */
export function PairRemoteModal() {
  const { t } = useTranslation("modals");
  const closeModal = useAppStore((s) => s.closeModal);
  const modalData = useAppStore((s) => s.modalData);
  const host = typeof modalData.host === "string" ? modalData.host : "";
  const port = typeof modalData.port === "number" ? modalData.port : 0;
  const name = typeof modalData.name === "string" ? modalData.name : host;
  const fingerprintPrefix =
    typeof modalData.fingerprintPrefix === "string"
      ? modalData.fingerprintPrefix
      : undefined;

  return (
    <Modal title={t("pair_remote_title", { name })} onClose={closeModal}>
      <RemoteConnectForm
        secretLabel={t("pair_remote_token_label")}
        secretHint={t("pair_remote_hint", { host: `${host}:${port}` })}
        confirmLabel={t("pair_remote_confirm")}
        onConnect={async (token) => {
          if (host && port) await pairRemoteServer(host, port, token, fingerprintPrefix);
        }}
      />
    </Modal>
  );
}
