#!/usr/bin/env bash
# Print the next release-candidate tag for a version: v<version>-rc.<n>.
# Usage: next-rc-tag.sh <version>
#   <version> is the plain X.Y.Z from Cargo.toml.
#   <n> is one more than the highest existing v<version>-rc.<n> tag in the
#   current repository (1 when there is none). Fetch tags before calling.
set -euo pipefail

version="${1:-}"
if [[ ! "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "usage: $0 <X.Y.Z>" >&2
  exit 2
fi

prefix="v${version}-rc."
highest=0
while IFS= read -r tag; do
  number="${tag#"${prefix}"}"
  [[ "${tag}" == "${prefix}"* && "${number}" =~ ^[0-9]+$ ]] || continue
  number=$((10#${number}))
  if (( number > highest )); then
    highest="${number}"
  fi
done < <(git tag --list "${prefix}*")

printf '%s%s\n' "${prefix}" "$((highest + 1))"
