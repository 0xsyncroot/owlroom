import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../../../stores/useAppStore";
import {
  AttachmentLightbox,
  copyPicture,
  savePicture,
  type ViewerPicture,
} from "../../chat/AttachmentLightbox";
import { ContextMenu, type ContextMenuItem } from "../../shared/ContextMenu";
import { Icon } from "../../ui";

interface PicturesApi {
  /** Show one of these over the window. */
  open: (pictures: ViewerPicture[], at: number, from: HTMLElement | null) => void;
  /** The menu of one of these. */
  menu: (e: MouseEvent<HTMLElement>, pictures: ViewerPicture[], at: number) => void;
}

const PicturesContext = createContext<PicturesApi>({ open: () => {}, menu: () => {} });

export const usePictures = () => useContext(PicturesContext);

interface Shown {
  pictures: ViewerPicture[];
  at: number;
  from: HTMLElement | null;
}

/** The viewer and the menu for every picture of a conversation. */
export function Pictures({ children }: { children: ReactNode }) {
  const { t } = useTranslation(["chat", "common"]);
  const addToast = useAppStore((s) => s.addToast);
  const [viewer, setViewer] = useState<Shown | null>(null);
  const [menu, setMenu] = useState<(Shown & { x: number; y: number; inViewer: boolean }) | null>(null);

  const open = useCallback<PicturesApi["open"]>(
    (pictures, at, from) => setViewer({ pictures, at, from }),
    [],
  );
  const showMenu = useCallback(
    (e: MouseEvent, shown: Shown, inViewer: boolean) => {
      e.preventDefault();
      e.stopPropagation();
      setMenu({ ...shown, x: e.clientX, y: e.clientY, inViewer });
    },
    [],
  );
  const api = useMemo<PicturesApi>(
    () => ({
      open,
      menu: (e, pictures, at) => showMenu(e, { pictures, at, from: e.currentTarget }, false),
    }),
    [open, showMenu],
  );

  const items = (shown: NonNullable<typeof menu>): ContextMenuItem[] => {
    const picture = shown.pictures[shown.at];
    const act = (what: (picture: ViewerPicture) => Promise<void>, failed: string) => () =>
      what(picture).catch((error) => {
        console.error(failed, error);
        addToast(failed);
      });
    return [
      ...(shown.inViewer
        ? []
        : [
            {
              label: t("common:open"),
              icon: <Icon name="show" />,
              onSelect: () => open(shown.pictures, shown.at, shown.from),
            },
          ]),
      {
        label: t("attachment_menu_copy_Image"),
        icon: <Icon name="copy" />,
        onSelect: act(copyPicture, t("viewer_copy_failed")),
      },
      {
        label: t("viewer_save"),
        icon: <Icon name="save" />,
        onSelect: act(savePicture, t("viewer_save_failed")),
      },
    ];
  };

  return (
    <PicturesContext.Provider value={api}>
      {children}
      {viewer && (
        <AttachmentLightbox
          pictures={viewer.pictures}
          start={viewer.at}
          returnFocusTo={viewer.from}
          covered={menu !== null}
          onClose={() => setViewer(null)}
          onContextMenu={(e, picture) =>
            showMenu(e, { pictures: [picture], at: 0, from: null }, true)
          }
        />
      )}
      {menu && <ContextMenu x={menu.x} y={menu.y} items={items(menu)} onClose={() => setMenu(null)} />}
    </PicturesContext.Provider>
  );
}
