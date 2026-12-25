// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "../../i18n";
import { useAppStore } from "../../stores/useAppStore";
import type { TeamMember } from "../../types/claudeTeam";
import { OpenModal } from "../modals/OpenModal";
import { actUi, cleanupUi, renderUi } from "../ui/test-render";
import { lastEmoji } from "./editPerson";
import { HumanTeam } from "./HumanTeam";
import { PersonDot } from "./PersonDot";

const host = vi.hoisted(() => ({
  invoke: vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>(),
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: host.invoke,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

const mai: TeamMember = {
  id: "c1", name: "Mai 2", role: "BA", color: 2, is_host: false, is_you: false, sessions: [],
};
const long: TeamMember = { ...mai, id: "local", name: "Long", role: "", color: 3, emoji: "🚀", is_host: true };
let team: TeamMember[];

beforeEach(() => {
  host.invoke.mockReset();
  host.invoke.mockImplementation(async (command) =>
    command === "list_team" || command === "send_remote_command" ? team : null,
  );
  useAppStore.setState({
    claudeTeams: {},
    personEmojis: {},
    activeModal: null,
    modalData: {},
    coworkIdentity: { name: "Mai", role: "BA", emoji: "", machine_name: "vdi-7" },
  });
});
afterEach(async () => {
  await cleanupUi();
  vi.restoreAllMocks();
  await new Promise((done) => setTimeout(done, 5));
});

const edits = (box: HTMLElement) => [
  ...box.querySelectorAll<HTMLButtonElement>('button[title="Change name and emoji"]'),
];
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]');
const fields = () => [...dialog()!.querySelectorAll("input")];
const button = (text: string) =>
  [...dialog()!.querySelectorAll("button")].find((one) => one.textContent === text)!;
const type = (field: HTMLInputElement, text: string) =>
  actUi(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
const asked = (command: string) =>
  host.invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

it("lets the person at the shared machine rename everybody", async () => {
  team = [{ ...long, is_you: true }, mai];
  const { container } = await renderUi(<><HumanTeam connectionId={null} /><OpenModal /></>);
  expect(edits(container)).toHaveLength(2);
  await actUi(() => edits(container)[0].click());
  expect(dialog()!.textContent).toContain("Change Mai 2");
  expect(fields()[0].value).toBe("Mai 2");

  await type(fields()[0], " Mai\tAnh ");
  await actUi(() => button("🦊").click());
  expect(dialog()!.textContent).toContain("Mai Anh - BA");
  host.invoke.mockRejectedValueOnce("Sharing is off");
  await actUi(() => button("Save").click());
  expect(dialog()!.querySelector('[role="alert"]')?.textContent).toBe("Couldn't save: Sharing is off");
  await actUi(() => button("Save").click());
  const person = { name: "Mai Anh", role: "BA", emoji: "🦊" };
  expect(asked("rename_team_member")).toEqual([{ id: "c1", person }, { id: "c1", person }]);
  expect(dialog()).toBeNull();
});

it("lets everybody else change only their own", async () => {
  team = [long, { ...mai, is_you: true }];
  const { container } = await renderUi(<><HumanTeam connectionId="far" /><OpenModal /></>);
  expect(edits(container)).toHaveLength(1);
  await actUi(() => edits(container)[0].click());
  expect(fields()[0].value, "the number is not part of it").toBe("Mai");
  await type(fields()[2], "x🐙");
  await actUi(() => button("Save").click());
  expect(asked("set_cowork_identity")).toEqual([{ name: "Mai", role: "BA", emoji: "🐙" }]);
  expect(asked("rename_team_member")).toEqual([]);
});

it("shows the emoji of a person everywhere", async () => {
  const { container } = await renderUi(
    <><PersonDot name="Long" color={3} /><PersonDot name="Long" color={4} /></>,
  );
  expect(container.textContent).toBe("LL");
  const tell = (members: TeamMember[] | null) =>
    actUi(() => useAppStore.getState().setClaudeTeam("far", members));
  await tell([long]);
  expect(container.textContent).toBe("🚀L");
  await tell(null);
  expect(container.textContent, "also while no list is open").toBe("🚀L");
  await tell([{ ...long, emoji: undefined }]);
  expect(container.textContent).toBe("LL");
});

it("takes the last emoji of what was typed", () => {
  expect(["🦊", "🦊🐙", "a👩🏽‍💻b", "🇻🇳", "Mai 1", ""].map(lastEmoji)).toEqual(["🦊", "🐙", "👩🏽‍💻", "🇻🇳", "", ""]);
});
