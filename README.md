# NixLauncher

[English version](README.en.md)

Консольный лаунчер **Minecraft 26.3 (Horizon, Rust rewrite)** для **Linux / NixOS**, x86_64 и aarch64. Это `CliLauncher` после рефакторинга: общая логика вынесена в библиотеку, всё зависящее от ОС — в `src/platform.rs` и `src/archive.rs`.

Проверки кода (`cargo check`, `cargo clippy -D warnings`, `cargo fmt --check`) проходят в CI; бинарники собираются workflow'ом `Release` по тегу `v*`.

## Три бинарника

| Файл | Что делает |
|---|---|
| `clilauncher` | CLI с ключами (`--nickname`, `--skin`, `--check`, `--prepare-only`) |
| `start-horizon` | Офлайн: читает `config.json`, докачивает при нужде, запускает игру и закрывается |
| `start-horizon-msa` | Лицензионный Minecraft: вход через Microsoft в консоли, сессия уходит в Horizon через stdin |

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

Относительный путь к скину решается относительно папки конфига, абсолютный — как есть. Путь к конфигу можно задать переменной `NIXLAUNCHER_CONFIG`.

Для `start-horizon-msa` используется `config-msa.json` (ник и скин не нужны — они приходят из профиля Microsoft):

```json
{
  "nickname": "",
  "width": 854,
  "height": 480
}
```

При первом запуске лаунчер покажет ссылку для входа, попросит вставить адрес из браузера и сохранит refresh-токен в `$XDG_DATA_HOME/nixlauncher/msa.json` с правами `0600`.

## NixOS

```bash
nix develop
./build.sh
```

Либо в любом окружении с Rust:

```bash
cargo build --release
cp target/release/clilauncher ./clilauncher
cp target/release/start-horizon ./start-horizon
```

`flake.nix` даёт `devShell` с `rustc`/`cargo` для `x86_64-linux` и `aarch64-linux`. Зависимости — чистые Rust-краты (rustls вместо OpenSSL). `flake.lock` и `Cargo.lock` зафиксированы.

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

Каждый запуск читает подписанные `SHA256SUMS` и `SHA256SUMS.v2.sig` с `https://dl.playhorizon.dev/nightly/` и проверяет их Ed25519-ключом Horizon. Из списка берётся SHA-256 архива `horizon-linux-x86_64.tar.gz`; если для этого хэша ещё нет установленной сборки — архив скачивается, проверяется и распаковывается. Если всё на месте, повторной проверки тысяч файлов нет (маркер `complete-<tag>.json`) и старт занимает пару секунд.

Дальше: `horizon-prepare --launch-api` → файлы Mojang 26.3 (закреплены в `research-lock.json`) → Java 25 → `horizon-prepare --complete` → `horizon-client --name <ник>` и переменные `HORIZON_OFFLINE_SKIN` / `HORIZON_OFFLINE_SKIN_MODEL`.

## Архитектуры

- `x86_64 / amd64 / x64`: официальная подписанная сборка `horizon-linux-x86_64.tar.gz`.
- `aarch64 / arm64`: код ищет `horizon-linux-aarch64.tar.gz` в подписанном списке. Сейчас её там нет — лаунчер скажет об этом явно. Как только Horizon опубликует сборку, она подхватится без правки кода. Java на aarch64 берётся из запасного JDK Microsoft (`linux-aarch64`).

Для другого датированного релиза тег можно переопределить через `NIXLAUNCHER_HORIZON_TAG` (подпись всё равно проверяется).

## CI / Release

- `.github/workflows/ci.yml` — fmt, check, clippy и `nix develop --command cargo check` при пуше/PR; при пуше в `main` ещё публикует `nightly` pre-release.
- `.github/workflows/release.yml` — сборка под x86_64 и aarch64 и загрузка `.tar.gz` в Release при теге `v*`.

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
