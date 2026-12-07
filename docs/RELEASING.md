# Releasing

## One-time setup

1. **GitHub repository.** Installed copies download updates from this
   repository's Releases without signing in, so the repository (or at least
   its releases) must be **public**. The code holds no secrets.
2. **Update signing key.** Updates are only installed if they're signed with
   the key whose public half is in `src-tauri/tauri.conf.json`.
   - Private key: `~/.config/camcorder-release/updater.key` (no password).
   - Keep a second copy (e.g. a Bitwarden secure note). **If it's lost,
     installed copies can't be updated any more**; everyone would have to
     reinstall by hand.
   - Add it as the repository secret `TAURI_SIGNING_PRIVATE_KEY`
     (Settings → Secrets and variables → Actions → New repository secret;
     paste the file's contents).

## Each release

1. `tools/release.sh 0.2.0`: sets the version, commits, tags and pushes.
2. GitHub Actions builds Windows, macOS (Apple chip and Intel) and Linux
   installers into a **draft** release (about 20 minutes).
3. Download one installer and try it.
4. Publish the draft. From then on, installed copies offer the update the
   next time they start.

Point family to the Windows setup `.exe`, the macOS `.dmg` and, on Linux, the
AppImage: those are what the update file (`latest.json`) is built around.

**If a macOS job is cancelled** with "The job was not acquired by Runner",
GitHub had no free Mac. Nothing is wrong with the build; re-run just that job:

    gh run rerun <run id> --failed

The other platforms' files stay in the draft, and the re-run adds the Mac ones.

## Signing (not done)

The Windows and macOS builds aren't signed with paid certificates (Windows
code signing; Apple Developer Program, about $129 CAD a year), so first-time
installs show the warnings described in `INSTALL.md`. Updates after that
install without warnings.
