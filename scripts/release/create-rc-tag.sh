#!/usr/bin/env bash
# Create the annotated release-candidate tag for a commit.
# Usage: create-rc-tag.sh <vX.Y.Z-rc.N> <commit>
#
# The tag points at a commit made only for the tag: <commit> plus the bridge
# package.json version set to X.Y.Z-rc.N, with <commit> as its parent. A
# release-candidate CLI installs the bridge from this tag by Git URL and
# requires the two versions to be equal. No branch, index or working-tree file
# is changed, so develop keeps the released version.
# Needs a git identity (user.name / user.email). Prints the tagged commit.
set -euo pipefail

tag="${1:-}"
commit="${2:-}"
if [[ ! "${tag}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+-rc\.[0-9]+$ || -z "${commit}" ]]; then
  echo "usage: $0 <vX.Y.Z-rc.N> <commit>" >&2
  exit 2
fi
version="${tag#v}"
package="UnityCliBridge/Packages/unity-cli-bridge/package.json"

commit="$(git rev-parse --verify "${commit}^{commit}")"
if git rev-parse --verify --quiet "refs/tags/${tag}" >/dev/null; then
  echo "tag ${tag} already exists" >&2
  exit 1
fi

mode="$(git ls-tree "${commit}" -- "${package}" | cut -d' ' -f1)"
[[ -n "${mode}" ]] || { echo "${package} not found in ${commit}" >&2; exit 1; }

# The package version is the only `"version"` key in the file.
current="$(git show "${commit}:${package}")"
[[ "$(grep -c '"version"[[:space:]]*:' <<<"${current}")" == 1 ]] \
  || { echo "expected exactly one version key in ${package}" >&2; exit 1; }
updated="$(sed -E "s/(\"version\"[[:space:]]*:[[:space:]]*\")[^\"]*\"/\1${version}\"/" <<<"${current}")"
grep -q "\"version\"[[:space:]]*:[[:space:]]*\"${version}\"" <<<"${updated}" \
  || { echo "failed to set the version in ${package}" >&2; exit 1; }
blob="$(printf '%s\n' "${updated}" | git hash-object -w --stdin)"

index="$(mktemp)"
trap 'rm -f "${index}"' EXIT
export GIT_INDEX_FILE="${index}"
git read-tree "${commit}"
git update-index --cacheinfo "${mode},${blob},${package}"
tree="$(git write-tree)"
unset GIT_INDEX_FILE

tagged="$(git commit-tree "${tree}" -p "${commit}" -m "chore(release): ${tag}")"
git tag -a "${tag}" -m "${tag}" "${tagged}"
printf '%s\n' "${tagged}"
