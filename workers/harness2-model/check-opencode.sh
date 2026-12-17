#!/bin/sh
# Runs Harness²'s pinned OpenCode inside the model-backed worker the way Harness² launches
# it (bun from source, the same permission fence), on a job network whose only way out is
# the relay to the MROS gateway. Prints OpenCode's JSON event stream and removes everything
# it created. Costs nothing when the gateway's provider endpoint is a local mock.
#
#   sh check-opencode.sh <image> <gateway-port> <grant-token> [provider/model]
set -eu
IMAGE=$1
PORT=$2
TOKEN=$3
MODEL=${4:-meta/muse-spark-1.3}
DOCKER="docker --context colima"
RELAY_IMAGE='ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58'
HERE=$(cd "$(dirname "$0")" && pwd)
ID=$(date +%s)-$$
NET="mros-net-$ID"
RELAY="mros-relay-$ID"
JOB="mros-job-$ID"
HOST_IP=$(colima ssh -- getent hosts host.lima.internal | awk '{print $1}')
LOCKED="--cap-drop ALL --security-opt no-new-privileges --user 10001:10001 --label mros.netcheck=$ID"

cleanup() {
    $DOCKER rm -f -v "$JOB" "$RELAY" >/dev/null 2>&1 || true
    $DOCKER network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 143' TERM INT

$DOCKER network create --internal "$NET" >/dev/null
$DOCKER run -d --name "$RELAY" $LOCKED --read-only --pids-limit 64 --memory 256m --network bridge \
    --add-host "host.lima.internal:$HOST_IP" "$RELAY_IMAGE" \
    python3 -I -c "$(cat "$HERE/../harness2/relay.py")" host.lima.internal "$PORT" >/dev/null
$DOCKER network connect --alias gateway "$NET" "$RELAY"
sleep 1

# Writable state lives under /work (an anonymous volume) and /tmp; the image stays read-only.
$DOCKER run --name "$JOB" $LOCKED --read-only --tmpfs /tmp:rw,exec,size=512m --volume /work \
    --cpus 2 --memory 2g --memory-swap 2g --pids-limit 512 --network "$NET" \
    -e MROS_GATEWAY_TOKEN="$TOKEN" -e MODEL="$MODEL" -e HOME=/work/home \
    -e XDG_CONFIG_HOME=/work/xdg/config -e XDG_DATA_HOME=/work/xdg/data \
    -e XDG_STATE_HOME=/work/xdg/state -e XDG_CACHE_HOME=/work/xdg/cache \
    "$IMAGE" sh -c '
        mkdir -p /work/ws "$HOME"
        export OPENCODE_PERMISSION="{\"external_directory\":{\"*\":\"deny\",\"/work/ws\":\"allow\",\"/work/ws/**\":\"allow\"}}"
        export OPENCODE_EXPERIMENTAL_OUTPUT_TOKEN_MAX=2048
        cd /opt/harness2/dependencies/opencode/packages/opencode
        exec /opt/harness2/dependencies/tools/node_modules/.bin/bun run --conditions=browser src/index.ts \
            run "Reply with the single word hello." --dir /work/ws --model "$MODEL" --title check --format json'
