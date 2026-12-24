import { useEffect, useRef, useState, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { formatBytes } from "../../../utils/formatBytes";
import type { ViewerPicture } from "../../chat/AttachmentLightbox";
import { fileGlyphFor } from "../../files/fileGlyph";
import { Icon } from "../../ui";
import { cutName } from "./chatFiles";
import styles from "./Files.module.css";
import { usePictures } from "./Pictures";

/** Pictures this near the visible part are loaded ahead. */
const AHEAD = "300px";

/** A picture as a button that opens the viewer. Loaded when it comes near. */
export function PictureCard({ pictures, at }: { pictures: ViewerPicture[]; at: number }) {
  const { t } = useTranslation("chat");
  const { open, menu } = usePictures();
  const picture = pictures[at];
  const ref = useRef<HTMLButtonElement>(null);
  const [state, setState] = useState<{ of: ViewerPicture; url: string | null } | null>(null);
  const shown = state?.of === picture ? state : null;

  useEffect(() => {
    const button = ref.current;
    if (!button) return;
    let url: string | null = null;
    let gone = false;
    const load = () =>
      picture.load().then(
        (blob) => {
          if (gone) return;
          url = URL.createObjectURL(blob);
          setState({ of: picture, url });
        },
        (error) => {
          console.error("Failed to load picture:", error);
          if (!gone) setState({ of: picture, url: null });
        },
      );
    let observer: IntersectionObserver | null = null;
    if (typeof IntersectionObserver === "undefined") void load();
    else {
      observer = new IntersectionObserver(
        (seen) => {
          if (!seen.some((entry) => entry.isIntersecting)) return;
          observer?.disconnect();
          void load();
        },
        { rootMargin: AHEAD },
      );
      observer.observe(button);
    }
    return () => {
      gone = true;
      observer?.disconnect();
      if (url) URL.revokeObjectURL(url);
    };
  }, [picture]);

  return (
    <button
      ref={ref}
      type="button"
      className={styles.picture}
      aria-label={t("files_open", { name: picture.filename })}
      title={picture.filename}
      onClick={() => open(pictures, at, ref.current)}
      onContextMenu={(e: MouseEvent<HTMLElement>) => menu(e, pictures, at)}
    >
      {shown?.url ? (
        <img
          src={shown.url}
          alt=""
          draggable={false}
          onError={() => setState({ of: picture, url: null })}
        />
      ) : (
        <span className={styles.noPicture} data-failed={shown !== null || undefined}>
          <Icon name="file-image" />
          {shown && <span>{t("files_failed")}</span>}
        </span>
      )}
    </button>
  );
}

/** Any other file: what it is, its name with both ends, its size. */
export function FileCard({ name, bytes }: { name: string; bytes?: number }) {
  const [start, end] = cutName(name);
  return (
    <div className={styles.card} title={name}>
      <Icon name={fileGlyphFor(name)} />
      <span className={styles.cardText}>
        <span className={styles.cardName}>
          <span>{start}</span>
          <span>{end}</span>
        </span>
        {bytes !== undefined && <span className={styles.cardSize}>{formatBytes(bytes)}</span>}
      </span>
    </div>
  );
}
