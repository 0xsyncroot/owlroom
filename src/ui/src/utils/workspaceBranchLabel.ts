/**
 * The branch line under a workspace's name, or `null` when it would only
 * repeat the name: worktree branches are made as `<prefix>/<name>`, so most
 * rows would otherwise say the same thing twice.
 */
export function workspaceBranchLabel(name: string, branch: string | null | undefined): string | null {
  if (!branch) return null;
  return branch === name || branch.endsWith(`/${name}`) ? null : branch;
}

/** Tooltip for a workspace's name: the whole name, then the whole branch. */
export function workspaceNameTitle(name: string, branch: string | null | undefined): string {
  return branch && branch !== name ? `${name}\n${branch}` : name;
}
