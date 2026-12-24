import { readImage, readText } from "@tauri-apps/plugin-clipboard-manager";

/** The picture on the clipboard, or null when there is none. */
async function clipboardPicture(): Promise<File | null> {
  const image = await readImage().catch(() => null);
  if (!image) return null;
  const { width, height } = await image.size();
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const pixels = new ImageData(new Uint8ClampedArray(await image.rgba()), width, height);
  canvas.getContext("2d")?.putImageData(pixels, 0, 0);
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/png"));
  return blob && new File([blob], "image.png", { type: "image/png" });
}

/** Paste as the keyboard does, for a menu: a web page can't press the keys. */
export async function pasteInto(target: HTMLTextAreaElement): Promise<void> {
  const text = await readText().catch(() => "");
  const data = new DataTransfer();
  if (text) data.setData("text/plain", text);
  else {
    const picture = await clipboardPicture();
    if (!picture) return;
    data.items.add(picture);
  }
  target.focus();
  const paste = new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true });
  // What takes a paste apart, like a long one, has said so. Else it is typed,
  // so that undo knows it.
  if (target.dispatchEvent(paste) && text) document.execCommand("insertText", false, text);
}
