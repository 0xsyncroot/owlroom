#!/usr/bin/env bash
# Print the section of CHANGELOG.md for one version, without its heading.
# Usage: .github/scripts/release-notes.sh 0.31.0
set -euo pipefail

version="${1:?usage: release-notes.sh <version>}"
changelog="$(dirname "$0")/../../CHANGELOG.md"

# The heading is "## 0.31.0", with or without a date behind it.
notes="$(awk -v version="$version" '
  /^## / { inside = ($2 == version); next }
  inside
' "$changelog")"

if [ -z "${notes//[[:space:]]/}" ]; then
  echo "CHANGELOG.md has no text under \"## $version\"" >&2
  exit 1
fi
printf '%s\n' "$notes" | sed '/./,$!d'
