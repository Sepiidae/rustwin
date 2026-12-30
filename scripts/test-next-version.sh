#!/usr/bin/env bash
# Exercises next-version.sh against throwaway git repos.
set -euo pipefail
script="$(cd "$(dirname "$0")" && pwd)/next-version.sh"

# Git hooks (e.g. pre-push, via scripts/check.sh) run with GIT_DIR and friends
# pointing at the real repository, which would make every git command below
# act on it. Clear them so the throwaway repos are used.
# shellcheck disable=SC2046
unset $(git rev-parse --local-env-vars)
fail=0

repo() {
  cd "$(mktemp -d)"
  git init -q -b main
  # Never touch a real repository.
  if [[ "$(git rev-parse --show-toplevel)" != "$(pwd -P)" ]]; then
    echo "refusing to run: git is not using the temporary repo" >&2
    exit 1
  fi
  git config user.email t@example.com; git config user.name t; git config commit.gpgsign false
  printf '[workspace.package]\nversion = "%s"\n' "$1" > Cargo.toml
  git add . && git commit -qm "chore: init"
}
commit() { git commit -q --allow-empty -m "$1"; }
expect() {
  local got; got=$("$script" "${2:-auto}")
  if [[ "$got" == "$1" ]]; then echo "ok   - $3"; else echo "FAIL - $3: expected '$1' got '$got'"; fail=1; fi
}

repo 0.1.0;               expect "" auto "only chores: no release"
commit "fix: crash";      expect "0.1.0 patch none" auto "first release uses Cargo version"
git tag v0.1.0
commit "docs: readme";    expect "" auto "docs only after tag: no release"
commit "fix(menu): esc";  expect "0.1.1 patch v0.1.0" auto "fix -> patch"
commit "feat: hotkey";    expect "0.2.0 minor v0.1.0" auto "feat -> minor"
commit "feat!: new cfg";  expect "1.0.0 major v0.1.0" auto "breaking (!) -> major"
expect "1.0.0 major v0.1.0" major "forced major"

repo 1.0.0; commit "fix: a"; git tag v1.4.2
commit "fix: b";                        expect "1.4.3 patch v1.4.2" auto "1.x fix -> patch"
commit "feat(explorer): previews";      expect "1.5.0 minor v1.4.2" auto "1.x feat -> minor"
git commit -q --allow-empty -m "refactor: x" -m "BREAKING CHANGE: config moved"
                                        expect "2.0.0 major v1.4.2" auto "BREAKING CHANGE footer -> major"
commit "Update thing";                  expect "2.0.0 major v1.4.2" auto "non-conventional doesn't lower bump"

repo 1.0.0; git tag v1.0.0; commit "Tweak spacing"
expect "1.0.1 patch v1.0.0" auto "non-conventional commit -> patch"

# Older commits count too, not just the newest (v0.1.1 shipped as a patch
# because only the newest subject was parsed correctly).
repo 0.1.0; git tag v0.1.0
commit "feat(release): installer"; commit "docs: manual"; commit "ci: fix notes"
expect "0.2.0 minor v0.1.0" auto "feat followed by docs/ci -> minor"
commit "feat!: new settings"; commit "chore: tidy"
expect "1.0.0 major v0.1.0" auto "breaking change before newer commits -> major"
exit $fail
