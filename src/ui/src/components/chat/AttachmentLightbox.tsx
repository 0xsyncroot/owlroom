import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { createPortal } from "react-dom";
import { isMacHotkeyPlatform } from "../../hotkeys/platform";
import { copyAttachmentToClipboard, downloadAttachment } from "../../utils/attachmentDownload";
import { viewportToFixed } from "../../utils/zoom";
import { toBase64 } from "../claude-chat/files/chatFiles";
import { fitted, kept, zoomed, ZOOM_STEP, type Placement, type Size } from "../claude-chat/files/pictureZoom";
import { Icon, LoadingLabel, type IconName } from "../ui";
import styles from "./AttachmentLightbox.module.css";

/** A picture the viewer can show, loaded when its turn comes. */
export interface ViewerPicture {
  filename: string;
  media_type: string;
  load: () => Promise<Blob>;
}

/** Copy the picture itself, so that it can be pasted into another program. */
export async function copyPicture(picture: ViewerPicture): Promise<void> {
  await copyAttachmentToClipboard(await withBytes(picture));
}

/** Asks where to; nothing happens when the person cancels. */
export async function savePicture(picture: ViewerPicture): Promise<void> {
  await downloadAttachment(await withBytes(picture));
}

async function withBytes(picture: ViewerPicture) {
  const blob = await picture.load();
  return {
    filename: picture.filename,
    media_type: blob.type || picture.media_type,
    data_base64: await toBase64(blob),
  };
}

interface AttachmentLightboxProps {
  pictures: ViewerPicture[];
  /** Which one to begin with. */
  start?: number;
  /** Element to return focus to on close — typically the originating <img>. */
  returnFocusTo?: HTMLElement | null;
  onClose: () => void;
  /** Right-click handler for the shown picture. */
  onContextMenu?: (e: ReactMouseEvent, picture: ViewerPicture) => void;
  /** Something lies over it, like its menu, and has the keyboard. */
  covered?: boolean;
}

/**
 * Pure focus-trap decision: which of `targets` gets the focus with Tab, or
 * null when there are none. From outside it goes to the first.
 */
export function nextFocusTarget(
  active: Element | null,
  shift: boolean,
  targets: readonly HTMLElement[],
): HTMLElement | null {
  const at = targets.findIndex((target) => target === active);
  if (at < 0) return targets[0] ?? null;
  return targets[(at + (shift ? -1 : 1) + targets.length) % targets.length];
}

/**
 * Pure: should a mousedown on the overlay dismiss the lightbox? Yes iff the
 * click lands on the backdrop element itself, not on a descendant.
 */
export function isBackdropDismiss(
  target: EventTarget | null,
  backdrop: HTMLElement | null,
): boolean {
  return target !== null && target === backdrop;
}

/**
 * Pure: should the viewer give this picture a size of its own? SVGs with only
 * a viewBox have no intrinsic pixel dimensions. A floor for all of them saves
 * parsing the markup. Raster types always have their size, and tiny pixel art
 * must not be blown up.
 */
export function needsSvgFallbackSize(mediaType: string): boolean {
  return mediaType === "image/svg+xml";
}

const SVG_SIZE = 480;

function sizeOf(img: HTMLImageElement, mediaType: string): Size {
  const { naturalWidth: width, naturalHeight: height } = img;
  if (!needsSvgFallbackSize(mediaType)) return { width, height };
  const longer = Math.max(width, height);
  if (longer === 0) return { width: SVG_SIZE, height: SVG_SIZE };
  const grow = Math.max(1, SVG_SIZE / longer);
  return { width: width * grow, height: height * grow };
}

const COPIED_MS = 1500;

