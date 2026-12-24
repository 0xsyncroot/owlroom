import { createContext, useContext, type ReactNode } from "react";
import styles from "./Settings.module.css";
import pageStyles from "./SettingsPage.module.css";

/**
 * Where a section stands: it is the page, it is one part of a page, or it is
 * inside a fold whose header already names it.
 */
type HeadingLevel = "page" | "part" | "none";

const HeadingLevelContext = createContext<HeadingLevel>("page");

/** A section's own title, at the level the page puts it. */
export function SectionTitle({ children }: { children: ReactNode }) {
  const level = useContext(HeadingLevelContext);
  if (level === "none") return null;
  if (level === "part") return <h3 className={pageStyles.partTitle}>{children}</h3>;
  return <h2 className={styles.sectionTitle}>{children}</h2>;
}

/** Title of a page made of parts, with an optional sentence under it. */
export function PageTitle({ children, description }: { children: ReactNode; description?: ReactNode }) {
  return (
    <>
      <h2 className={styles.sectionTitle}>{children}</h2>
      {description && <p className={styles.sectionDescription}>{description}</p>}
    </>
  );
}

/** One part of a page; former section ids scroll here. */
export function PagePart({ id, children }: { id: string; children: ReactNode }) {
  return (
    <section className={pageStyles.part} data-setting-id={`section-${id}`}>
      <HeadingLevelContext.Provider value="part">{children}</HeadingLevelContext.Provider>
    </section>
  );
}

/** For content inside a fold: its header is the title. */
export function Untitled({ children }: { children: ReactNode }) {
  return <HeadingLevelContext.Provider value="none">{children}</HeadingLevelContext.Provider>;
}
