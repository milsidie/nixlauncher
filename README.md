# NixLauncher

Консольный лаунчер **Minecraft 26.3 (Horizon, Rust rewrite)** для **Linux / NixOS**, x86_64 и aarch64. Версия `CliLauncher` после рефакторинга: общая логика вынесена в библиотеку, всё зависящее от ОС — в `src/platform.rs` и `src/archive.rs`.

Сборка и тест **не выполнялись** — файлы подготовлены для упаковки/архива.

## Два бинарника

| Файл | Что делает |
|---|---|
| `clilauncher` | CLI с ключами (`--nickname`, `--skin`, `--check`, `--prepare-only`) |
| `start-horizon` | Запускается без аргументов: читает `config.json`, при необходимости качает новую версию, запускает игру отдельным процессом и закрывается |

```bash
# CLI
./clilauncher --nickname milsidie --skin ./companion.png
./clilauncher --nickname milsidie --skin ./companion.png --check

# Без ключей
./start-horizon
```

`config.json` лежит рядом с бинарником:

```json
{
  "nickname": "milsidie",
  "skin": "companion.png",
  "width": 854,
  "height": 480
}
```

Относительный путь к скину решается относительно папки конфига. Абсолютный путь тоже работает. Путь к конфигу можно задать переменной `NIXLAUNCHER_CONFIG`.

## NixOS

Вариант 1 — через flake:

```bash
nix develop
./build.sh
```

Вариант 2 — просто в среде с Rust:

```bash
cargo build --release
cp target/release/clilauncher ./clilauncher
cp target/release/start-horizon ./start-horizon
```

`flake.nix` содержит `devShell` с `rustc`/`cargo` для `x86_64-linux` и `aarch64-linux`. Зависимости чистые Rust-краты (rustls вместо OpenSSL), системных библиотек почти не нужно. `Cargo.lock` скопирован из Windows-версии: при первом `cargo build` Cargo сам добавит `flate2`/`tar`; для сборки через `nix build` сначала выполните `cargo generate-lockfile`.

## Где лежат данные

```
$XDG_DATA_HOME/nixlauncher     # или ~/.local/share/nixlauncher
  horizon/versions/<tag>/      # сборка: horizon-client, horizon-prepare
  horizon/minecraft/           # 26.3.json, jar, libraries, assets
  horizon/servers/26.3/server.jar
  horizon/runtime/<component>/ # Java от Mojang
  horizon/java/                # запасной JDK
  skin/skin.png
  game/                        # saves, options.txt, моды
  run.log                      # вывод игры в режиме без ключей
  error.log                    # ошибки запуска без консоли
```

## Как работает обновление

Каждый запуск читает подписанные `SHA256SUMS` и `SHA256SUMS.v2.sig` с `https://dl.playhorizon.dev/nightly/` и проверяет их тем же Ed25519-ключом Horizon, что и Eternal Launcher. Из подписанного списка берётся SHA-256 архива `horizon-linux-x86_64.tar.gz`; если для этого хэша ещё нет установленной сборки — архив скачивается, проверяется и распаковывается. Если всё уже на месте, повторной проверки тысяч файлов нет (маркер `complete-<tag>.json`) и старт занимает пару секунд.

Дальше: `horizon-prepare --launch-api` → файлы Mojang 26.3 (закреплены в `research-lock.json`) → Java 25 → `horizon-prepare --complete` → `horizon-client` `--name <ник>` и переменные `HORIZON_OFFLINE_SKIN` / `HORIZON_OFFLINE_SKIN_MODEL`.

## Архитектуры

- `x86_64 / amd64 / x64`: официальная подписанная сборка `horizon-linux-x86_64.tar.gz` — работает.
- `aarch64 / arm64`: код ищет `horizon-linux-aarch64.tar.gz` в подписанном списке. Сейчас в списке её нет, поэтому лаунчер честно скажет, что подписанной сборки для этой архитектуры нет. Как только Horizon её опубликует — подхватится без правки кода. Java на aarch64 берётся из запасного JDK Microsoft (`linux-aarch64`).

Для нового датированного релиза тег можно переопределить переменной `NIXLAUNCHER_HORIZON_TAG` (подпись всё равно проверяется).

## Структура

```
src/
  lib.rs         # публичные модули
  platform.rs    # ОС, архитектура, XDG-пути, имена бинарников
  archive.rs     # безопасная распаковка tar.gz + права на исполнение
  net.rs         # загрузки с SHA-1/SHA-256, ретраи, пул потоков
  skin.rs        # проверка PNG, HD-даунскейл, slim/classic
  horizon.rs     # зеркало, подпись, Mojang, Java, prepare, запуск
  pipeline.rs    # общий сценарий для обоих бинарников
  bin/cli.rs     # версия с флагами
  bin/click.rs   # версия без флагов
```
