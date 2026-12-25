import { lazy, Suspense, useId, useState, type ComponentType } from "react";
import { useTranslation } from "react-i18next";
import { Icon, LoadingLabel } from "../../ui";
import { ADVANCED_PARTS, asTranslate, partAnchor, type AdvancedPartDef } from "../registry";
import { PageTitle, Untitled } from "../SettingsHeading";
import styles from "./AdvancedPage.module.css";

/** Each fold is its own chunk and mounts (and fetches) only once unfolded. */
const PART_CONTENT: Record<string, ComponentType> = {
  environment: lazy(() =>
    import("../sections/EnvironmentSettings").then((m) => ({ default: m.EnvironmentSettings })),
  ),
  plugins: lazy(() => import("../sections/PluginsSettings").then((m) => ({ default: m.PluginsSettings }))),
  community: lazy(() =>
    import("../sections/CommunitySettings").then((m) => ({ default: m.CommunitySettings })),
  ),
  factories: lazy(() =>
    import("../sections/FactoriesSettings").then((m) => ({ default: m.FactoriesSettings })),
  ),
  "documents-cdn": lazy(() =>
    import("../sections/DocumentsSettings").then((m) => ({ default: m.DocumentsCdnSetting })),
  ),
  "tray-icon": lazy(() =>
    import("../sections/TrayIconSetting").then((m) => ({ default: m.TrayIconSetting })),
  ),
  "owlroom-terminal-tab": lazy(() =>
    import("../sections/OwlroomTerminalSetting").then((m) => ({ default: m.OwlroomTerminalSetting })),
  ),
  diagnostics: lazy(() =>
    import("../sections/DiagnosticsSettings").then((m) => ({ default: m.DiagnosticsSettings })),
  ),
};

/** Asks for one fold to be unfolded; `seq` makes a repeated request count. */
export interface PartRequest {
  part: string;
  seq: number;
}

export function AdvancedPage({
  request,
  modifiedCounts,
}: {
  request: PartRequest | null;
  modifiedCounts: Record<string, number>;
}) {
  const { t } = useTranslation("settings");
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set(request ? [request.part] : []));
  const [seenSeq, setSeenSeq] = useState(request?.seq);
  if (request && request.seq !== seenSeq) {
    setSeenSeq(request.seq);
    setOpen((prev) => new Set(prev).add(request.part));
  }

  const toggle = (id: string) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  return (
    <>
      <PageTitle description={t("advanced_desc")}>{t("nav_advanced")}</PageTitle>
      <div className={styles.folds}>
        {ADVANCED_PARTS.map((part) => (
          <Fold
            key={part.id}
            part={part}
            open={open.has(part.id)}
            modified={modifiedCounts[part.id] ?? 0}
            onToggle={() => toggle(part.id)}
          />
        ))}
      </div>
    </>
  );
}

function Fold({
  part,
  open,
  modified,
  onToggle,
}: {
  part: AdvancedPartDef;
  open: boolean;
  modified: number;
  onToggle: () => void;
}) {
  const { t } = useTranslation("settings");
  const tr = asTranslate(t);
  const bodyId = useId();
  const Content = PART_CONTENT[part.id];
  return (
    <section className={styles.fold} data-setting-id={partAnchor(part.id)}>
      <h3 className={styles.heading}>
        <button
          type="button"
          className={styles.header}
          aria-expanded={open}
          aria-controls={open ? bodyId : undefined}
          onClick={onToggle}
        >
          <span className={styles.chevron}>
            <Icon name={open ? "chevron-down" : "chevron-right"} size={14} />
          </span>
          <span className={styles.text}>
            <span className={styles.title}>{tr(part.labelKey)}</span>
            <span className={styles.description}>{tr(part.descKey)}</span>
          </span>
          {modified > 0 && (
            <span className={styles.modified} aria-label={t("nav_modified_count_aria", { count: modified })}>
              {modified}
            </span>
          )}
        </button>
      </h3>
      {open && (
        <div id={bodyId} className={styles.body}>
          <Untitled>
            <Suspense fallback={<LoadingLabel />}>
              <Content />
            </Suspense>
          </Untitled>
        </div>
      )}
    </section>
  );
}