/** Pictures over the whole window: zoom, move, step through, copy, save. */
export function AttachmentLightbox({
  pictures,
  start = 0,
  returnFocusTo,
  onClose,
  onContextMenu,
  covered = false,
}: AttachmentLightboxProps) {
  const { t } = useTranslation("chat");
  const backdropRef = useRef<HTMLDivElement>(null);
  const closeBtnRef = useRef<HTMLButtonElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState(start);
  const picture = pictures[Math.min(at, pictures.length - 1)];

  const [shown, setShown] = useState<{ of: ViewerPicture; url: string | null } | null>(null);
  useEffect(() => {
    let url: string | null = null;
    let gone = false;
    picture.load().then(
      (blob) => {
        if (gone) return;
        url = URL.createObjectURL(blob);
        setShown({ of: picture, url });
      },
      (error) => {
        console.error("Failed to load picture:", error);
        if (!gone) setShown({ of: picture, url: null });
      },
    );
    return () => {
      gone = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [picture]);
  const loaded = shown?.of === picture ? shown : null;

  // The picture's own size, the room for it, and where it lies in it: null
  // while it fits by itself.
  const [measured, setMeasured] = useState<{ url: string; size: Size } | null>(null);
  const size = loaded?.url && measured?.url === loaded.url ? measured.size : null;
  const [room, setRoom] = useState<Size>({ width: 0, height: 0 });
  const [moved, setMoved] = useState<Placement | null>(null);
  const place = size && (moved ? kept(moved, size, room) : fitted(size, room));
  useLayoutEffect(() => {
    const stage = stageRef.current;
    if (!stage) return;
    const measure = () => setRoom({ width: stage.clientWidth, height: stage.clientHeight });
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(stage);
    return () => observer.disconnect();
  }, []);

  const step = (by: -1 | 1) => {
    if (pictures.length < 2) return;
    setAt((now) => (now + by + pictures.length) % pictures.length);
    setMoved(null);
    setDone(null);
  };
  const zoomTo = (scale: number, point?: { x: number; y: number }) => {
    if (!size || !place) return;
    const next = zoomed(place, scale, size, room, point);
    setMoved(next.scale === fitted(size, room).scale ? null : next);
  };
  const zoomBy = (factor: number) => place && zoomTo(place.scale * factor);
  const toggleSize = (point?: { x: number; y: number }) =>
    size && place && zoomTo(place.scale === fitted(size, room).scale ? 1 : 0, point);

  const [done, setDone] = useState<"copied" | "copy-failed" | "save-failed" | null>(null);
  useEffect(() => {
    if (done !== "copied") return;
    const timer = setTimeout(() => setDone(null), COPIED_MS);
    return () => clearTimeout(timer);
  }, [done]);
  const copy = () => {
    copyPicture(picture).then(
      () => setDone("copied"),
      (error) => {
        console.error("Failed to copy picture:", error);
        setDone("copy-failed");
      },
    );
  };
  const save = () => {
    setDone(null);
    savePicture(picture).catch((error) => {
      console.error("Failed to save picture:", error);
      setDone("save-failed");
    });
  };

  // Focus the close button on open, restore to the trigger on close.
  useEffect(() => {
    const previouslyFocused = returnFocusTo ?? null;
    closeBtnRef.current?.focus();
    return () => previouslyFocused?.focus?.();
  }, [returnFocusTo]);

  // In the capture phase, so that nothing underneath gets the key as well.
  const onKey = (e: KeyboardEvent) => {
    if (covered) return;
    const mod = isMacHotkeyPlatform() ? e.metaKey : e.ctrlKey;
    const handled = (() => {
      if (e.key === "Escape") return onClose();
      if (e.key === "Tab") {
        const buttons = backdropRef.current?.querySelectorAll<HTMLElement>("button") ?? [];
        return nextFocusTarget(document.activeElement, e.shiftKey, Array.from(buttons))?.focus();
      }
      if (mod) return e.key.toLowerCase() === "c" ? copy() : false;
      if (e.key === "ArrowLeft") return step(-1);
      if (e.key === "ArrowRight") return step(1);
      if (e.key === "+" || e.key === "=") return zoomBy(ZOOM_STEP);
      if (e.key === "-") return zoomBy(1 / ZOOM_STEP);
      if (e.key === "0") return setMoved(null);
      return false;
    })();
    if (handled !== false) e.preventDefault();
    e.stopPropagation();
  };
  const onKeyRef = useRef(onKey);
  useLayoutEffect(() => {
    onKeyRef.current = onKey;
  });
  useEffect(() => {
    const listen = (e: KeyboardEvent) => onKeyRef.current(e);
    window.addEventListener("keydown", listen, true);
    return () => window.removeEventListener("keydown", listen, true);
  }, []);

  /** Where the pointer is, measured from the middle of the stage. */
  const pointOf = useCallback((e: { clientX: number; clientY: number }) => {
    const box = stageRef.current!.getBoundingClientRect();
    return viewportToFixed(
      e.clientX - (box.left + box.width / 2),
      e.clientY - (box.top + box.height / 2),
    );
  }, []);

  // React listens to the wheel passively, and then it would scroll the page.
  const onWheel = (e: WheelEvent) => {
    e.preventDefault();
    if (place && e.deltaY) zoomTo(place.scale * (e.deltaY < 0 ? ZOOM_STEP : 1 / ZOOM_STEP), pointOf(e));
  };
  const onWheelRef = useRef(onWheel);
  useLayoutEffect(() => {
    onWheelRef.current = onWheel;
  });
  useEffect(() => {
    const backdrop = backdropRef.current;
    const listen = (e: WheelEvent) => onWheelRef.current(e);
    backdrop?.addEventListener("wheel", listen, { passive: false });
    return () => backdrop?.removeEventListener("wheel", listen);
  }, []);

  const drag = useRef<{ from: { x: number; y: number }; place: Placement } | null>(null);
  const onPointerDown = (e: ReactPointerEvent<HTMLImageElement>) => {
    if (e.button !== 0 || !place) return;
    drag.current = { from: pointOf(e), place };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const onPointerMove = (e: ReactPointerEvent<HTMLImageElement>) => {
    if (!drag.current || !size || !moved) return;
    const { from, place: before } = drag.current;
    const to = pointOf(e);
    setMoved(kept({ ...before, x: before.x + to.x - from.x, y: before.y + to.y - from.y }, size, room));
  };

  const mod = isMacHotkeyPlatform() ? "⌘" : "Ctrl+";
  const overlay = (
    <div
      ref={backdropRef}
      className={styles.backdrop}
      role="dialog"
      aria-modal="true"
      aria-label={picture.filename}
      onMouseDown={(e) => {
        if (isBackdropDismiss(e.target, backdropRef.current) || e.target === stageRef.current) onClose();
      }}
      data-testid="attachment-lightbox"
    >
      <div className={styles.name}>
        <span className={styles.filename}>{picture.filename}</span>
        {pictures.length > 1 && (
          <span className={styles.count}>
            {at + 1} / {pictures.length}
          </span>
        )}
      </div>
      <div className={styles.tools} role="toolbar" aria-label={t("viewer_actions")}>
        <Tool icon={done === "copied" ? "check" : "copy"} label={t("attachment_menu_copy_Image")} keys={`${mod}C`} onClick={copy} />
        <Tool icon="save" label={t("viewer_save")} onClick={save} />
        <Tool icon="zoom-out" label={t("editor_menu_view_zoom_out")} keys="−" onClick={() => zoomBy(1 / ZOOM_STEP)} />
        <span className={styles.percent}>{place ? `${Math.round(place.scale * 100)}%` : ""}</span>
        <Tool icon="zoom-in" label={t("editor_menu_view_zoom_in")} keys="+" onClick={() => zoomBy(ZOOM_STEP)} />
        <Tool ref={closeBtnRef} icon="close" label={t("attachment_close_lightbox")} keys="Esc" onClick={onClose} />
      </div>
      <div ref={stageRef} className={styles.stage}>
        {loaded?.url && (
          <img
            src={loaded.url}
            alt={picture.filename}
            className={styles.image}
            data-movable={(moved && place && place.scale > fitted(size!, room).scale) || undefined}
            style={
              size && place
                ? {
                    width: size.width * place.scale,
                    height: size.height * place.scale,
                    transform: `translate(calc(-50% + ${place.x}px), calc(-50% + ${place.y}px))`,
                  }
                : { visibility: "hidden" }
            }
            draggable={false}
            onLoad={(e) => setMeasured({ url: loaded.url!, size: sizeOf(e.currentTarget, picture.media_type) })}
            onError={() => setShown({ of: picture, url: null })}
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={() => (drag.current = null)}
            onPointerCancel={() => (drag.current = null)}
            onDoubleClick={(e) => toggleSize(pointOf(e))}
            onContextMenu={onContextMenu && ((e) => onContextMenu(e, picture))}
          />
        )}
        {!loaded && <div className={styles.message}><LoadingLabel /></div>}
        {loaded && !loaded.url && (
          <div className={styles.message} role="alert">
            {t("files_failed")}
          </div>
        )}
      </div>
      {pictures.length > 1 && (
        <>
          <Tool className={styles.previous} icon="chevron-left" label={t("viewer_previous")} keys="←" onClick={() => step(-1)} />
          <Tool className={styles.next} icon="chevron-right" label={t("viewer_next")} keys="→" onClick={() => step(1)} />
        </>
      )}
      <div className={styles.done} role="status" data-shown={done !== null || undefined}>
        {done === "copied" && t("message_copied")}
        {done === "copy-failed" && t("viewer_copy_failed")}
        {done === "save-failed" && t("viewer_save_failed")}
      </div>
    </div>
  );

  return typeof document === "undefined" ? overlay : createPortal(overlay, document.body);
}

function Tool({
  icon,
  label,
  keys,
  className,
  onClick,
  ref,
}: {
  icon: IconName;
  label: string;
  keys?: string;
  className?: string;
  onClick: () => void;
  ref?: React.Ref<HTMLButtonElement>;
}) {
  return (
    <button
      ref={ref}
      type="button"
      className={className ? `${styles.tool} ${className}` : styles.tool}
      aria-label={label}
      title={keys ? `${label} (${keys})` : label}
      onClick={onClick}
    >
      <Icon name={icon} />
    </button>
  );
}
