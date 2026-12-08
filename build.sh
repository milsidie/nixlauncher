#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

cargo build --release
cp target/release/clilauncher ./clilauncher
cp target/release/start-horizon ./start-horizon
chmod +x ./clilauncher ./start-horizon
echo "Готово: ./clilauncher и ./start-horizon"
