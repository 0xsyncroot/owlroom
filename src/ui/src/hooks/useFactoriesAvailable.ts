import { canRunInBackground } from "../utils/claudeHeadless";
import { useModelRegistry } from "../components/chat/useModelRegistry";

/** Whether a factory has any agent it could run its work on. A factory runs
 *  its agents in the background, which this build does not do with Claude. */
export function useFactoriesAvailable(): boolean {
  return canRunInBackground(useModelRegistry());
}
