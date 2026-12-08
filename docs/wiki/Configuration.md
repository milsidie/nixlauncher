# Configuration

The launcher reads INI files. Templates live in the repository as `*.ini.example`.

## Offline: `config.ini`

```ini
[nixlauncher]
nickname = <your_nickname>
skin = <path/to/skin.png>
width = 854
height = 480
```

- `nickname` — 3–16 Latin letters, digits or `_`.
- `skin` — PNG 64×64, 64×32 or an HD size that is a multiple of 64.
- Relative skin paths are resolved against the config directory.

Override path: `NIXLAUNCHER_CONFIG`.

## Licensed: `config-msa.ini`

```ini
[nixlauncher]
width = 854
height = 480
```

Override path: `NIXLAUNCHER_MSA_CONFIG`.

On first launch, open the printed Microsoft link, paste the redirect address, and the refresh token is saved to `$XDG_DATA_HOME/nixlauncher/msa.json` with `0600` permissions.

## Other variables

| Variable | Purpose |
|---|---|
| `XDG_DATA_HOME` | Data root, default `~/.local/share` |
| `NIXLAUNCHER_HORIZON_TAG` | Override the signed dated release tag |
| `NIXLAUNCHER_CONFIG` | Override offline config path |
| `NIXLAUNCHER_MSA_CONFIG` | Override licensed config path |

## Data layout

```
$XDG_DATA_HOME/nixlauncher
├── horizon/versions/<tag>/
├── horizon/minecraft/
├── horizon/servers/26.3/server.jar
├── skin/skin.png
├── msa.json
├── game/
├── run.log
└── error.log
```
