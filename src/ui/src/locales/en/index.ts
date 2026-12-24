/** All texts of one language, in one file that i18n.ts loads when it is needed. */
export default import.meta.glob("./*.json", { eager: true, import: "default" });
