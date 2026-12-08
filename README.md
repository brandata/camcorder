# Camcorder

A desktop app for home videos from tape-era and early digital camcorders.
Plug the camera in, click **Import**, and get every clip copied safely, sorted
by day, and stamped with the date and time in the corner the way the camera
used to show it.

Runs on Windows, macOS and Linux. **To install it, see
[docs/INSTALL.md](docs/INSTALL.md)** and the [Releases](../../releases) page.

## What it does

- **Import:** finds a connected camera by itself and shows how many clips are
  new. Each file is copied, re-read and compared with its fingerprint (BLAKE3)
  before it's kept. Clips already imported, or deleted on purpose, are skipped.
- **Date stamp:** deinterlaces the footage, fixes the pixel shape, and draws a
  retro date (and optionally a ticking clock) in the bottom-left corner. The
  time comes from the camera's own clock data, not from file dates. Clips
  shot in 16:9 come out widescreen even though the video stream says 4:3
  (the camera's `.MOI` file has the real shape). Choose
  between a few styles; changing style offers to re-stamp the library.
- **Browse:** clips by day or on a year-at-a-glance calendar, with a player.
- **Groups and joining:** group days or date ranges (a trip, a holiday) and
  join them into one video file.
- **Delete:** clips or whole days go to the system Trash, never deleted for
  good, and later imports remember to skip them.
- **Backup:** copies the library to a folder on another drive. It only adds
  and updates, never deletes, and won't overwrite a good copy with a damaged
  one. When the backup drive is plugged in, the app offers to catch up.
- **Check library:** re-reads every original and compares it with the
  fingerprint taken at import. Damaged files are repaired from the backup
  only when the backup's copy matches. The backup gets checked as well.
- **Updates:** installed copies check for a new signed release when they
  start.

## Cameras

| Camera | Files | Status |
|---|---|---|
| Panasonic standard-definition camcorders (SD card or hard drive) | `SD_VIDEO/…/MOV001.MOD` + `.MOI` | Tested |
| JVC Everio standard definition | `.MOD` + `.MOI` | Same layout; not yet tested |
| JVC Everio HD | `.TOD` + `.TOI` | Recognised; not yet tested |

Got a camera that doesn't show up? A sample clip (with its sidecar file) is
the most useful thing to send.

## The library folder

Everything lives in one folder (default `~/Videos/Camcorder`) that can be
moved, backed up or opened on another computer:

```text
Originals/2026/2026-04-11/2026-04-11 11.45.53 MOV001.MOD   untouched camera files
Videos/2026/2026-04-11/2026-04-11 11.45.53.mp4             stamped, ready to watch
Joined/<name>.mp4                                          joined videos
.camcorder/library.db                                      catalog (SQLite)
```

Originals are never modified. Everything else can be made again from them.

## Development

Built with [Tauri 2](https://tauri.app) (Rust) and Svelte 5. All the video
work is in the `camcore` library; the app is a thin layer over it.

```text
crates/camcore/      library: formats, detect, import, convert, stamp, join,
                     delete, backup, check, library (SQLite catalog)
src-tauri/           desktop shell: commands, settings, updater
src/                 user interface (Svelte)
tools/               dev, ffmpeg and release scripts
docs/                install and release guides
```

You need Rust (stable), Node.js 22, the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your
system, and an `ffmpeg`/`ffprobe` with `libx264` on your `PATH` (or set
`CAMCORE_FFMPEG` and `CAMCORE_FFPROBE`).

```bash
npm install
npm run tauri dev                 # run the app
cargo test -p camcore --lib       # core tests
npm run check                     # type-check the interface
```

On an immutable Linux desktop, `tools/dev.sh <command>` runs a command in a
Distrobox named `tauri-dev` with the build dependencies, using the host's
ffmpeg.

Command-line examples, useful for trying the core without the app:

```bash
cargo run --release -p camcore --example run -- <camera folder> <library> [backup folder]
cargo run --release -p camcore --example check -- <library> [backup folder]
```

### Extending

- **A new camera format:** implement `CameraFormat` in
  `crates/camcore/src/formats/` and add it to `registry()`.
- **A new stamp style:** add a preset in `crates/camcore/src/stamp.rs`.
  Styles are data (font, lines, colour, size, corner, shadow).

### Releasing

`tools/release.sh 0.2.0` sets the version and pushes a tag; GitHub Actions
builds signed installers into a draft release. See
[docs/RELEASING.md](docs/RELEASING.md).

## Credits

- Stamp fonts: [VT323](https://fonts.google.com/specimen/VT323) and
  [DSEG7](https://github.com/keshikan/DSEG), both SIL Open Font License
  (in `crates/camcore/assets/fonts/`).
- Video work by [FFmpeg](https://ffmpeg.org). Installers include GPL builds of
  FFmpeg from [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds)
  (Windows, Linux) and [Martin Riedl](https://ffmpeg.martin-riedl.de) (macOS);
  their source is available from those projects.

## License

MIT; see [LICENSE](LICENSE). The bundled fonts and FFmpeg keep their own licenses (above).
