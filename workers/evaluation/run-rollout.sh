#!/bin/sh
# R1.0: one evaluation rollout in a container of its own. It runs OpenCode on MROS's rendered
# session (the same rendering a production assignment gets), with the run script production
# uses. Its network reaches only MROS's gateway and MROS's evaluation API, each through a relay
# fixed to its one address:
# - `gateway:8080`, the gateway relay, as the Harness² worker reaches the gateway;
# - `127.0.0.1:<agent-port>`, where production's `orx` finds the agent API. The rollout runs in
#   a sidecar's network namespace, on the internal network only, whose relay listens there and
#   forwards to `evaluation:8080`, the evaluation relay, which forwards to the evaluation API.
#
#   sh run-rollout.sh <gateway-port> <image> <dir> <timeout-seconds> <evaluation-port> <agent-port>
#
# MROS writes <dir>/in:
# - `work.tar`: the rollout's /work, laid out as a production assignment's folders are. What
#   the agent may only read (its assignment folder: the input, the rendered harness, the run
#   script; MROS's empty folder and git configuration) is owned by uid 10002; its workspace,
#   temp folder and session store by the agent, uid 10001. `docker cp` keeps that ownership,
#   so nothing is unpacked inside the container.
# - `env`: the session's variables, with its gateway token. MROS removes it when this ends.
# - `message.txt`: its opening message.
#
# This script leaves in <dir>/out:
# - `events.jsonl`: OpenCode's stream, and `stderr.log`;
# - `workspace.tar`: the workspace as the turn left it;
# - `serve.log`: the OpenCode server's log;
# - `exit-code`, and `timed-out` if the time limit stopped it.
#
# Nothing the container hands back is unpacked on the Mac: the workspace stays a tar.
set -eu
PORT=$1
IMAGE=$2
DIR=$3
TIMEOUT=$4
EVALUATION_PORT=$5
AGENT_PORT=$6
DOCKER="docker --context colima"
RELAY_IMAGE='ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58'
HERE=$(cd "$(dirname "$0")" && pwd)
ID=$(basename "$DIR" | tr -c 'A-Za-z0-9_-' '-' | cut -c1-40)
NET="mros-evnet-$ID"
RELAY="mros-evrelay-$ID"
EVAPI="mros-evapi-$ID"
SIDE="mros-evside-$ID"
BOX="mros-eval-$ID"
LABEL="--label mros.evaluation=$ID"
LOCKED="--cap-drop ALL --security-opt no-new-privileges --user 10001:10001"

if ! colima status >/dev/null 2>&1; then
    echo "The Colima worker is not running: start it on Harness Evolution, then run this again." >&2
    exit 3
fi
HOST_IP=$(colima ssh -- getent hosts host.lima.internal | awk '{print $1}')
# The message, byte for byte: a command substitution alone would drop trailing newlines.
MESSAGE=$(cat "$DIR/in/message.txt"; printf x)
MESSAGE=${MESSAGE%x}

KILLER=""
stop_killer() {
    if [ -n "$KILLER" ]; then
        pkill -P "$KILLER" 2>/dev/null || true
        kill "$KILLER" 2>/dev/null || true
        KILLER=""
    fi
}
cleanup() {
    stop_killer
    # The rollout first: it is in the sidecar's network namespace.
    $DOCKER rm -f -v "$BOX" >/dev/null 2>&1 || true
    ids=$($DOCKER ps -aq --filter "label=mros.evaluation=$ID" 2>/dev/null || true)
    [ -z "$ids" ] || $DOCKER rm -f -v $ids >/dev/null 2>&1 || true
    $DOCKER network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 143' TERM INT

mkdir -p "$DIR/out"
$DOCKER network create --internal "$NET" >/dev/null
$DOCKER run -d --name "$RELAY" $LABEL $LOCKED --read-only --memory 256m --pids-limit 64 --network bridge \
    --add-host "host.lima.internal:$HOST_IP" "$RELAY_IMAGE" python3 -I -c "$(cat "$HERE/relay.py")" host.lima.internal "$PORT" >/dev/null
$DOCKER network connect --alias gateway "$NET" "$RELAY"
$DOCKER run -d --name "$EVAPI" $LABEL $LOCKED --read-only --memory 256m --pids-limit 64 --network bridge \
    --add-host "host.lima.internal:$HOST_IP" "$RELAY_IMAGE" python3 -I -c "$(cat "$HERE/relay.py")" host.lima.internal "$EVALUATION_PORT" >/dev/null
$DOCKER network connect --alias evaluation "$NET" "$EVAPI"
# The sidecar: on the internal network only. Its loopback answers at the agent API's port.
$DOCKER run -d --name "$SIDE" $LABEL $LOCKED --read-only --memory 128m --pids-limit 32 --network "$NET" \
    "$RELAY_IMAGE" python3 -I -c "$(cat "$HERE/relay.py")" evaluation 8080 127.0.0.1 "$AGENT_PORT" >/dev/null
tries=0
until $DOCKER logs "$SIDE" 2>/dev/null | grep -q "^relay 127.0.0.1:$AGENT_PORT "; do
    tries=$((tries + 1))
    if [ "$tries" -gt 50 ]; then
        echo "The evaluation API's relay in the rollout's network did not start." >&2
        exit 4
    fi
    sleep 0.2
done

# The rollout: its /work arrives as one tar with its ownership kept; then MROS's run script
# runs OpenCode in the workspace, as production's does. Its root is read-only, /tmp included,
# as production's sandbox refuses /tmp outside the assignment's own temp folder. Its network is
# the sidecar's: the internal network, and the sidecar's loopback.
$DOCKER create --name "$BOX" $LABEL $LOCKED --network "container:$SIDE" --read-only \
    --volume /work --cpus 2 --memory 3g --memory-swap 3g --pids-limit 1024 --env-file "$DIR/in/env" \
    "$IMAGE" sh -c 'cd /work/workspace && exec sh /work/assignment/run-opencode.sh "$@"' rollout /opt/opencode/opencode "$MESSAGE" >/dev/null
$DOCKER cp - "$BOX:/work" < "$DIR/in/work.tar"
code=0
# The time limit. Its own output goes nowhere, so it holds none of this script's pipes open.
( sleep "$TIMEOUT"; : > "$DIR/out/timed-out"; $DOCKER kill "$BOX" ) </dev/null >/dev/null 2>&1 &
KILLER=$!
$DOCKER start --attach "$BOX" > "$DIR/out/events.jsonl" 2> "$DIR/out/stderr.log" || code=$?
stop_killer
$DOCKER cp "$BOX:/work/workspace" - > "$DIR/out/workspace.tar" 2>/dev/null || rm -f "$DIR/out/workspace.tar"
$DOCKER cp "$BOX:/work/tmp/opencode-serve.log" "$DIR/out/serve.log" 2>/dev/null || true
printf '%s' "$code" > "$DIR/out/exit-code"
