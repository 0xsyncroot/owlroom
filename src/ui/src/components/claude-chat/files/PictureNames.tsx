import {
  createContext,
  useContext,
  useMemo,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import type { Root } from "hast";
import type { ClaudeChatEntry } from "../../../types/claudeChat";
import type { ViewerPicture } from "../../chat/AttachmentLightbox";
import { TaggedText, useTagPlugin, type TagPlugin } from "../People";
import { cutAtMarks, markedPictures, markPictures } from "./pictureMarks";
import styles from "./PictureNames.module.css";
import { usePictures } from "./Pictures";
import { pictureOf } from "./pictureStore";

interface Marks {
  /** The numbers as text: the same for the same ones. */
  key: string;
  numbers: ReadonlySet<number>;
  pictures: ViewerPicture[];
}

const NONE: Marks = { key: "", numbers: new Set(), pictures: [] };
const MarksContext = createContext<Marks>(NONE);

/** Lets the text of a conversation open the pictures it names. */
export function PictureNames({
  sessionId,
  entries,
  children,
}: {
  sessionId: string;
  entries: ClaudeChatEntry[];
  children: ReactNode;
}) {
  // As text: most changes of a conversation bring no picture.
  const found = JSON.stringify(markedPictures(entries));
  const marks = useMemo((): Marks => {
    const marked = JSON.parse(found) as ReturnType<typeof markedPictures>;
    if (marked.length === 0) return NONE;
    const numbers = marked.map(({ number }) => number);
    return {
      key: numbers.join(),
      numbers: new Set(numbers),
      pictures: marked.map(({ entryId, file }) => ({
        filename: file.name,
        media_type: file.media_type ?? "image/png",
        load: () => pictureOf(sessionId, entryId, file.index),
      })),
    };
  }, [found, sessionId]);
  return <MarksContext.Provider value={marks}>{children}</MarksContext.Provider>;
}

/** Handlers for an element with marks in it. */
export function useMarkHandlers() {
  const { numbers, pictures } = useContext(MarksContext);
  const { open, menu } = usePictures();
  const at = (target: EventTarget) => {
    const mark = target instanceof HTMLElement ? target.closest<HTMLElement>("[data-picture-mark]") : null;
    const index = mark ? [...numbers].indexOf(Number(mark.dataset.pictureMark)) : -1;
    return mark && index >= 0 ? { mark, index } : null;
  };
  return {
    onClick: (e: MouseEvent<HTMLElement>) => {
      const found = at(e.target);
      if (found) open(pictures, found.index, found.mark);
    },
    onKeyDown: (e: KeyboardEvent<HTMLElement>) => {
      const found = e.key === "Enter" || e.key === " " ? at(e.target) : null;
      if (!found) return;
      e.preventDefault();
      open(pictures, found.index, found.mark);
    },
    onContextMenu: (e: MouseEvent<HTMLElement>) => {
      const found = at(e.target);
      if (found) menu(e, pictures, found.index);
    },
  };
}

/** What a person typed, with the people and the pictures it names. */
export function PersonText({ text }: { text: string }) {
  const { numbers } = useContext(MarksContext);
  const handlers = useMarkHandlers();
  const parts = cutAtMarks(text, numbers);
  if (!parts.some((part) => typeof part === "number")) return <TaggedText text={text} />;
  return (
    <span {...handlers}>
      {parts.map((part, i) =>
        typeof part === "string" ? (
          <TaggedText key={i} text={part} />
        ) : (
          <span key={i} className={styles.mark} role="button" tabIndex={0} data-picture-mark={part}>
            {`[Image #${part}]`}
          </span>
        ),
      )}
    </span>
  );
}

const NOBODY: TagPlugin = () => () => {};
const plugins = new WeakMap<TagPlugin, Map<string, TagPlugin>>();

function pluginFor(people: TagPlugin, { key, numbers }: Marks): TagPlugin {
  const forPeople = plugins.get(people) ?? new Map<string, TagPlugin>();
  plugins.set(people, forPeople);
  const known =
    forPeople.get(key) ??
    (() => {
      const tag = people();
      return (tree: Root) => {
        tag(tree);
        markPictures(tree, numbers, styles.mark);
      };
    });
  forPeople.set(key, known);
  return known;
}

/** The rehype plugin for the people and the pictures that Claude names. The
 *  same one as long as they are the same. */
export function useProsePlugin(): TagPlugin | null {
  const people = useTagPlugin();
  const marks = useContext(MarksContext);
  return marks.key ? pluginFor(people ?? NOBODY, marks) : people;
}
