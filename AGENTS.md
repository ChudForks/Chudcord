# Notes for AI agents

Chudcord is a Discord client in Rust, a fork of [RustCord](https://github.com/VRonGitHub/RustCord).
[docs/manual.md](docs/manual.md) explains how it is put together.

## Working on it

- Commit locally. Push, or publish a release, only when the owner says so.
- The owner tests by hand: build it and hand over the program instead of running the test suite.
- `cargo build --release` needs the tools in the README's Quick Start. Install what is missing rather
  than working around it.
- Close other copies by their tray window or path, never by the name `chudcord.exe`: another program
  has that name too.
- Colours come from the theme (`crate::style::Theme`), so every Chudcord theme keeps working. Don't
  put Discord's own greys into new windows.
- Credits to RustCord stay: `LICENSE`, `NOTICE.md`, plugin authors.

## The signing key

Installed copies only update to files signed with Chudcord's update key.

- It is `.release/update-key`, in this folder and ignored by Git. `build-installer.cmd` and
  `sign-release-downloads.ps1` find it there by themselves; another tool can be given it with the
  `CHUDCORD_UPDATE_KEY` environment variable (a path).
- It is sealed to the owner's Windows account: it works for anything they run on that PC, and for
  nobody else.
- Never commit, print or upload it, and don't run `chudcord-sign export`: that shows the secret itself.
- `git clean -x` would delete it. There is a second copy in `%USERPROFILE%\.chudcord-release`.

## Making a release

1. Raise the version in `Cargo.toml` and `Cargo.lock`, and write `apps/chudcord/src/release_notes.rs`.
2. Run `build-installer.cmd` by its full path. It leaves the installer, its `.sha256` and `.sig`, and
   `latest.json` in `dist`.
3. Attach those four files to a draft release `v<version>` on ChudForks/Chudcord. The owner decides
   when it is published.
