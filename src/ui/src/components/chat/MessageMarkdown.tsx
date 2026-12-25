import {
  memo,
  useMemo,
  type ComponentPropsWithoutRef,
  type CSSProperties,
  type ReactElement,
} from "react";
import Markdown from "react-markdown";
import type { Components, ExtraProps } from "react-markdown";
import type { Pluggable } from "unified";
import {
  preprocessContent,
  MARKDOWN_COMPONENTS,
  MarkdownFileOpenContext,
  REHYPE_PLUGINS,
  REMARK_PLUGINS,
  safeUrlTransform,
} from "../../utils/markdown";
import { CodeBlockCollapsibleContext } from "./codeBlockCollapse";
import { MarkdownImage, MarkdownPictureSource } from "./MarkdownImage";
import { growingParts } from "../../utils/growingMarkdown";
import { recentParses, type Recent } from "../../utils/recentParses";
import styles from "./MessageMarkdown.module.css";

// Single shared component map. `MARKDOWN_COMPONENTS` covers `<a>`, `<pre>`,
// `<code>`, etc.; we layer `<img>` on top so relative-href images can be
// resolved against a workspace base path when a `<MarkdownImageBaseProvider>`
// wraps the renderer (FileViewer markdown preview), and pass through
// otherwise (chat).
/** A numbered list that starts where the text starts it, with room for its
 *  widest number. The numbers themselves are drawn by the stylesheet. */
function NumberedList({ node, children, start }: ComponentPropsWithoutRef<"ol"> & ExtraProps) {
  const first = Number(start ?? 1);
  const items = node?.children.filter((c) => c.type === "element" && c.tagName === "li").length ?? 0;
  const digits = String(first + Math.max(items, 1) - 1).length;
  const style = { "--ol-before": first - 1, "--ol-digits": Math.max(digits, 2) } as CSSProperties;
  return (
    <ol start={start} style={style}>
      {children}
    </ol>
  );
}

/** One with many columns scrolls by itself. */
function WideTable({ node: _node, ...rest }: ComponentPropsWithoutRef<"table"> & ExtraProps) {
  return (
    <div className={styles.tableScroll}>
      <table {...rest} />
    </div>
  );
}

const COMPONENTS: Components = {
  ...MARKDOWN_COMPONENTS,
  ol: NumberedList,
  table: WideTable,
  img: MarkdownImage,
  source: MarkdownPictureSource,
};

/** Its elements stand directly in the body, however many parts there are. */
const MarkdownPart = memo(function MarkdownPart({
  content,
  rehypePlugin,
  keep,
}: {
  content: string;
  rehypePlugin: Pluggable | null;
  keep: boolean;
}) {
  return useMemo(() => {
    const read = () => elementsOf(content, rehypePlugin);
    return keep ? keptFor(rehypePlugin).get(content, read) : read();
  }, [content, rehypePlugin, keep]);
});

function elementsOf(content: string, rehypePlugin: Pluggable | null): ReactElement {
  // A plain function without hooks: called here, its elements can be kept.
  return Markdown({
    remarkPlugins: REMARK_PLUGINS,
    rehypePlugins: rehypePlugin ? [...REHYPE_PLUGINS, rehypePlugin] : REHYPE_PLUGINS,
    components: COMPONENTS,
    urlTransform: safeUrlTransform,
    children: preprocessContent(content),
  });
}

// Reading Markdown is most of the work of going back to a chat, and its text
// is still the same.
const plain = recentParses<ReactElement>();
const withPlugin = new WeakMap<object, Recent<ReactElement>>();

function keptFor(plugin: Pluggable | null): Recent<ReactElement> {
  if (!plugin) return plain;
  let kept = withPlugin.get(plugin);
  if (!kept) withPlugin.set(plugin, (kept = recentParses()));
  return kept;
}

/**
 * Memoized markdown renderer. Same `content` ⇒ same React element, so both the
 * `preprocessContent` ANSI/callout pass and the `react-markdown` parse are
 * skipped on parent re-renders that don't change the text. For completed
 * messages this means render-once-and-done; for the live streaming subtree it
 * shields against unrelated store updates.
 *
 * The output is wrapped in a co-located `.body` class so per-element typography
 * (h1–h6, tables, code blocks, lists, etc.) travels with the component. Every
 * surface that renders `<MessageMarkdown>` — chat, Files-tab markdown preview,
 * markdown attachment cards — gets identical rendering without each consumer
 * having to re-declare the rules.
 */
export const MessageMarkdown = memo(function MessageMarkdown({
  content,
  onOpenFile,
  resolveFilePath,
  collapsibleCodeBlocks = false,
  growing = false,
  rehypePlugin = null,
}: {
  content: string;
  onOpenFile?: (path: string) => boolean;
  resolveFilePath?: (path: string) => string | null;
  collapsibleCodeBlocks?: boolean;
  /** It is being written: only what was added is read and drawn again. */
  growing?: boolean;
  /** One more, after what makes the HTML safe. The same one each time, or all
   *  of the text is read again. */
  rehypePlugin?: Pluggable | null;
}) {
  const parts = growing ? growingParts(content) : [content];
  let tree = (
    <div className={styles.body}>
      {parts.map((part, i) => (
        <MarkdownPart key={i} content={part} rehypePlugin={rehypePlugin} keep={!growing} />
      ))}
    </div>
  );
  if (collapsibleCodeBlocks) {
    tree = (
      <CodeBlockCollapsibleContext.Provider value={true}>
        {tree}
      </CodeBlockCollapsibleContext.Provider>
    );
  }
  if (!onOpenFile && !resolveFilePath) return tree;
  return (
    <MarkdownFileOpenContext.Provider
      value={{
        openFile: onOpenFile ?? (() => false),
        resolveFilePath,
      }}
    >
      {tree}
    </MarkdownFileOpenContext.Provider>
  );
});
