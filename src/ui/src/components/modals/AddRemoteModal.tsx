import { useTranslation } from "react-i18next";
import { useAppStore } from "../../stores/useAppStore";
import { addRemoteConnection } from "../../services/tauri";
import { adoptPairResult } from "../sidebar/remoteConnectionActions";
import { Modal } from "./Modal";
import { RemoteConnectForm } from "./RemoteConnectForm";

export function AddRemoteModal() {
  const { t } = useTranslation("modals");
  const closeModal = useAppStore((s) => s.closeModal);

  return (
    <Modal title={t("add_remote_title")} onClose={closeModal}>
      <RemoteConnectForm
        secretLabel={t("add_remote_conn_label")}
        secretPlaceholder={t("add_remote_conn_placeholder")}
        secretHint={t("add_remote_conn_hint")}
        confirmLabel={t("add_remote_confirm")}
        onConnect={async (connectionString) =>
          adoptPairResult(await addRemoteConnection(connectionString))
        }
      />
    </Modal>
  );
}
