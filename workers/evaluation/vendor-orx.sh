#!/bin/sh
# R1.0: vendors the crates MROS's `orx` needs for its Linux build, out of your local cargo cache
# and with no network: exactly the versions and checksums of workers/evaluation/orx/Cargo.lock,
# which are MROS's own (a unit test checks). MROS's evaluation image then builds `orx` from them
# inside Colima, also with no network (src/evaluation.rs). Run it once, and again only when that
# Cargo.lock changes.
#
#   sh workers/evaluation/vendor-orx.sh [<MROS data folder>]      prints where they are
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
DATA=${1:-"$HOME/Library/Application Support/MROS"}
# The folder names the hash of the Cargo.lock it matches (MROS computes the same).
LOCK=$(shasum -a 256 "$HERE/orx/Cargo.lock" | cut -c1-12)
DEST="$DATA/tools/orx-vendor/$LOCK"
if [ ! -d "$DEST/vendor" ]; then
    mkdir -p "$DEST"
    cargo vendor --offline --locked --manifest-path "$HERE/orx/Cargo.toml" "$DEST/vendor.partial" > /dev/null
    mv "$DEST/vendor.partial" "$DEST/vendor"
fi
echo "$DEST/vendor"
