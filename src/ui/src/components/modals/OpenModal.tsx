import { useAppStore } from "../../stores/useAppStore";
import { PersonModal } from "../human-team/PersonModal";
import { PERSON_MODAL } from "../human-team/editPerson";
import { InstructionsModal } from "../claude-notes/InstructionsModal";
import { MemoryModal } from "../claude-notes/MemoryModal";
import { INSTRUCTIONS_MODAL, MEMORY_MODAL } from "../claude-notes/notesModel";
import { ServersModal } from "../session-tools/ServersModal";
import { ResumeModal } from "../session-tools/ResumeModal";
import { RewindModal } from "../session-tools/RewindModal";
import { SkillsModal } from "../session-tools/SkillsModal";
import { RESUME_MODAL, REWIND_MODAL, SERVERS_MODAL, SKILLS_MODAL } from "../session-tools/sessionTools";
import { AddRepoModal } from "./AddRepoModal";
import { AddRemoteModal } from "./AddRemoteModal";
import { PairRemoteModal } from "./PairRemoteModal";
import { BulkCleanupArchivedModal } from "./BulkCleanupArchivedModal";
import { DeleteWorkspaceModal } from "./DeleteWorkspaceModal";
import { RemoveRepoModal } from "./RemoveRepoModal";
import { RelinkRepoModal } from "./RelinkRepoModal";
import { RollbackModal } from "./RollbackModal";
import { ShareModal } from "./ShareModal";
import { ConfirmSetupScriptModal } from "./ConfirmSetupScriptModal";
import { ConfirmArchiveScriptModal } from "./ConfirmArchiveScriptModal";
import { McpSelectionModal } from "./McpSelectionModal";
import { ImportWorktreesModal } from "./ImportWorktreesModal";
import { MissingCliModal } from "./MissingCliModal";
import { KeyboardShortcutsModal } from "./KeyboardShortcutsModal";
import { EnvTrustModal } from "./EnvTrustModal";
import { RequiredInputsModal } from "./RequiredInputsModal";
import { CreateScheduledTaskModal } from "./CreateScheduledTaskModal";
import { UsageModal } from "../usage/UsageModal";
import { MetricDetailModal } from "../metrics/detail/MetricDetailModal";
import { METRIC_DETAIL_MODAL } from "../metrics/detail/types";
import { LazyFactoryView, lazyView } from "../factory/lazyView";

// Loaded only when someone opens it.
const SetupFactorySheet = lazyView(() =>
  import("./SetupFactorySheet").then((m) => m.SetupFactorySheet),
);

/** The dialog that is open. `ModalRouter` loads this file. */
export function OpenModal() {
  const activeModal = useAppStore((s) => s.activeModal);

  switch (activeModal) {
    case "addRepo":
      return <AddRepoModal />;
    case "addRemote":
      return <AddRemoteModal />;
    case "pairRemote":
      return <PairRemoteModal />;
    case "deleteWorkspace":
      return <DeleteWorkspaceModal />;
    case "bulkCleanupArchived":
      return <BulkCleanupArchivedModal />;
    case "removeRepo":
      return <RemoveRepoModal />;
    case "relinkRepo":
      return <RelinkRepoModal />;
    case "rollback":
      return <RollbackModal />;
    case "share":
      return <ShareModal />;
    case "confirmSetupScript":
      return <ConfirmSetupScriptModal />;
    case "confirmArchiveScript":
      return <ConfirmArchiveScriptModal />;
    case "mcpSelection":
      return <McpSelectionModal />;
    case "importWorktrees":
      return <ImportWorktreesModal />;
    case "missingCli":
      return <MissingCliModal />;
    case "keyboard-shortcuts":
      return <KeyboardShortcutsModal />;
    case "usage":
      return <UsageModal />;
    case "envTrust":
      return <EnvTrustModal />;
    case "requiredInputs":
      return <RequiredInputsModal />;
    case "createScheduledTask":
      return <CreateScheduledTaskModal />;
    case PERSON_MODAL:
      return <PersonModal />;
    case INSTRUCTIONS_MODAL:
      return <InstructionsModal />;
    case MEMORY_MODAL:
      return <MemoryModal />;
    case SERVERS_MODAL:
      return <ServersModal />;
    case SKILLS_MODAL:
      return <SkillsModal />;
    case RESUME_MODAL:
      return <ResumeModal />;
    case REWIND_MODAL:
      return <RewindModal />;
    case METRIC_DETAIL_MODAL:
      return <MetricDetailModal />;
    case "createFactory":
      return (
        <LazyFactoryView views={[SetupFactorySheet]}>
          <SetupFactorySheet />
        </LazyFactoryView>
      );
    default:
      return null;
  }
}
