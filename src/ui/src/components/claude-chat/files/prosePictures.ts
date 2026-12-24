import { base64ToBytes } from "../../../utils/base64";
import type { ViewerPicture } from "../../chat/AttachmentLightbox";

/** A picture that is part of the page itself. A web address stays a link's
 *  matter: the app doesn't load from there. */
export function pictureOfUrl(url: string, name: string): ViewerPicture | null {
  const [, type, base64, data] = /^data:(image\/[\w.+-]+)[^,]*?(;base64)?,(.*)$/s.exec(url) ?? [];
  if (!type) return null;
  return {
    filename: name || `image.${type.replace("image/", "").replace("+xml", "")}`,
    media_type: type,
    load: async () => new Blob([base64 ? base64ToBytes(data) : decodeURIComponent(data)], { type }),
  };
}

/** The pictures in what Claude wrote, and which one of them `target` is. */
export function picturesIn(
  prose: HTMLElement,
  target: EventTarget,
): { pictures: ViewerPicture[]; at: number } | null {
  if (!(target instanceof HTMLImageElement) || target.closest("a[href]")) return null;
  const pictures: ViewerPicture[] = [];
  let at = -1;
  for (const img of prose.querySelectorAll("img")) {
    const picture = pictureOfUrl(img.src, img.alt);
    if (!picture) continue;
    if (img === target) at = pictures.length;
    pictures.push(picture);
  }
  return at < 0 ? null : { pictures, at };
}
