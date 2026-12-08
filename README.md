# NixLauncher

[![CI](https://github.com/milsidie/nixlauncher/actions/workflows/ci.yml/badge.svg)](https://github.com/milsidie/nixlauncher/actions/workflows/ci.yml)
[![Nightly](https://img.shields.io/github/v/release/milsidie/nixlauncher?include_prereleases&label=nightly)](https://github.com/milsidie/nixlauncher/releases)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)

** Консольный лаунчер Minecraft 26.3 на Horizon для Linux и NixOS — офлайн и лицензионный аккаунт.**

[English](README.en.md) · [Русский](README.md)

---

### ✨ Что умеет

- Проверяет подпись Horizon и качает сборку с зеркала, если её ещё нет.
- Докачивает файлы Mojang 26.3, Java и подготавливает ресурсы.
- Стартует за пару секунд, если всё уже установлено.
- Работает двумя способами: с ником и скином **или** с лицензионным Microsoft-аккаунтом.
- Ставит slim-скины и уменьшает HD-скины до 64×64.
- CI проверяет каждый пуш, ночные сборки выкладываются как pre-release.

---

## 📦 Три бинарника

| Файл | Что делает |
|---|---|
| `clilauncher` | CLI с ключами: `--nickname`, `--skin`, `--check`, `--prepare-only` |
| `start-horizon` | Офлайн: читает `config.json`, запускает игру и закрывается |
| `start-horizon-msa` | Лицензионный Minecraft: вход через Microsoft, сессия уходит в Horizon через stdin |

```bash
# CLI
./clilauncher --nickname milsidie --skin ./companion.png
./clilauncher --nickname milsidie --skin ./companion.png --check

# Без ключей
./start-horizon

# Лицензионный аккаунт
./start-horizon-msa
```

### ⚙️ Настройки

`config.json` рядом с бинарником:

```json
{
  "nickname": "milsidie",
  "skin": "companion.png",
  "width": 854,
  "height": 480
}
```

`config-msa.json` для лицензионного варианта:

```json
{
  "nickname": "",
  "width": 854,
  "height": 480
}
```

Пути к конфигам можно переопределить: `NIXLAUNCHER_CONFIG` и `NIXLAUNCHER_MSA_CONFIG`. При первом MSA-запуске лаунчер покажет ссылку для входа и сохранит refresh-токен в `$XDG_DATA_HOME/nixlauncher/msa.json` с правами `0600`.

---

## ❄️ NixOS

```bash
nix develop
./build.sh
```

Или в любом окружении с Rust:

```bash
cargo build --release
cp target/release/clilauncher ./clilauncher
cp target/release/start-horizon ./start-horizon
cp target/release/start-horizon-msa ./start-horizon-msa
```

`flake.nix` даёт `devShell` с `rustc`/`cargo` для `x86_64-linux` и `aarch64-linux`. `flake.lock` и `Cargo.lock` зафиксированы.

---

## 📁 Где лежат данные

```
$XDG_DATA_HOME/nixlauncher
├── horizon/
│   ├── versions/<tag>/       # horizon-client, horizon-prepare
│   ├── minecraft/            # 26.3.json, jar, libraries, assets
│   ├── servers/26.3/server.jar
│   ├── runtime/<component>/ # Java от Mojang
│   └── java/                 # запасной JDK
├── skin/skin.png
├── msa.json                  # refresh-токен (0600)
├── game/                     # saves, options.txt, моды
├── run.log                   # вывод игры
└── error.log                 # ошибки запуска
```

---

## 🔄 Как работает обновление

Каждый запуск сверяет подписанные `SHA256SUMS` с `dl.playhorizon.dev`. Если подписанный SHA-256 изменился — сборка скачивается и распаковывается. Если всё на месте, файлы не перепроверяются (`complete-<tag>.json`).

Дальше: `horizon-prepare --launch-api` → файлы Mojang → Java 25 → `horizon-prepare --complete` → `horizon-client`.

Для другого датированного релиза: `NIXLAUNCHER_HORIZON_TAG`.

---

## 🏗️ Архитектуры и релизы

- `x86_64 / amd64 / x64` — подписанная сборка `horizon-linux-x86_64.tar.gz`.
- `aarch64 / arm64` — ждёт `horizon-linux-aarch64.tar.gz`; пока её нет, лаунчер скажет об этом явно.

В каждом релизе два архива: `nixlauncher-offline-*` и `nixlauncher-msa-*` — для `main` (nightly) и для тегов `v*`.

---

## 🧩 Структура

```
src/
├── lib.rs
├── platform.rs    # ОС, архитектура, XDG-пути
├── archive.rs     # tar.gz + права на исполнение
├── net.rs         # загрузки с SHA-1/SHA-256
├── skin.rs        # PNG, HD-даунскейл, slim/classic
├── auth_msa.rs    # Microsoft → Xbox → XSTS → Minecraft
├── horizon.rs     # зеркало, подпись, prepare, запуск
├── pipeline.rs    # общий сценарий
└── bin/
    ├── cli.rs
    ├── click.rs
    └── click_msa.rs
```
