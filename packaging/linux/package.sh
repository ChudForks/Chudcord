#!/bin/sh
# Packs a release build into dist/Chudcord-<version>-linux-<arch>.tar.gz with
# its .sha256. Run from the repository root after
# `cargo build --release -p chudcord`.
set -eu

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
arch=$(uname -m)
case "$arch" in
    x86_64|aarch64) ;;
    *) echo "Unsupported architecture: $arch" >&2; exit 1 ;;
esac
name="Chudcord-$version-linux-$arch"
stage="dist/$name"

rm -rf "$stage"
mkdir -p "$stage"
install -m 755 target/release/chudcord "$stage/chudcord"
install -m 644 apps/chudcord/assets/icon-256.png "$stage/chudcord.png"
install -m 644 packaging/linux/chudcord.desktop "$stage/chudcord.desktop"
install -m 755 packaging/linux/install.sh "$stage/install.sh"
install -m 644 LICENSE "$stage/LICENSE"
install -m 644 THIRD_PARTY_NOTICES.md "$stage/THIRD_PARTY_NOTICES.md"

tar -C dist -czf "dist/$name.tar.gz" "$name"
(cd dist && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
rm -rf "$stage"
echo "dist/$name.tar.gz"
