#!/usr/bin/env bash
# Runs changelog.sh against a throwaway repository: bash .github/changelog_test.sh
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/changelog.sh"
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
cd "$repo"

expect() { # <what it fails with, or pass> <what is tried> <command...>
  local want=$1 what=$2 got=pass out
  shift 2
  out=$("$@" 2>&1) || got=$out
  [[ $got == *"$want"* ]] || { echo "$what: expected $want, got $got"; exit 1; }
  echo "ok: $what"
}

notes() { GITHUB_REF_NAME=$1 bash "$script" notes; }

printf '[workspace]\n[package]\nname = "game"\nversion = "0.3.0"\n[dependencies]\nserde = { version = "1.0" }\n' > Cargo.toml
printf '# Changelog\n\n## [0.3.0]\n\n- New.\n\n## [0.2.0]\n\n- Old.\n\n[0.3.0]: https://example.com\n' > CHANGELOG.md
expect pass "tag, version and section agree" notes v0.3.0
[ "$(notes v0.3.0 | grep .)" = "- New." ] || { echo "the notes are not just the section's"; exit 1; }
expect "The tag is" "tag of another version" notes v0.2.0
expect "The tag is" "tag without the v" notes 0.3.0
expect "The tag is" "tag that differs in the dots" notes v0x3y0
sed -i 's/^## \[0.3.0\]/## [0x3y0]/' CHANGELOG.md
expect "has no section" "section that differs in the dots" notes v0.3.0
printf '## [0.3.0]\n\n## [0.2.0]\n\n- Old.\n' > CHANGELOG.md
expect "has no section" "empty section" notes v0.3.0

git init -q -b main
git config user.name test
git config user.email test@example.com
mkdir src assets docs
touch src/main.rs assets/ship.png docs/design.md
git add .
git commit -qm base

pull_request() { # <labels> <changed files...>
  local labels=$1 file
  shift
  git checkout -q -B change main
  for file in "$@"; do echo changed >> "$file"; done
  git commit -qam change
  git checkout -q --detach main
  git merge -q --no-ff -m merge change
  LABELS=$labels bash "$script" pull-request
}

expect "add an entry" "src without the changelog" pull_request '[]' src/main.rs
expect "add an entry" "assets without the changelog" pull_request '[]' assets/ship.png
expect pass "src with the changelog" pull_request '[]' src/main.rs CHANGELOG.md
expect pass "only docs" pull_request '[]' docs/design.md
expect pass "src with the label" pull_request '["Core", "skip-changelog"]' src/main.rs
expect "add an entry" "src with another label" pull_request '["skip-changelog-not"]' src/main.rs
