import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { StoredAttachment } from "../../../types/chat";
import type { ViewerPicture } from "../../chat/AttachmentLightbox";
import { Icon } from "../../ui";
import { isPicture } from "./chatFiles";
import { FileCard, PictureCard } from "./FileCards";
import styles from "./Files.module.css";
import { pictureFrom } from "./MessageFiles";
import type { NotAdded } from "./useClaudeFiles";

/** The files that go with the next message. */
export function ComposerFiles({
  files,
  notAdded,
  onRemove,
}: {
  files: readonly StoredAttachment[];
  notAdded: NotAdded | null;
  onRemove: (id: string) => void;
}) {
  const { t } = useTranslation("chat");
  const { pictures, places } = useMemo(() => {
    const pictures: ViewerPicture[] = [];
    const places = new Map<string, number>();
    for (const file of files) {
      if (!isPicture(file.media_type)) continue;
      places.set(file.id, pictures.length);
      pictures.push(pictureFrom(file));
    }
    return { pictures, places };
  }, [files]);
  const lines = (["tooMuch", "unreadable"] as const).flatMap((why) => {
    const names = notAdded?.[why].join(", ");
    if (!names) return [];
    return [why === "tooMuch" ? t("files_too_many", { names }) : t("files_unreadable", { names })];
  });
  if (files.length === 0 && lines.length === 0) return null;
  return (
    <>
      {files.length > 0 && (
        <ul className={styles.adding}>
          {files.map((file) => {
            const at = places.get(file.id);
            return (
              <li key={file.id} className={styles.item}>
                {at === undefined ? (
                  <FileCard name={file.filename} bytes={file.size_bytes} />
                ) : (
                  <PictureCard pictures={pictures} at={at} />
                )}
                <button
                  type="button"
                  className={styles.remove}
                  aria-label={t("files_remove", { name: file.filename })}
                  title={t("files_remove", { name: file.filename })}
                  onClick={() => onRemove(file.id)}
                >
                  <Icon name="close" size={12} />
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {lines.map((line) => (
        <p key={line} className={styles.notAdded} role="alert">
          {line}
        </p>
      ))}
    </>
  );
}
