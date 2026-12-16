#!/bin/sh
# Builds and tests splsh inside a container of the target Linux.
set -eu

case "$TARGET" in
  *-unknown-linux-musl)
    # musl builds are fully static: they run on any Linux of that architecture
    apk add --no-cache build-base
    ;;
  armv7-unknown-linux-gnueabihf)
    apt-get update
    apt-get install -y --no-install-recommends gcc libc6-dev
    ;;
  *)
    echo "Unsupported container build target: $TARGET" >&2
    exit 1
    ;;
esac

export CARGO_TARGET_DIR=/tmp/splsh-target
rustup target add "$TARGET" 2>/dev/null || true
cargo test --locked --target "$TARGET"
cargo build --locked --release --target "$TARGET"
binary="$CARGO_TARGET_DIR/$TARGET/release/splsh"
sh .github/scripts/smoke-test.sh "$binary"
install -m755 "$binary" /output/splsh
