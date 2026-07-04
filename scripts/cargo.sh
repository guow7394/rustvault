#!/bin/sh
# Run Cargo even when a Homebrew rustup installation has missing proxy links.
set -eu

if command -v cargo >/dev/null 2>&1 && command -v rustc >/dev/null 2>&1; then
    exec cargo "$@"
fi

if command -v rustup >/dev/null 2>&1; then
    TOOLCHAIN_BIN=$(dirname "$(rustup which rustc)")
    PATH="$TOOLCHAIN_BIN:$PATH"
    export PATH
    exec "$TOOLCHAIN_BIN/cargo" "$@"
fi

echo 'error: Rust is not installed; install it from https://rustup.rs/' >&2
exit 127

