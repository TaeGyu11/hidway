#!/bin/sh
# Builds the Rust core for Android (arm64) and puts it where the app packs it.
# Needs: rustup target add aarch64-unknown-linux-musl (linker: rust-lld, see .cargo/config.toml).
set -e
cd "$(dirname "$0")/../.."
cargo build --release -p hidway-core --target aarch64-unknown-linux-musl
mkdir -p android/app/src/main/jniLibs/arm64-v8a
cp target/aarch64-unknown-linux-musl/release/hidway android/app/src/main/jniLibs/arm64-v8a/libhidway.so
echo "core -> android/app/src/main/jniLibs/arm64-v8a/libhidway.so"
