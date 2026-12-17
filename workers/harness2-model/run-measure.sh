#!/bin/sh
# MROS measured rollout: one Harness² JobBench rollout with the base harness and its
# judging, in two containers of the model-backed worker. MROS starts this as a run and
# sets the MROS_* variables (the grant tokens among them, redacted from the log).
#
#   1. The rollout container runs the agent with an empty, read-only mount over the
#      withheld rubrics, task cards and search files, and only the executor's token.
#      It is removed, and every process in it with it, before judging starts.
#   2. The judging container gets a fresh /work holding only what the rollout delivered,
#      sees the rubrics, holds only the judge's token, and runs no agent code.
#
# Both reach nothing but the relay to the MROS gateway, which meters every call under the
# run's approval and stops each role at its share of the ceiling.
set -eu
: "${MROS_RUN_ID:?}" "${MROS_RUN_DIR:?}" "${MROS_GATEWAY_PORT:?}" "${MROS_IMAGE:?}" "${MROS_TASK:?}"
: "${MROS_EXECUTOR_MODEL:?}" "${MROS_EXECUTOR_TOKEN:?}" "${MROS_JUDGE_MODEL:?}" "${MROS_JUDGE_TOKEN:?}"
DOCKER="docker --context colima"
RELAY_IMAGE='ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58'
HERE=$(cd "$(dirname "$0")" && pwd)
ID=$(printf %.24s "$MROS_RUN_ID")
NET="mros-net-$ID"
RELAY="mros-relay-$ID"
ROLL="mros-roll-$ID"
JUDGE="mros-judge-$ID"
OUT="$MROS_RUN_DIR/measure"
LABEL="--label mros.run=$MROS_RUN_ID"
LOCKED="--cap-drop ALL --security-opt no-new-privileges --user 10001:10001"

if ! colima status >/dev/null 2>&1; then
    echo "The Colima worker is not running: start it on Harness Evolution, then run this again."
    exit 3
fi
HOST_IP=$(colima ssh -- getent hosts host.lima.internal | awk '{print $1}')

cleanup() {
    $DOCKER rm -f -v "$ROLL" "$JUDGE" "$RELAY" >/dev/null 2>&1 || true
    $DOCKER network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 143' TERM INT

# A job container: the network, limits and settings both phases share.
job() {
    name=$1
    shift
    $DOCKER create --name "$name" $LABEL $LOCKED --network "$NET" --read-only \
        --tmpfs /tmp:rw,exec,size=1g --volume /work --cpus 2 --memory 3g --memory-swap 3g --pids-limit 1024 \
        -e HOME=/work/home -e XDG_CONFIG_HOME=/work/xdg/config -e XDG_DATA_HOME=/work/xdg/data \
        -e XDG_STATE_HOME=/work/xdg/state -e XDG_CACHE_HOME=/work/xdg/cache -e HARNESS2_RUNS_DIR=/work/runs \
        -e MROS_TASK="$MROS_TASK" -e MROS_TIMEOUT="${MROS_TIMEOUT:-1800}" \
        -e HARNESS2_SOLVER_MODEL="$MROS_EXECUTOR_MODEL" -e HARNESS2_IMPROVER_MODEL="$MROS_EXECUTOR_MODEL" \
        -e HARNESS2_JUDGE_MODEL="$MROS_JUDGE_MODEL" -e HARNESS2_JUDGE_BASE_URL=http://gateway:8080/v1 \
        "$@" "$MROS_IMAGE" sh -c 'mkdir -p "$HOME" && exec python -c "$0"' "$(cat "$HERE/worker_common.py" "$HERE/measure.py")" >/dev/null
}

echo "# worker image $MROS_IMAGE; task $MROS_TASK; executor $MROS_EXECUTOR_MODEL; judge $MROS_JUDGE_MODEL"
$DOCKER network create --internal $LABEL "$NET" >/dev/null
$DOCKER run -d --name "$RELAY" $LABEL $LOCKED --read-only --pids-limit 64 --memory 256m --network bridge \
    --add-host "host.lima.internal:$HOST_IP" "$RELAY_IMAGE" \
    python3 -I -c "$(cat "$HERE/relay.py")" host.lima.internal "$MROS_GATEWAY_PORT" >/dev/null
$DOCKER network connect --alias gateway "$NET" "$RELAY"
mkdir -p "$OUT"

echo "# phase 1: rollout (grading material withheld)"
job "$ROLL" --tmpfs /opt/mros/withheld:ro,size=16k,mode=0555 \
    -e MROS_PHASE=rollout -e MROS_EXECUTOR_EFFORT="${MROS_EXECUTOR_EFFORT:-}" -e MROS_GATEWAY_TOKEN="$MROS_EXECUTOR_TOKEN"
status=0
$DOCKER start --attach "$ROLL" || status=$?
$DOCKER cp "$ROLL:/work/out/." "$OUT/" >/dev/null 2>&1 || echo "# the rollout left no output"
$DOCKER rm -f -v "$ROLL" >/dev/null

if [ -f "$OUT/stage/rollout.json" ]; then
    echo "# phase 2: judging (a fresh container; the rollout's is gone)"
    job "$JUDGE" -e MROS_PHASE=judging -e PYTHONNOUSERSITE=1 \
        -e HARNESS2_JUDGE_API_KEY="$MROS_JUDGE_TOKEN" -e JUDGE_MAX_COMPLETION_TOKENS="${MROS_JUDGE_MAX_TOKENS:-32768}"
    $DOCKER cp "$OUT/stage" "$JUDGE:/work/stage" >/dev/null
    judged=0
    $DOCKER start --attach "$JUDGE" || judged=$?
    $DOCKER cp "$JUDGE:/work/out/." "$OUT/" >/dev/null 2>&1 || echo "# judging left no output"
    [ "$status" -ne 0 ] || status=$judged
fi
exit "$status"
