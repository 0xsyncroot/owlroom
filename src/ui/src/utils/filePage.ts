/** How a file is shown other than as its source: as the text it formats, or
 *  as the web page it is. Null for all others. */
export function filePageKind(path: string): "markdown" | "html" | null {
  if (/\.(md|markdown|mdx)$/i.test(path)) return "markdown";
  return /\.html?$/i.test(path) ? "html" : null;
}
