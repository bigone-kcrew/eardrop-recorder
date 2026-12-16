#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
settings=$(mktemp)
trap 'rm -f "$settings"' EXIT
cat sdkconfig.defaults > "$settings"
printf 'CONFIG_PARTITION_TABLE_CUSTOM=y\nCONFIG_PARTITION_TABLE_CUSTOM_FILENAME="%s/partitions.csv"\n' "$PWD" >> "$settings"
export ESP_IDF_SDKCONFIG_DEFAULTS="$settings"
cargo build --locked --release --features recording-experiment
