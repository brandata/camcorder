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

python3 - "$version" <<'PY'
import json, re, sys
v = sys.argv[1]
def sub(path, pattern, repl, count):
    s = open(path).read()
    s, n = re.subn(pattern, repl, s, count=count, flags=re.M)
    assert n == count, f"{path}: expected {count} version line(s), found {n}"
    open(path, "w").write(s)
sub("package.json", r'^(  "version": )"[^"]+"', rf'\g<1>"{v}"', 1)
lock = json.load(open("package-lock.json"))
lock["version"] = lock["packages"][""]["version"] = v
open("package-lock.json", "w").write(json.dumps(lock, indent=2) + "\n")
for toml in ("src-tauri/Cargo.toml", "crates/camcore/Cargo.toml"):
    sub(toml, r'^version = "[^"]+"', f'version = "{v}"', 1)
sub("Cargo.lock", r'^(name = "(?:camcorder|camcore)"\nversion = )"[^"]+"', rf'\g<1>"{v}"', 2)
PY

git commit -qam "Release v$version"
git tag "v$version"
echo "Tagged v$version. Pushing; GitHub Actions takes about 20 minutes to build."
git push origin HEAD "v$version"
