import { lazy, Suspense } from "react";
import { useAppStore } from "../../stores/useAppStore";

// All dialogs are one file, loaded when the first one opens.
const OpenModal = lazy(() => import("./OpenModal").then((m) => ({ default: m.OpenModal })));

export function ModalRouter() {
  const isOpen = useAppStore((s) => s.activeModal !== null);
  return (
    <Suspense fallback={null}>
      {isOpen && <OpenModal />}
    </Suspense>
  );
}
