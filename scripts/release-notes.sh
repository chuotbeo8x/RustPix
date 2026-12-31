#!/usr/bin/env bash
# Prints the CHANGELOG.md section of one version, for the GitHub release page.
# Usage: ./scripts/release-notes.sh 0.3.0
set -euo pipefail

version="${1:?Usage: release-notes.sh <version>}"
cd "$(dirname "$0")/.."

notes="$(awk -v version="$version" '
  /^## / { found = ($2 == version); next }
  /^\[Compare all versions/ { found = 0 }
  found { print }
' CHANGELOG.md)"

if [[ -z "${notes//[[:space:]]/}" ]]; then
  echo "CHANGELOG.md has no notes for version $version." >&2
  exit 1
fi
printf '%s\n' "$notes"
