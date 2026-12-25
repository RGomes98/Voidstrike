#!/usr/bin/env bash
# Keeps a release's tag, the version in Cargo.toml and CHANGELOG.md from drifting apart:
#   notes         prints the notes of the tag in $GITHUB_REF_NAME, and fails unless the three agree
#   pull-request  fails when the merge commit at HEAD changes the game but not CHANGELOG.md,
#                 unless $LABELS, a JSON list, has skip-changelog
set -euo pipefail

fail() {
  echo "$1" >&2
  exit 1
}

case "${1-}" in
  notes)
    version=$(python3 -c "import tomllib; print(tomllib.load(open('Cargo.toml', 'rb'))['package']['version'])")
    [ "$GITHUB_REF_NAME" = "v$version" ] || fail "The tag is $GITHUB_REF_NAME, but Cargo.toml has version $version"

    notes=$(awk -v v="$version" '/^## \[/ { on = index($0, "[" v "]") > 0; next } /^\[[0-9.]+\]: / { on = 0 } on' CHANGELOG.md)
    [[ $notes =~ [^[:space:]] ]] || fail "CHANGELOG.md has no section for $GITHUB_REF_NAME"
    printf '%s\n' "$notes"
    ;;
  pull-request)
    game=$(git diff --name-only HEAD^1 HEAD -- src assets)
    changelog=$(git diff --name-only HEAD^1 HEAD -- CHANGELOG.md)
    if [ -z "$game" ] || [ -n "$changelog" ] || jq -e 'index("skip-changelog")' <<< "$LABELS" > /dev/null; then
      exit 0
    fi
    fail "src/ or assets/ changed: add an entry to CHANGELOG.md, or the label skip-changelog"
    ;;
  *) fail "usage: $0 notes | pull-request" ;;
esac
