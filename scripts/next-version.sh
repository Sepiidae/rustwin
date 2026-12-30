#!/usr/bin/env bash
# Decide the next release version from Conventional Commit messages since the
# last vX.Y.Z tag.
#
#   feat!: / fix!: / "BREAKING CHANGE:" in body  -> major
#   feat:                                        -> minor
#   fix: / perf: / revert: (and any other commit) -> patch
#   only chore:/docs:/ci:/test:/style:/build:/refactor: -> no release
#
# Usage: next-version.sh [auto|patch|minor|major] [rev]
# Prints:  <next-version> <bump> <last-tag-or-none>   e.g. "0.2.0 minor v0.1.3"
# Prints nothing (exit 0) when there is nothing worth releasing.
set -euo pipefail

force="${1:-auto}"
rev="${2:-HEAD}"

last_tag=$(git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*' "$rev" 2>/dev/null || true)
if [[ -n "$last_tag" ]]; then
  base="${last_tag#v}"
  range="$last_tag..$rev"
else
  # First release: start from the version in Cargo.toml.
  base=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml)
  range="$rev"
fi
IFS=. read -r major minor patch <<<"$base"

bump=none
if [[ "$force" != auto ]]; then
  bump="$force"
else
  # Subjects and bodies, one record per commit, NUL separated.
  while IFS= read -r -d '' msg; do
    # git separates records with a newline, so every message after the
    # first starts with one: strip leading newlines before taking the subject.
    msg="${msg#"${msg%%[!$'\n']*}"}"
    subject=${msg%%$'\n'*}
    if [[ "$subject" =~ ^[a-z]+(\([^\)]*\))?!: ]] || grep -q '^BREAKING[ -]CHANGE:' <<<"$msg"; then
      bump=major; break
    elif [[ "$subject" =~ ^feat(\([^\)]*\))?: ]]; then
      bump=minor
    elif [[ "$subject" =~ ^(chore|docs|ci|test|style|build|refactor)(\([^\)]*\))?: ]]; then
      : # not user-facing
    elif [[ "$bump" == none ]]; then
      bump=patch
    fi
  done < <(git log --format='%B%x00' "$range" --no-merges)
fi

[[ "$bump" == none ]] && exit 0

if [[ -z "$last_tag" && "$force" == auto ]]; then
  # First release ships the current Cargo.toml version as-is.
  echo "$major.$minor.$patch $bump none"; exit 0
fi

case "$bump" in
  major) major=$((major + 1)); minor=0; patch=0 ;;
  minor) minor=$((minor + 1)); patch=0 ;;
  patch) patch=$((patch + 1)) ;;
  *) echo "unknown bump: $bump" >&2; exit 2 ;;
esac
echo "$major.$minor.$patch $bump ${last_tag:-none}"
