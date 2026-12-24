import type { ComponentProps } from "react";
import { LazyFactoryView, lazyView } from "../factory/lazyView";
import { LoadingLabel } from "../ui";
import styles from "./lazyPages.module.css";

// Pages that only a click opens: not in what the app loads at its start.
const Scheduler = lazyView(() => import("../scheduler/SchedulerPage").then((m) => m.SchedulerPage));
const Documents = lazyView(() =>
  import("../documents/library/DocumentsLibrary").then((m) => m.DocumentsLibrary),
);
const Pane = lazyView(() => import("../documents/pane/DocumentPane").then((m) => m.DocumentPane));
const Project = lazyView(() => import("../project/ProjectPage").then((m) => m.ProjectPage));

const SCHEDULER = [Scheduler];
const DOCUMENTS = [Documents];
const PANE = [Pane];
const PROJECT = [Project];

const loading = (
  <div className={styles.loading}>
    <LoadingLabel />
  </div>
);

export function SchedulerPage() {
  return (
    <LazyFactoryView views={SCHEDULER} fallback={loading}>
      <Scheduler />
    </LazyFactoryView>
  );
}

export function DocumentsLibrary() {
  return (
    <LazyFactoryView views={DOCUMENTS} fallback={loading}>
      <Documents />
    </LazyFactoryView>
  );
}

export function DocumentPane(props: ComponentProps<typeof Pane>) {
  return (
    <LazyFactoryView views={PANE}>
      <Pane {...props} />
    </LazyFactoryView>
  );
}

export function ProjectPage(props: ComponentProps<typeof Project>) {
  return (
    <LazyFactoryView views={PROJECT} fallback={loading}>
      <Project {...props} />
    </LazyFactoryView>
  );
}
