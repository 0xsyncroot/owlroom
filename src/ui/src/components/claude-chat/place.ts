/** The last part of a path, of this system or another. */
export function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

export function fileManager(): "explorer" | "finder" | "files" {
  const { platform } = document.documentElement.dataset;
  return platform === "windows" ? "explorer" : platform === "mac" ? "finder" : "files";
}

const SITES: Record<string, string> = {
  "github.com": "GitHub",
  "gitlab.com": "GitLab",
  "bitbucket.org": "Bitbucket",
  "dev.azure.com": "Azure DevOps",
};

/** What people call the site of a web address. */
export function siteName(url: string): string {
  const host = URL.parse(url)?.hostname ?? url;
  return SITES[host] ?? host;
}
