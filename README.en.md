# NixLauncher

[![CI](https://github.com/milsidie/nixlauncher/actions/workflows/ci.yml/badge.svg)](https://github.com/milsidie/nixlauncher/actions/workflows/ci.yml)
[![Nightly](https://img.shields.io/github/v/release/milsidie/nixlauncher?include_prereleases&label=nightly)](https://github.com/milsidie/nixlauncher/releases)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
[![Package](https://img.shields.io/badge/ghcr.io-nixlauncher-blue)](https://github.com/milsidie/nixlauncher/pkgs/container/nixlauncher)

** A console launcher for Minecraft 26.3 on Horizon — Linux / NixOS, offline and licensed accounts.**

[English](README.en.md) · [Русский](README.md)

---

### ✨ Highlights

- Verifies Horizon's release signature and downloads the build from the mirror when needed.
- Fetches Mojang 26.3 files, Java, and prepares game resources.
- Boots in about two seconds when everything is already installed.
- Two ways to play: offline with a nickname and skin **or** with a licensed Microsoft account.
- Slim skins and HD downscaling to 64×64 are supported.
- CI checks every push; each build creates its own nightly release.

---

## 📦 Three binaries

| File | Purpose |
|---|---|
| `clilauncher` | CLI with flags: `--nickname`, `--skin`, `--check`, `--prepare-only` |
| `start-horizon` | Offline: reads `config.ini`, starts the game and exits |
| `start-horizon-msa` | Licensed Minecraft: Microsoft sign-in, session goes to Horizon via stdin |

```bash
# CLI
./clilauncher --nickname <nickname> --skin <path/to/skin.png>
./clilauncher --nickname <nickname> --skin <path/to/skin.png> --check

# No flags
./start-horizon

# Licensed account
./start-horizon-msa
```

### ⚙️ Configuration

`config.ini` next to the binary:

```ini
[nixlauncher]
nickname = <your_nickname>
skin = <path/to/skin.png>
width = 854
height = 480
```

`config-msa.ini` for the licensed variant:

```ini
[nixlauncher]
width = 854
height = 480
```

Override config paths with `NIXLAUNCHER_CONFIG` and `NIXLAUNCHER_MSA_CONFIG`. On first MSA launch the launcher prints a sign-in link and stores the refresh token in `$XDG_DATA_HOME/nixlauncher/msa.json` with `0600` permissions.

---

## ❄️ NixOS

```bash
nix develop
./build.sh
```

Or in any Rust environment:

```bash
cargo build --release
cp target/release/clilauncher ./clilauncher
cp target/release/start-horizon ./start-horizon
cp target/release/start-horizon-msa ./start-horizon-msa
```

`flake.nix` provides a `devShell` with `rustc`/`cargo` for `x86_64-linux` and `aarch64-linux`. `flake.lock` and `Cargo.lock` are committed.

---

## 📁 Data locations

```
$XDG_DATA_HOME/nixlauncher
├── horizon/
│   ├── versions/<tag>/       # horizon-client, horizon-prepare
│   ├── minecraft/            # 26.3.json, jar, libraries, assets
│   ├── servers/26.3/server.jar
│   ├── runtime/<component>/ # Java from Mojang
│   └── java/                 # fallback JDK
├── skin/skin.png
├── msa.json                  # refresh token (0600)
├── game/                     # saves, options.txt, mods
├── run.log                   # game output
└── error.log                 # launch errors
```

---

## 🔄 How updates work

Each launch checks the signed `SHA256SUMS` from `dl.playhorizon.dev`. When the signed SHA-256 changes, the build is downloaded and unpacked. If everything is in place, files are not re-hashed (`complete-<tag>.json`).

Then: `horizon-prepare --launch-api` → Mojang files → Java 25 → `horizon-prepare --complete` → `horizon-client`.

For another dated release: `NIXLAUNCHER_HORIZON_TAG`.

---

## 🏗️ Architectures and releases

- `x86_64 / amd64 / x64` — signed build `horizon-linux-x86_64.tar.gz`.
- `aarch64 / arm64` — waits for `horizon-linux-aarch64.tar.gz`; until then the launcher says so clearly.

Every push to `main` creates a new regular release tagged `nightly-<run_id>` (not a pre-release) with two archives: `nixlauncher-offline-*` and `nixlauncher-msa-*`. `v*` tags produce separate releases.

---

## 🐳 Container package

An image is published to GitHub Container Registry on every push and shows up under Packages:

```bash
docker pull ghcr.io/milsidie/nixlauncher:latest
docker run --rm ghcr.io/milsidie/nixlauncher:latest --help
docker run --rm -v "$PWD/skin.png:/skin.png" ghcr.io/milsidie/nixlauncher:latest \
  --nickname <your_nickname> --skin /skin.png
```

---

## 🧩 Layout

```
src/
├── lib.rs
├── platform.rs    # OS, architecture, XDG paths
├── archive.rs     # tar.gz + executable permissions
├── net.rs         # SHA-1/SHA-256 verified downloads
├── skin.rs        # PNG, HD downscale, slim/classic
├── auth_msa.rs    # Microsoft → Xbox → XSTS → Minecraft
├── horizon.rs     # mirror, signature, prepare, launch
├── pipeline.rs    # shared flow
└── bin/
    ├── cli.rs
    ├── click.rs
    └── click_msa.rs
```
