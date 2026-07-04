#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
WORK=$(mktemp -d "${TMPDIR:-/tmp}/rustvault-benchmark.XXXXXX")
trap 'rm -rf "$WORK"' EXIT
SOURCE="$WORK/source"
REPO="$WORK/vault"
RESTORED="$WORK/restored"
mkdir -p "$SOURCE"

# 8 MiB deterministic file, copied four times: 32 MiB logical data, 8 MiB unique data.
dd if=/dev/zero of="$SOURCE/block-1.bin" bs=1048576 count=8 2>/dev/null
cp "$SOURCE/block-1.bin" "$SOURCE/block-2.bin"
cp "$SOURCE/block-1.bin" "$SOURCE/block-3.bin"
cp "$SOURCE/block-1.bin" "$SOURCE/block-4.bin"

cd "$ROOT"
./scripts/cargo.sh build --release --quiet
echo 'First backup:'
time ./target/release/rustvault backup "$SOURCE" --repo "$REPO"
echo 'Second unchanged backup:'
time ./target/release/rustvault backup "$SOURCE" --repo "$REPO"
SNAPSHOT=$(find "$REPO/snapshots" -type f -name '*.json' | sort | head -n 1 | sed 's#.*/##; s/\.json$//')
echo 'Restore:'
time ./target/release/rustvault restore "$SNAPSHOT" "$RESTORED" --repo "$REPO"
echo 'Disk usage (KiB):'
du -sk "$SOURCE" "$REPO" "$RESTORED"
