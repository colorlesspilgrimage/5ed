#!/bin/bash
set -euo pipefail

# Regenerates packaging/flatpak/cargo-sources.json from Cargo.lock for the Rust Flatpak manifest.
# flatpak-cargo-generator.py comes from https://github.com/flatpak/flatpak-builder-tools (cargo/).
# It needs Python with aiohttp, tomlkit and PyYAML. Set FLATPAK_CARGO_GENERATOR to its path.
if [ -z "${FLATPAK_CARGO_GENERATOR:-}" ] || [ ! -f "$FLATPAK_CARGO_GENERATOR" ]; then
    echo "usage: FLATPAK_CARGO_GENERATOR=/path/to/flatpak-cargo-generator.py scripts/update-flatpak-cargo-sources.sh" >&2
    exit 2
fi
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
python3 "$FLATPAK_CARGO_GENERATOR" "$root/Cargo.lock" -o "$root/packaging/flatpak/cargo-sources.json"
echo "wrote packaging/flatpak/cargo-sources.json"
