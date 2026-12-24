import { MessageMarkdown } from "../chat/MessageMarkdown";
import { picturesIn } from "./files/prosePictures";
import { useMarkHandlers, useProsePlugin } from "./files/PictureNames";
import { usePictures } from "./files/Pictures";
import { useChatSurface } from "./chatSurface";
import { keepingLines } from "./keepLines";
import styles from "./ClaudeProse.module.css";

/** Markdown from Claude, in the quiet colours of the conversation. */
export function ClaudeProse({
  content,
  collapsibleCodeBlocks,
  growing,
}: {
  content: string;
  collapsibleCodeBlocks?: boolean;
  /** Claude is writing it. */
  growing?: boolean;
}) {
  const { openFile, resolveFilePath } = useChatSurface();
  const { open, menu } = usePictures();
  const marks = useMarkHandlers();
  const plugin = keepingLines(useProsePlugin());
  return (
    <div
      className={styles.prose}
      onClick={(e) => {
        const found = picturesIn(e.currentTarget, e.target);
        if (found) open(found.pictures, found.at, null);
        else marks.onClick(e);
      }}
      onKeyDown={marks.onKeyDown}
      onContextMenu={(e) => {
        const found = picturesIn(e.currentTarget, e.target);
        if (found) menu(e, found.pictures, found.at);
        else marks.onContextMenu(e);
      }}
    >
      <MessageMarkdown
        content={content}
        onOpenFile={openFile}
        resolveFilePath={resolveFilePath}
        collapsibleCodeBlocks={collapsibleCodeBlocks}
        growing={growing}
        rehypePlugin={plugin}
      />
    </div>
  );
}
