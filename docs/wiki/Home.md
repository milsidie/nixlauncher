# NixLauncher Wiki

Console launcher for Minecraft 26.3 on Horizon — Linux/NixOS, x86_64 and aarch64.

- Source: https://github.com/milsidie/nixlauncher
- Releases: https://github.com/milsidie/nixlauncher/releases
- Container package: https://github.com/milsidie/nixlauncher/pkgs/container/nixlauncher

## What it does

1. Verifies Horizon's signed release list from the mirror.
2. Downloads the signed build, Minecraft 26.3 files and Java 25 when needed.
3. Prepares resources with `horizon-prepare`.
4. Starts `horizon-client` with a nickname and skin, or with a licensed Microsoft session.

## Binaries

| Binary | Mode |
|---|---|
| `clilauncher` | CLI with flags |
| `start-horizon` | Offline, reads `config.ini` |
| `start-horizon-msa` | Licensed account, reads `config-msa.ini` |

## Quick start

```bash
nix develop
./build.sh
cp config.ini.example config.ini
# edit config.ini: set nickname and skin path
./start-horizon
```

## Pages

- [Configuration](Configuration.md)
- [Troubleshooting](Troubleshooting.md)

---

# NixLauncher Wiki (RU)

Консольный лаунчер Minecraft 26.3 на Horizon для Linux/NixOS.

1. Проверяет подпись Horizon на зеркале.
2. Скачивает сборку, файлы Minecraft и Java 25.
3. Готовит ресурсы через `horizon-prepare`.
4. Запускает `horizon-client` с ником и скином или с лицензионной сессией.

Быстрый старт:

```bash
nix develop
./build.sh
cp config.ini.example config.ini
# заполните nickname и skin
./start-horizon
```
