#!/bin/sh
# Runs the official deterministic `harness2-demo` in an isolated Colima container and
# copies its output into "$MROS_RUN_DIR/harness2/".
#
# Isolation: no network, no host mounts, no environment variables passed in, non-root
# user, all capabilities dropped, no privilege escalation, CPU/memory/PID limits.
# The image is built from `git archive` of one Harness² commit (uncommitted changes in
# the checkout are never used). Cancelling the MROS run removes the container.
#
# usage: sh run-demo.sh --source <harness2 checkout> [--k N] [--mode parallel|sequential|both]
set -eu

SOURCE=""
K=2
MODE=both
while [ $# -gt 0 ]; do
  case "$1" in
    --source) SOURCE=$2; shift 2 ;;
    --k) K=$2; shift 2 ;;
    --mode) MODE=$2; shift 2 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
: "${MROS_RUN_DIR:?run this through MROS}"
[ -n "$SOURCE" ] || { echo "--source is required" >&2; exit 2; }
case "$K" in *[!0-9]*|"") echo "--k must be a positive integer" >&2; exit 2 ;; esac
case "$MODE" in parallel|sequential|both) ;; *) echo "--mode must be parallel, sequential or both" >&2; exit 2 ;; esac

OUT="$MROS_RUN_DIR/harness2"
DOCKER="docker --context colima"
HERE=$(cd "$(dirname "$0")" && pwd)
CTX=$(mktemp -d)
CID=""
cleanup() {
  rm -rf "$CTX"
  # -v also removes the container's anonymous /work volume, which would otherwise pile up in the VM.
  [ -n "$CID" ] && $DOCKER rm -f -v "$CID" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 143' TERM INT

echo "== worker"
if ! colima status >/dev/null 2>&1; then
  echo "Colima is not running. Start it with: colima start" >&2
  exit 3
fi
$DOCKER version --format '   docker engine {{.Server.Version}} ({{.Server.Os}}/{{.Server.Arch}})'

REV=$(git -C "$SOURCE" rev-parse HEAD)
DIRTY=$(git -C "$SOURCE" status --porcelain | wc -l | tr -d ' ')
echo "== harness2 $SOURCE @ $REV (uncommitted paths in the checkout: $DIRTY; only the commit is used)"
cp "$HERE/Dockerfile" "$CTX/Dockerfile"
git -C "$SOURCE" archive --format=tar -o "$CTX/harness2-src.tar" "$REV"

IMAGE="mros-harness2:$(printf '%.12s' "$REV")"
echo "== building $IMAGE"
$DOCKER build --quiet -t "$IMAGE" "$CTX" >/dev/null
IMAGE_ID=$($DOCKER image inspect --format '{{.Id}}' "$IMAGE")
# The Dockerfile pins its base by digest; report exactly that reference.
BASE_DIGEST=$(sed -n 's/^FROM //p' "$HERE/Dockerfile" | head -1)
echo "   image $IMAGE_ID"
echo "   base  $BASE_DIGEST"

CID=$($DOCKER create \
  --label "mros.run=${MROS_RUN_ID:-manual}" \
  --network none \
  --user 10001:10001 \
  --cpus 2 --memory 2g --memory-swap 2g --pids-limit 256 \
  --cap-drop ALL --security-opt no-new-privileges \
  --read-only --tmpfs /tmp:rw,size=64m \
  --volume /work \
  "$IMAGE" harness2-demo --output /work/out --k "$K" --mode "$MODE")
echo "== running harness2-demo --k $K --mode $MODE in $(printf '%.12s' "$CID") (network: none)"
STATUS=0
$DOCKER start --attach "$CID" || STATUS=$?

mkdir -p "$OUT"
$DOCKER cp "$CID:/work/out/." "$OUT/"
cat > "$OUT/worker.json" <<JSON
{
  "worker": "colima",
  "engine": "$($DOCKER version --format '{{.Server.Version}}')",
  "platform": "$($DOCKER version --format '{{.Server.Os}}/{{.Server.Arch}}')",
  "harness2": { "source": "$SOURCE", "commit": "$REV", "uncommittedPathsIgnored": $DIRTY },
  "image": { "tag": "$IMAGE", "id": "$IMAGE_ID", "base": "$BASE_DIGEST" },
  "command": ["harness2-demo", "--output", "/work/out", "--k", "$K", "--mode", "$MODE"],
  "isolation": { "network": "none", "user": "10001:10001", "mounts": "none", "env": "none",
                 "capabilities": "none", "noNewPrivileges": true, "readOnlyRoot": true,
                 "cpus": 2, "memory": "2g", "pids": 256 },
  "exitStatus": $STATUS
}
JSON
echo "== copied $(find "$OUT" -type f | wc -l | tr -d ' ') files to $OUT (exit $STATUS)"
exit "$STATUS"
