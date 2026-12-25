import { useMemo } from "react";
import type { StoredAttachment } from "../../../types/chat";
import type { ClaudePromptEntry } from "../../../types/claudeChat";
import { base64ToBytes } from "../../../utils/base64";
import type { ViewerPicture } from "../../chat/AttachmentLightbox";
import { useChatSurface } from "../chatSurface";
import { isPicture } from "./chatFiles";
import { FileCard, PictureCard } from "./FileCards";
import styles from "./Files.module.css";
import { pictureOf } from "./pictureStore";

export const blobOf = ({ data_base64, media_type }: Pick<StoredAttachment, "data_base64" | "media_type">) =>
  new Blob([base64ToBytes(data_base64)], { type: media_type });

const known = new WeakMap<StoredAttachment, ViewerPicture>();

/** The same one for the same file, so that it isn't drawn anew. */
export function pictureFrom(file: StoredAttachment): ViewerPicture {
  const picture = known.get(file) ?? {
    filename: file.filename,
    media_type: file.media_type,
    load: async () => blobOf(file),
  };
  known.set(file, picture);
  return picture;
}

/** The files of a message that Claude has. */
export function MessageFiles({ prompt }: { prompt: ClaudePromptEntry }) {
  const { sessionId } = useChatSurface();
  const { files, id } = prompt;
  const { pictures, others } = useMemo(
    () => ({
      pictures: (files ?? [])
        .filter((file) => file.kind === "image")
        .map(
          ({ name, media_type, index }): ViewerPicture => ({
            filename: name,
            media_type: media_type ?? "image/png",
            load: () => pictureOf(sessionId, id, index),
          }),
        ),
      others: (files ?? []).filter((file) => file.kind !== "image"),
    }),
    [files, sessionId, id],
  );
  return <FilesRow pictures={pictures} others={others} />;
}

/** The files of a message on its way. */
export function SentFiles({ files }: { files: StoredAttachment[] }) {
  const { pictures, others } = useMemo(
    () => ({
      pictures: files.filter((file) => isPicture(file.media_type)).map(pictureFrom),
      others: files
        .filter((file) => !isPicture(file.media_type))
        .map((file) => ({ name: file.filename, bytes: file.size_bytes })),
    }),
    [files],
  );
  return <FilesRow pictures={pictures} others={others} />;
}

/** Of a message from somebody else, before Claude has it. */
export function NamedFiles({ names }: { names: string[] }) {
  return <FilesRow pictures={[]} others={names.map((name) => ({ name }))} />;
}

function FilesRow({
  pictures,
  others,
}: {
  pictures: ViewerPicture[];
  others: { name: string; bytes?: number }[];
}) {
  if (pictures.length + others.length === 0) return null;
  return (
    <div className={styles.sent}>
      {pictures.map((_, at) => (
        <PictureCard key={at} pictures={pictures} at={at} />
      ))}
      {others.map(({ name, bytes }, i) => (
        <FileCard key={i} name={name} bytes={bytes} />
      ))}
    </div>
  );
}
