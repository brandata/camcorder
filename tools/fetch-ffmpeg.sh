#!/usr/bin/env bash
# Download self-contained ffmpeg + ffprobe for one platform and place them where
# Tauri expects sidecars: src-tauri/binaries/<name>-<target-triple>[.exe].
# Refuses builds that lack what the app needs (drawtext, libx264, bwdif).
#
# Usage: tools/fetch-ffmpeg.sh <target-triple>
#   x86_64-pc-windows-msvc | x86_64-unknown-linux-gnu | aarch64-apple-darwin | x86_64-apple-darwin
set -euo pipefail
triple="${1:?target triple}"
cd "$(dirname "$0")/.."
out=src-tauri/binaries
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

btbn=https://github.com/BtbN/FFmpeg-Builds/releases/download/latest
# Newest stable (nX.Y) build for a platform, e.g. ffmpeg-n9.1-latest-win64-gpl-9.1.zip
btbn_asset() {
  curl -fsSL https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest |
    grep -oE "ffmpeg-n[0-9.]+-latest-$1-gpl-[0-9.]+\\.$2" | sort -uV | tail -1
}
case "$triple" in
  x86_64-pc-windows-msvc)
    curl -fsSL "$btbn/$(btbn_asset win64 zip)" -o "$work/f.zip"
    unzip -q -j "$work/f.zip" '*/bin/ffmpeg.exe' '*/bin/ffprobe.exe' -d "$work"
    ext=.exe ;;
  x86_64-unknown-linux-gnu)
    curl -fsSL "$btbn/$(btbn_asset linux64 tar.xz)" -o "$work/f.tar.xz"
    tar -xJf "$work/f.tar.xz" -C "$work" --strip-components=2 --wildcards '*/bin/ffmpeg' '*/bin/ffprobe'
    ext= ;;
  aarch64-apple-darwin | x86_64-apple-darwin)
    arch=$([ "$triple" = aarch64-apple-darwin ] && echo arm64 || echo amd64)
    for tool in ffmpeg ffprobe; do
      curl -fsSL "https://ffmpeg.martin-riedl.de/redirect/latest/macos/$arch/release/$tool.zip" -o "$work/$tool.zip"
      unzip -q -o "$work/$tool.zip" -d "$work"
    done
    ext= ;;
  *) echo "unknown target $triple" >&2; exit 1 ;;
esac

for tool in ffmpeg ffprobe; do
  install -m 755 "$work/$tool$ext" "$out/$tool-$triple$ext"
done

# Only check what we can execute on this machine.
if "$out/ffmpeg-$triple$ext" -hide_banner -version >/dev/null 2>&1; then
  filters=$("$out/ffmpeg-$triple$ext" -hide_banner -filters)
  encoders=$("$out/ffmpeg-$triple$ext" -hide_banner -encoders)
  for need in drawtext bwdif; do grep -q " $need " <<<"$filters" || { echo "ffmpeg lacks $need" >&2; exit 1; }; done
  grep -q libx264 <<<"$encoders" || { echo "ffmpeg lacks libx264" >&2; exit 1; }
  echo "ffmpeg for $triple OK: $("$out/ffmpeg-$triple$ext" -hide_banner -version | head -1)"
fi
