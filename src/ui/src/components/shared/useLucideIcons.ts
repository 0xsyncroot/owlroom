import { useEffect, useSyncExternalStore, type ComponentType } from "react";

type IconMap = Record<string, ComponentType<{ size?: number; className?: string }>>;

const NONE: IconMap = {};
const listeners = new Set<() => void>();
let map: IconMap | null = null;
let loading = false;

function load(): void {
  if (map || loading) return;
  loading = true;
  void import("./lucideMap")
    .then(({ icons }) => (map = icons))
    .catch((error) => {
      // Then a project shows the icon's name.
      console.error("Failed to load the project icons:", error);
      map = NONE;
    })
    .finally(() => listeners.forEach((tell) => tell()));
}

function subscribe(tell: () => void): () => void {
  listeners.add(tell);
  return () => listeners.delete(tell);
}

/** The icons by name like `ChartArea`; null while they load. */
export function useLucideIcons(): IconMap | null {
  const icons = useSyncExternalStore(subscribe, () => map);
  useEffect(load, []);
  return icons;
}

/** `chart-area` → `ChartArea` */
export function lucideName(icon: string): string {
  return icon
    .trim()
    .toLowerCase()
    .split("-")
    .filter(Boolean)
    .map((s) => s.charAt(0).toUpperCase() + s.slice(1))
    .join("");
}
