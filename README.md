<p align="center">
  <img src="assets/logo-readme.gif" alt="gphotos logo" width="220">
</p>

<h1 align="center">gphotos</h1>

<p align="center">
  <a href="https://github.com/sahilwasgood/gphotos/actions/workflows/ci.yml"><img src="https://github.com/sahilwasgood/gphotos/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/licence-GPL--3.0-blue" alt="GPL-3.0">
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20egui-orange" alt="Rust and egui">
</p>

<p align="center">
  A native Google Photos desktop client. Your library, videos and albums in a<br>
  hand-drawn paper-and-ink timeline — no embedded browser, no re-uploading, no telemetry.
</p>

It uses a **session bridge**: small local helpers read your own signed-in Google
session, and the app talks to the same private web RPC the Photos website uses.

> Work in progress. Anything not implemented is listed in
> [LIMITATIONS.md](LIMITATIONS.md) rather than faked.

---

## Install

Requirements: Git, Rust (stable), `curl`, `ffmpeg`, Python 3 (on Linux also
`pycryptodome` and `secretstorage`), and a browser signed in to Google Photos.

```bash
git clone https://github.com/sahilwasgood/gphotos.git
cd gphotos
./install.sh
gphotos
```

`install.sh` builds the binary to `~/.local/bin`, copies the Python helpers, and
registers the desktop entry and icon. No `sudo`. Sign in from the app on first run.

<details>
<summary>One command that installs the dependencies and clones from GitHub (Debian/Ubuntu)</summary>

```bash
sudo apt update && sudo apt install -y git curl ffmpeg python3-pip && \
python3 -m pip install pycryptodome secretstorage && \
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y && \
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH" && \
git clone https://github.com/sahilwasgood/gphotos.git && cd gphotos && \
./install.sh && gphotos
```

If pip reports `externally-managed-environment` (Ubuntu 24.04+), add
`--break-system-packages`. No Git? Download the source ZIP from
`https://github.com/sahilwasgood/gphotos` and run `./install.sh` in the
extracted folder.

</details>

Windows: `git clone` the repo, then run `.\install.ps1` in PowerShell — it
builds, installs to `%LOCALAPPDATA%\gphotos-app\`, and prints next steps.
Tagged `v*` releases attach a Linux x86-64 tarball. Windows/macOS builds are
compile-checked in CI but need the cookie-export sign-in flow (see
[docs/WINDOWS-SIGNIN.md](docs/WINDOWS-SIGNIN.md)).

---

## New here? The 60-second walkthrough

1. **Sign in once.** The welcome screen talks you through it — Google may ask
   for a password, or offer your phone/passkey instead. The browser closes by
   itself when the token is captured.
2. **You land in your library.** Photos, videos and albums, right there. Click
   any video to play it in-app.
3. **Upload two ways.** Drag files anywhere onto the app, or press the
   **Upload** button in the top bar. Nothing uploads until you press
   **Start upload** in the review popup.
4. **Make it automatic (optional).** Settings → Uploads (first card) has the
   upload modes and auto-upload status. Folder watching lives one click away
   under **Auto-upload settings…**.

Terminal uploads without the GUI? That's
[photodrop](https://github.com/sahilwasgood/photodrop) — same engine, CLI only.

## What it does

| Area | Details |
|---|---|
| Timeline | Month rail sized by items per month; click or drag to jump, double-click a month to filter to that year. |
| Video | Native ffmpeg playback with seek, hover previews, per-file resume (Never/Ask/Always) and mute. |
| Find | Google search plus `file:` search over filenames and captions; combinable local filters (videos, large files, duplicates, bursts, year chips). |
| Albums | Create, delete, share links, copy links, browse shared albums and links. |
| Storage | Quota, biggest-items report, per-type and per-year breakdown, "make free" workflow, plus a local "Your library, wrapped" recap. |
| Manage | Multi-select, keyboard triage (F/E/Delete), undo, caption and date editing, CSV metadata export, original downloads — plus clean copies (EXIF/GPS stripped), clean ZIP archives, HEIC→JPEG downloads, rotated copies, photo stitching, and a color palette in the Info panel. |
| Viewer extras | Motion Photo clips play in-place; videos export a 5 s GIF, a 3×3 storyboard, a saved frame, or a compressed copy; bursts mark the sharpest shot; duplicates review groups edit clones and near-identical frames. |
| Accounts | Switch browser profiles, add, hide/restore, log out one or all, locked folder. |
| Places | Real Google groups such as birthdays and cities. |
| Agents | JSON-lines CLI (`gphotos --agent …`) with read commands and gated writes — see [AGENT.md](AGENT.md). |

### Deep links

```bash
gphotos gphotos://photo/AF1QipABC123
gphotos gphotos://album/AAK-1234567890
gphotos /path/to/shared.gphotoslink
```

A `.gphotoslink` file is plain text whose first non-empty line is a `gphotos://`
or `https://photos.google.com/` photo/album URL. Add `?account=<email>` to pick
the profile that created it.

---

## Honest limitations

- People & Pets face groups are not implemented — no reliable cookie-accessible endpoint exists.
- Sharing access management opens the official web page.
- Permanent delete uses a reverse-engineered RPC and has a two-step confirmation.
- Local filters need the one-time library scan before they fill.
- The Linux sync robot / local uploader needs systemd; elsewhere those controls are disabled, not faked.

Full list in [LIMITATIONS.md](LIMITATIONS.md).

---

## Docs

| | |
|---|---|
| [Install](INSTALL.md) | Desktop entry, manual and system-wide install, other platforms |
| [Agent CLI](AGENT.md) | Commands, JSON output, write gating |
| [Security](SECURITY.md) | Credential model and vulnerability reporting |
| [Windows sign-in](docs/WINDOWS-SIGNIN.md) | ABE fallbacks and cookie export |
| [Endpoint research](ENDPOINT-RESEARCH.md) | What was verified and why some RPCs are not wired in |
| [Changelog](CHANGELOG.md) | What changed |
| [Contributing](CONTRIBUTING.md) | How to help |
| [Code of conduct](CODE_OF_CONDUCT.md) | Community rules |

### Configuration

`GPHOTOS_ROOT` overrides the data directory (default `~/.local/share/gphotos-app`);
`GPHOTOS_GOTOHP` points at the optional uploader used by uploads and "make free". The Python
helpers are documented in [companion/README.md](companion/README.md).

### Tests

```bash
cargo test --bin gphotos                          # offline Rust unit tests
python3 -m unittest discover -s companion/tests    # cookie-helper tests
./target/release/gphotos --selftest               # offline + live checks (needs sign-in)
```

### Source layout

`src/main.rs` (UI, player, CLI), `src/library.rs` (session bridge and RPC),
`src/agent.rs` (agent CLI), `companion/` (cookie helpers), `assets/` (logo, icon).
Brand assets are documented in [assets/README.md](assets/README.md).

---

GPL-3.0 — see [LICENSE](LICENSE). Bundled fonts are under the SIL Open Font
License, see [FONTS-LICENSE.md](FONTS-LICENSE.md) and [OFL.txt](OFL.txt).
Issues and pull requests are welcome on GitHub.
