#!/usr/bin/env bash
# Start a release: set the version everywhere, commit, tag, push the tag.
# GitHub Actions then builds signed installers into a draft release;
# publish the draft on GitHub to make it the update everyone gets.
#   tools/release.sh 0.2.0
set -euo pipefail
version="${1:?usage: tools/release.sh <version, e.g. 0.2.0>}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Version must look like 0.2.0" >&2; exit 1; }
cd "$(dirname "$0")/.."
[ -z "$(git status --porcelain)" ] || { echo "Commit or stash your changes first." >&2; exit 1; }
git rev-parse "v$version" >/dev/null 2>&1 && { echo "Tag v$version already exists." >&2; exit 1; }

sed -i.bak -E "0,/\"version\": \"[^\"]+\"/s//\"version\": \"$version\"/" package.json
sed -i.bak -E "0,/^version = \"[^\"]+\"/s//version = \"$version\"/" src-tauri/Cargo.toml crates/camcore/Cargo.toml
rm -f package.json.bak src-tauri/Cargo.toml.bak crates/camcore/Cargo.toml.bak
npm install --package-lock-only --silent
cargo update -w --offline 2>/dev/null || cargo update -w

git commit -qam "Release v$version"
git tag "v$version"
echo "Tagged v$version. Pushing; GitHub Actions takes about 20 minutes to build."
git push origin HEAD "v$version"
