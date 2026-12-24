import { lucideName, useLucideIcons } from "./useLucideIcons";

interface RepoIconProps {
  icon: string;
  size?: number;
  className?: string;
}

export function RepoIcon({ icon, size = 14, className }: RepoIconProps) {
  const icons = useLucideIcons();
  // The room it will take, so that nothing moves when it comes.
  if (!icons) return <svg width={size} height={size} className={className} aria-hidden="true" />;

  const LucideIcon = icons[lucideName(icon)];
  if (LucideIcon) {
    return <LucideIcon size={size} className={className} />;
  }
  return <span className={className}>{icon}</span>;
}
