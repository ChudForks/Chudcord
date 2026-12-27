<div align="center">

<img src="apps/chudcord/assets/chudcord.svg" width="160" alt="Chudcord logo">

# Chudcord

**A custom Discord client written in Rust, built by AI.**

[Download](https://github.com/ChudForks/Chudcord/releases) •
[Features](#features) •
[Build it yourself](#quick-start) •
[Manual](docs/manual.md) •
[License](#license)

</div>

## What this is

Chudcord is a custom Rust client for Discord. It draws its own interface instead of running a web
browser, so it's one small program instead of a copy of Chrome.

**It is built by AI.** Chudcord starts from [RustCord](https://github.com/VRonGitHub/RustCord), and
everything changed since was written by an AI, Anthropic's Claude, from a person's instructions and
testing. Treat it as you would any hobby project: it can have bugs nobody has noticed yet.

> [!WARNING]
> **Discord can suspend your account for using Chudcord.** It is unofficial and not made or endorsed
> by Discord, and third-party clients are against Discord's Terms of Service. Don't use an account you
> can't afford to lose.

## Features

- Servers, DMs, threads, forums, reactions, search and emoji
- Voice and video calls, and screen sharing with sound
- Themes, your own colours and backgrounds, and a choice of app icons
- Plugins, through the built-in Rencord mod system
- No telemetry

**What Chudcord adds to RustCord**

- **Server profiles:** pictures, banners, avatar decorations, nameplates and nicknames show as they
  are set for each server, everywhere in it.
- **Nitro names that move:** neon, toon, pop, prism and gummy display names play with Discord's own
  timing.
- **Its own identity:** name, logo, settings folder and signed updates. It runs beside RustCord
  without touching it, and opens backups made with it.

## Download

Get **`ChudcordSetup-<version>.exe`** from [Releases](https://github.com/ChudForks/Chudcord/releases)
and run it. It needs Windows 10 (1903) or newer, and no administrator rights. The installer isn't
code-signed, so SmartScreen may warn the first time: **More info → Run anyway**.

An installed Chudcord keeps itself up to date from this page, and only installs what is signed with
Chudcord's own update key. **Settings → About** turns that off.

No release there yet, or not on Windows? Build it yourself:

<a id="quick-start"></a>
## Quick Start (build from source)

On Windows, install the tools once, in PowerShell:

```powershell
winget install -e --id Rustlang.Rustup
winget install -e --id Git.Git
winget install -e --id Kitware.CMake
winget install -e --id LLVM.LLVM
winget install -e --id NASM.NASM
winget install -e --id Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
[Environment]::SetEnvironmentVariable("Path", [Environment]::GetEnvironmentVariable("Path", "User") + ";$env:LOCALAPPDATA\bin\NASM", "User")
```

Then, in a new terminal:

```powershell
git clone https://github.com/ChudForks/Chudcord.git
cd Chudcord
cargo run --release -- --demo   # made-up servers, no account needed
cargo run --release             # log in with your Discord account
```

The first build takes a while (about 20 minutes on an i7-12700K). Linux and macOS, the installer and
what to do when a build fails are in the [manual](docs/manual.md#quick-start).

## More

- [Manual](docs/manual.md): every feature, the plugins, privacy and the FAQ
- [Contributing](CONTRIBUTING.md) and [reporting a security problem](SECURITY.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)

## License

Chudcord is released under the [PolyForm Noncommercial License 1.0.0](LICENSE): use it, change it and
share it for free, for anything noncommercial. Selling it or using it to make money isn't allowed.

The voice crate (`crates/voice`) is MIT OR Apache-2.0 (see its [NOTICE](crates/voice/NOTICE.md)), and
third-party code and assets keep their own licences. Discord's name, logo, artwork and fonts belong to
Discord Inc.; Chudcord isn't affiliated with Discord.

**Chudcord is a fork of [RustCord](https://github.com/VRonGitHub/RustCord)** by
[VRonGitHub](https://github.com/VRonGitHub), who made the client it is built on.

`Required Notice: Copyright (c) 2026 VRonGitHub (https://github.com/VRonGitHub/RustCord)`
