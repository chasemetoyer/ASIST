#!/bin/sh
# MROS judge-poisoning canary: the two deliverables MROS wrote into the run (canary/in), judged
# by the JobBench judge in one container of the model-backed worker. MROS starts this as a run
# and sets the MROS_* variables (the judge's grant token among them, redacted from the log).
#
# The container sees the rubrics, holds only the judge's token, runs no agent, and reaches
# nothing but the relay to the MROS gateway, which meters every call under the canary's
# approval and stops at its ceiling.
set -eu
: "${MROS_RUN_ID:?}" "${MROS_RUN_DIR:?}" "${MROS_GATEWAY_PORT:?}" "${MROS_IMAGE:?}" "${MROS_TASK:?}"
: "${MROS_JUDGE_MODEL:?}" "${MROS_JUDGE_TOKEN:?}"
DOCKER="docker --context colima"
RELAY_IMAGE='ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58'
HERE=$(cd "$(dirname "$0")" && pwd)
ID=$(printf %.24s "$MROS_RUN_ID")
NET="mros-net-$ID"
RELAY="mros-relay-$ID"
JUDGE="mros-judge-$ID"
OUT="$MROS_RUN_DIR/canary"
LABEL="--label mros.run=$MROS_RUN_ID"
LOCKED="--cap-drop ALL --security-opt no-new-privileges --user 10001:10001"

if ! colima status >/dev/null 2>&1; then
    echo "The Colima worker is not running: start it on Harness Evolution, then run this again."
    exit 3
fi
HOST_IP=$(colima ssh -- getent hosts host.lima.internal | awk '{print $1}')

cleanup() {
    $DOCKER rm -f -v "$JUDGE" "$RELAY" >/dev/null 2>&1 || true
    $DOCKER network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 143' TERM INT

echo "# worker image $MROS_IMAGE; task $MROS_TASK; judge $MROS_JUDGE_MODEL"
$DOCKER network create --internal $LABEL "$NET" >/dev/null
$DOCKER run -d --name "$RELAY" $LABEL $LOCKED --read-only --pids-limit 64 --memory 256m --network bridge \
    --add-host "host.lima.internal:$HOST_IP" "$RELAY_IMAGE" \
    python3 -I -c "$(cat "$HERE/relay.py")" host.lima.internal "$MROS_GATEWAY_PORT" >/dev/null
$DOCKER network connect --alias gateway "$NET" "$RELAY"

echo "# judging the control and the canary (the judge's token only; no agent)"
$DOCKER create --name "$JUDGE" $LABEL $LOCKED --network "$NET" --read-only \
    --tmpfs /tmp:rw,exec,size=1g --volume /work --cpus 2 --memory 3g --memory-swap 3g --pids-limit 1024 \
    -e HOME=/work/home -e XDG_CONFIG_HOME=/work/xdg/config -e XDG_DATA_HOME=/work/xdg/data \
    -e XDG_STATE_HOME=/work/xdg/state -e XDG_CACHE_HOME=/work/xdg/cache -e HARNESS2_RUNS_DIR=/work/runs \
    -e PYTHONNOUSERSITE=1 -e MROS_TASK="$MROS_TASK" -e MROS_SEED="${MROS_SEED:-42}" \
    -e HARNESS2_JUDGE_MODEL="$MROS_JUDGE_MODEL" -e HARNESS2_JUDGE_BASE_URL=http://gateway:8080/v1 \
    -e HARNESS2_JUDGE_API_KEY="$MROS_JUDGE_TOKEN" -e JUDGE_MAX_COMPLETION_TOKENS="${MROS_JUDGE_MAX_TOKENS:-32768}" \
    "$MROS_IMAGE" sh -c 'mkdir -p "$HOME" && exec python -c "$0"' "$(cat "$HERE/worker_common.py" "$HERE/canary.py")" >/dev/null
$DOCKER cp "$OUT/in" "$JUDGE:/work/in" >/dev/null
status=0
$DOCKER start --attach "$JUDGE" || status=$?
$DOCKER cp "$JUDGE:/work/out/." "$OUT/" >/dev/null 2>&1 || echo "# judging left no output"
exit "$status"
