#!/usr/bin/env bash
# Run a command inside the `tauri-dev` Distrobox with the shared Rust toolchain.
# Usage: tools/dev.sh npm run tauri dev
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
exec distrobox enter tauri-dev -- bash -c '
  cd "$1"; shift
  export PATH="$(ls -d "$HOME"/.rustup/toolchains/stable-*/ | head -1)bin:$PATH"
  # The container has no ffmpeg with libx264; borrow the host one for development.
  if ! command -v ffmpeg >/dev/null; then
    export CAMCORE_FFMPEG="$PWD/tools/host-ffmpeg/ffmpeg" CAMCORE_FFPROBE="$PWD/tools/host-ffmpeg/ffprobe"
  fi
  exec "$@"' _ "$repo" "$@"
