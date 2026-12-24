import { getAppSetting, playNotificationSound } from "../services/tauri";
import { cespPlayForEvent } from "../services/tauri/soundPacks";

/** Which system sound an event has: its own, else the one for all. */
export async function resolveSound(eventKey: string): Promise<string> {
  const perEvent = await getAppSetting(eventKey);
  if (perEvent) return perEvent;
  const global = await getAppSetting("notification_sound");
  if (global) return global;
  const legacy = await getAppSetting("audio_notifications");
  if (legacy === "false") return "None";
  return "Default";
}

/** The sound the person chose for "Claude asks something", with their volume,
 *  or none. The same rules as for the system notifications. */
export async function playAskSound(): Promise<void> {
  if ((await getAppSetting("cesp_muted")) === "true") return;
  if ((await getAppSetting("sound_source")) === "openpeon") return cespPlayForEvent("ask");
  const saved = Number.parseFloat((await getAppSetting("cesp_volume")) ?? "");
  const volume = Number.isFinite(saved) ? Math.min(1, Math.max(0, saved)) : 1;
  const sound = await resolveSound("notification_sound_ask");
  if (volume > 0 && sound !== "None") await playNotificationSound(sound, volume);
}
