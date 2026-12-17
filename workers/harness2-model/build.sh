#!/bin/sh
# Builds the model-backed worker image in Colima from a `git archive` of the Harness²
# checkout (uncommitted changes are never used) and this directory. This is the only
# step with network access: GitHub (pinned checkouts), registry.npmjs.org (Bun and
# OpenCode's locked dependencies), PyPI (job-bench-eval's locked venv) and Hugging Face
# (the JobBench dataset).
#
#   sh build.sh <harness2-source>      prints the image tag on its last line
set -eu
SOURCE=$1
HERE=$(cd "$(dirname "$0")" && pwd)
DOCKER="docker --context colima"
COMMIT=$(git -C "$SOURCE" rev-parse HEAD)
# The tag names the Harness² commit and these build files (MROS computes the same hash), so
# a change to either gives a new image, and an approval records the image's digest.
WORKER=$(cat "$HERE/Dockerfile" "$HERE/opencode.json" "$HERE/build.sh" | shasum -a 256 | cut -c1-12)
TAG="mros-harness2-model:$(printf %.12s "$COMMIT")-$WORKER"
CTX=$(mktemp -d)
trap 'rm -rf "$CTX"' EXIT
git -C "$SOURCE" archive --format=tar -o "$CTX/harness2-src.tar" HEAD
cp "$HERE/Dockerfile" "$HERE/opencode.json" "$CTX/"
$DOCKER build -t "$TAG" "$CTX"
echo "$TAG"
