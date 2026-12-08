# NixLauncher

[Русская версия](README.md)

A console-only launcher for **Minecraft 26.3 (Horizon, the Rust rewrite)** on **Linux / NixOS**, for x86_64 and aarch64. This is `CliLauncher` after a refactor: shared logic lives in a library, and everything OS-specific is isolated in `src/platform.rs` and `src/archive.rs`.

Code checks (`cargo check`, `cargo clippy -D warnings`, `cargo fmt --check`) run in CI; binaries are built by the `Release` workflow on `v*` tags.

## Three binaries

| File | Purpose |
|---|---|
| `clilauncher` | CLI with flags (`--nickname`, `--skin`, `--check`, `--prepare-only`) |
| `start-horizon` | Offline: reads `config.json`, downloads a build if needed, starts the game and exits |
| `start-horizon-msa` | Licensed Minecraft: Microsoft sign-in in the terminal, session goes to Horizon via stdin |

```bash
# CLI
./clilauncher --nickname milsidie --skin ./companion.png
./clilauncher --nickname milsidie --skin ./companion.png --check

# No flags
./start-horizon
```

`config.json` sits next to the binary:

```json
{
  "nickname": "milsidie",
  "skin": "companion.png",
  "width": 854,
  "height": 480
}
```

Relative skin paths are resolved against the config directory; absolute paths work as-is. `NIXLAUNCHER_CONFIG` overrides the config path.

`start-horizon-msa` uses `config-msa.json` (no nickname or skin needed — they come from the Microsoft profile):

```json
{
  "nickname": "",
  "width": 854,
  "height": 480
}
```

On first launch it prints a sign-in link, asks you to paste the address from the browser, and stores the refresh token in `$XDG_DATA_HOME/nixlauncher/msa.json` with `0600` permissions.

## NixOS

```bash
nix develop
./build.sh
```

Or in any Rust environment:

```bash
cargo build --release
cp target/release/clilauncher ./clilauncher
cp target/release/start-horizon ./start-horizon
```

`flake.nix` provides a `devShell` with `rustc`/`cargo` for `x86_64-linux` and `aarch64-linux`. All dependencies are pure Rust crates (rustls instead of OpenSSL). `flake.lock` and `Cargo.lock` are committed.

## Data locations

```
$XDG_DATA_HOME/nixlauncher     # or ~/.local/share/nixlauncher
  horizon/versions/<tag>/      # build: horizon-client, horizon-prepare
  horizon/minecraft/           # 26.3.json, jar, libraries, assets
  horizon/servers/26.3/server.jar
  horizon/runtime/<component>/ # Java from Mojang
  horizon/java/                # fallback JDK
  skin/skin.png
  game/                        # saves, options.txt, mods
  run.log                      # game output in no-flags mode
  error.log                    # errors when launched without a console
```

## How updates work

Every launch reads the signed `SHA256SUMS` and `SHA256SUMS.v2.sig` from `https://dl.playhorizon.dev/nightly/` and verifies them with Horizon's Ed25519 key. The signed list gives the SHA-256 of `horizon-linux-x86_64.tar.gz`; if that hash is not installed yet, the archive is downloaded, verified and unpacked. If everything is already in place, thousands of files are not re-hashed (marker `complete-<tag>.json`) and startup takes about two seconds.

Then: `horizon-prepare --launch-api` → Mojang 26.3 files pinned in `research-lock.json` → Java 25 → `horizon-prepare --complete` → `horizon-client --name <nick>` plus `HORIZON_OFFLINE_SKIN` / `HORIZON_OFFLINE_SKIN_MODEL`.

## Architectures

- `x86_64 / amd64 / x64`: official signed build `horizon-linux-x86_64.tar.gz`.
- `aarch64 / arm64`: the code looks for `horizon-linux-aarch64.tar.gz` in the signed list. It is not published yet, so the launcher reports that clearly. Once Horizon publishes it, no code change is needed. Java on aarch64 comes from the fallback Microsoft JDK (`linux-aarch64`).

A different dated release can be selected with `NIXLAUNCHER_HORIZON_TAG` (the signature is still verified).

## CI / Release

- `.github/workflows/ci.yml` — fmt, check, clippy and `nix develop --command cargo check` on push/PR; on pushes to `main` it also publishes a `nightly` pre-release.
- `.github/workflows/release.yml` — x86_64 and aarch64 builds, uploads `.tar.gz` archives to a GitHub Release on `v*` tags.

## Layout

```
src/
  lib.rs         # public modules
  platform.rs    # OS, architecture, XDG paths, binary names
  archive.rs     # safe tar.gz extraction + executable permissions
  net.rs         # SHA-1/SHA-256 verified downloads, retries, thread pool
  skin.rs        # PNG validation, HD downscale, slim/classic detection
  horizon.rs     # mirror, signature, Mojang, Java, prepare, launch
  pipeline.rs    # shared flow for both binaries
  bin/cli.rs     # flag-based version
  bin/click.rs   # no-flags version
```
