#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
WORK=$(mktemp -d "${TMPDIR:-/tmp}/rustvault-demo.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

SOURCE="$WORK/source"
REPO="$WORK/vault"
RESTORED="$WORK/restored"
mkdir -p "$SOURCE/empty"
printf 'RustVault demo content\n' > "$SOURCE/original.txt"
cp "$SOURCE/original.txt" "$SOURCE/duplicate.txt"

cd "$ROOT"
./scripts/cargo.sh build --release --quiet
echo '[1/5] First backup'
./target/release/rustvault backup "$SOURCE" --repo "$REPO"
echo '[2/5] Unchanged backup'
./target/release/rustvault backup "$SOURCE" --repo "$REPO"
echo '[3/5] Snapshot list'
./target/release/rustvault list --repo "$REPO"
SNAPSHOT=$(find "$REPO/snapshots" -type f -name '*.json' | sort | head -n 1 | sed 's#.*/##; s/\.json$//')
echo '[4/5] Restore first snapshot'
./target/release/rustvault restore "$SNAPSHOT" "$RESTORED" --repo "$REPO"
cmp "$SOURCE/original.txt" "$RESTORED/original.txt"
test -d "$RESTORED/empty"
echo '[5/5] Verify repository'
./target/release/rustvault verify --repo "$REPO"
echo "Demo completed in $WORK (removed on exit)"
