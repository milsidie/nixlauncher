# Troubleshooting

## Signature verification failed

The launcher refuses to install anything if the Ed25519 signature over `SHA256SUMS` does not match Horizon's release key. Check your network/proxy and retry. Do not disable this check.

## No signed build for this architecture

`aarch64` needs `horizon-linux-aarch64.tar.gz` in the signed list. It is not published yet. Use x86_64 or wait for Horizon to publish it.

## `unknown object format 'sha256'`

The repository uses SHA-256 git objects. GitHub Actions sets `GIT_DEFAULT_HASH=sha256`. Nix's git cannot read such a repo, so the CI job copies the source without `.git` before running `nix develop`.

## Config missing or empty

`start-horizon` creates `config.ini` on first run and exits. Fill in `nickname` and `skin`, then run it again.

## Licensed sign-in loops

The refresh token is stored in `$XDG_DATA_HOME/nixlauncher/msa.json`. Delete that file to force a fresh Microsoft sign-in.

## Where to look

- `run.log` — game output in no-flags mode.
- `error.log` — launcher errors.
- `actions` tab — CI, nightly releases and container package status.
