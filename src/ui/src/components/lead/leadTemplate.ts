import i18n from "../../i18n";
import { useAppStore } from "../../stores/useAppStore";

/**
 * Put the first message of a new lead into its message box: a place for the
 * request, marked so that typing replaces it, then how to share the work out.
 * The person sees all of it, changes what they like and sends it themselves.
 * The request comes first, because the first line is what lists show of it.
 */
export function fillInLeadTemplate(sessionId: string): void {
  const request = i18n.t("panel:lead_template_request");
  const store = useAppStore.getState();
  store.setChatDraft(sessionId, `${request}\n\n${i18n.t("panel:lead_template_how")}`);
  store.updateClaudePlace(sessionId, { selection: [0, request.length] });
}
