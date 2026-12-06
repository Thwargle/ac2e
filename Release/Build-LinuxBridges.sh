#!/bin/sh
# Run inside the official Rust Bookworm image with this checkout mounted read-only at /src.
set -eu
apt-get update -qq
apt-get install -y -qq --no-install-recommends libasound2-dev pkg-config python3 >/dev/null
for pair in Network:ac2-network-bridge Audio:ac2-audio-player; do
    manifest=/src/${pair%%:*}/Bridge/Cargo.toml
    binary=${pair#*:}
    cargo build --release --locked --manifest-path "$manifest" --bin "$binary"
    install -m 755 "$CARGO_TARGET_DIR/release/$binary" "/out/$binary"
done
python3 /src/Release/bridge_notices.py /src /out/Notices x86_64-unknown-linux-gnu
