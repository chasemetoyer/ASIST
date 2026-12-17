#!/bin/sh
# MROS refinement run: Harness² adapts its harness on the improvement tasks, then the base
# harness and each adopted harness run on held-out tasks the improver never saw. MROS
# starts this as a run and sets the MROS_* variables (the grant tokens among them, redacted
# from the log). Every step runs in a container of the model-backed worker, on a network
# whose only way out is the relay to the MROS gateway:
#
#   0. Mask check: the masks every sweep container gets hide the grading material and every
#      held-out task's folder.
#   1. Sweep: the improver's container runs Harness²'s sweep with those masks and asks for
#      each rollout through a file. This script runs each rollout in a container of its own,
#      keeps a copy of its output, and hands it back. All it takes from the improver's
#      container is the request id, and only in the form r<number>.
#   2. Adoption: what the sweep adopted, read and packed with no model and no network.
#   3. Held-out: the base harness and each adopted harness on every held-out task, one
#      container per rollout, with an executor token of their own.
#   4. Judging: the grading material and only the judge's token, on this script's copies,
#      under neutral labels. No agent code runs there.
#
# What the containers hand back stays a tar file here; only the drivers in the containers
# unpack it.
set -eu
set -f
: "${MROS_RUN_ID:?}" "${MROS_RUN_DIR:?}" "${MROS_GATEWAY_PORT:?}" "${MROS_IMAGE:?}"
: "${MROS_TRAIN_TASKS:?}" "${MROS_HELD_OUT_TASKS:?}" "${MROS_MODES:?}" "${MROS_K:?}" "${MROS_SEED:?}"
: "${MROS_REPEATS:?}" "${MROS_ARMS:?}" "${MROS_MAX_ROLLOUTS:?}"
: "${MROS_EXECUTOR_MODEL:?}" "${MROS_EXECUTOR_TOKEN:?}" "${MROS_IMPROVER_MODEL:?}" "${MROS_IMPROVER_TOKEN:?}"
: "${MROS_HELD_OUT_TOKEN:?}" "${MROS_JUDGE_MODEL:?}" "${MROS_JUDGE_TOKEN:?}"
DOCKER="docker --context colima"
RELAY_IMAGE='ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58'
HERE=$(cd "$(dirname "$0")" && pwd)
ID=$(printf %.20s "$MROS_RUN_ID")
NET="mros-net-$ID"
RELAY="mros-relay-$ID"
IMPROVER="mros-improver-$ID"
JOB="mros-job-$ID"
OUT="$MROS_RUN_DIR/refine"
LABEL="--label mros.run=$MROS_RUN_ID"
LOCKED="--cap-drop ALL --security-opt no-new-privileges --user 10001:10001"
DATASET=/opt/harness2/dependencies/job-bench-eval/dataset/main
DRIVER=$(cat "$HERE/worker_common.py" "$HERE/refine.py")
HELD_OUT_LIST=$(printf %s "$MROS_HELD_OUT_TASKS" | tr , ' ')
WITHHELD_MASK="--tmpfs /opt/mros/withheld:ro,size=16k,mode=0555"
HELD_OUT_MASKS=""
for t in $HELD_OUT_LIST; do
    HELD_OUT_MASKS="$HELD_OUT_MASKS --tmpfs $DATASET/$t:ro,size=16k,mode=0555"
done
MODELS="-e HARNESS2_SOLVER_MODEL=$MROS_EXECUTOR_MODEL -e HARNESS2_IMPROVER_MODEL=$MROS_IMPROVER_MODEL -e HARNESS2_JUDGE_MODEL=$MROS_JUDGE_MODEL"
SWEEP="-e MROS_TRAIN_TASKS=$MROS_TRAIN_TASKS -e MROS_MODES=$MROS_MODES -e MROS_K=$MROS_K -e MROS_SEED=$MROS_SEED"

if ! colima status >/dev/null 2>&1; then
    echo "The Colima worker is not running: start it on Harness Evolution, then run this again."
    exit 3
fi
HOST_IP=$(colima ssh -- getent hosts host.lima.internal | awk '{print $1}')

# This script's own record of what happened, which MROS imports as events when the run
# ends. Only this script writes it, and only from its own values: never from what a
# container printed.
event() {
    printf '{"at":%s,"kind":"%s"%s}\n' "$(date +%s)" "$1" "${2:+,$2}" >> "$OUT/events.jsonl"
}

LOGS=""
STORE_SAVED=""
cleanup() {
    [ -z "$LOGS" ] || kill "$LOGS" 2>/dev/null || true
    # A cancelled or failed sweep keeps its proposals, when there is time (MROS waits 30 s
    # before it kills the job, and removes leftover containers itself).
    if [ -z "$STORE_SAVED" ] && $DOCKER inspect "$IMPROVER" >/dev/null 2>&1; then
        $DOCKER cp "$IMPROVER:/work/runs" - > "$OUT/store-at-exit.tar" 2>/dev/null &
        saving=$!
        i=0
        while kill -0 "$saving" 2>/dev/null && [ "$i" -lt 15 ]; do sleep 1; i=$((i + 1)); done
        kill "$saving" 2>/dev/null || true
    fi
    ids=$($DOCKER ps -aq --filter "label=mros.run=$MROS_RUN_ID" 2>/dev/null || true)
    [ -z "$ids" ] || $DOCKER rm -f -v $ids >/dev/null 2>&1 || true
    $DOCKER network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 143' TERM INT

# A job container: the network, limits and settings every step shares. $1 is its name and
# $2 its memory; the rest are extra flags.
job() {
    name=$1 memory=$2
    shift 2
    $DOCKER create --name "$name" $LABEL $LOCKED --network "$NET" --read-only \
        --tmpfs /tmp:rw,exec,size=512m --volume /work --cpus 2 --memory "$memory" --memory-swap "$memory" --pids-limit 2048 \
        -e HOME=/work/home -e TMPDIR=/work/tmp -e XDG_CONFIG_HOME=/work/xdg/config -e XDG_DATA_HOME=/work/xdg/data \
        -e XDG_STATE_HOME=/work/xdg/state -e XDG_CACHE_HOME=/work/xdg/cache -e HARNESS2_RUNS_DIR=/work/runs \
        -e HARNESS2_JUDGE_BASE_URL=http://gateway:8080/v1 $MODELS $SWEEP \
        "$@" "$MROS_IMAGE" sh -c 'mkdir -p "$HOME" "$TMPDIR" && exec python -c "$0"' "$DRIVER" >/dev/null
}

# One sweep rollout: its request leaves the improver's container as a tar, the rollout
# runs in a fresh container, and its output goes back as a tar. The copy kept here is the
# one that is judged.
sweep_rollout() {
    rid=$1
    name="$JOB-$rid"
    request="$OUT/requests/$rid.tar"
    result="$OUT/inputs/sweep/$rid.tar"
    # At most 100 MB of it ever reaches this Mac.
    $DOCKER cp "$IMPROVER:/work/broker/requests/$rid" - 2>/dev/null | head -c 104857601 > "$request" || true
    if [ ! -s "$request" ]; then
        rm -f "$request"
        echo "# rollout $rid: its request could not be read"
        event rollout-refused "\"request\":\"$rid\",\"reason\":\"unreadable\""
        return 0
    fi
    if [ "$(wc -c < "$request")" -gt 104857600 ]; then
        rm -f "$request"
        echo "# rollout $rid refused: its request is over 100 MB"
        event rollout-refused "\"request\":\"$rid\",\"reason\":\"over 100 MB\""
        return 0
    fi
    echo "# rollout $rid"
    event rollout-started "\"request\":\"$rid\""
    job "$name" 3g $WITHHELD_MASK $HELD_OUT_MASKS -e MROS_PHASE=sweep-rollout -e MROS_REQUEST="$rid" \
        -e MROS_EXECUTOR_EFFORT="${MROS_EXECUTOR_EFFORT:-}" -e MROS_GATEWAY_TOKEN="$MROS_EXECUTOR_TOKEN"
    $DOCKER cp "$request" "$name:/work/request.tar"
    code=0
    $DOCKER start --attach "$name" || code=$?
    if $DOCKER cp "$name:/work/out/$rid" - > "$result" 2>/dev/null; then
        $DOCKER cp "$result" "$IMPROVER:/work/broker/results/$rid.tar" >/dev/null 2>&1 || true
        event rollout-ended "\"request\":\"$rid\",\"exit\":$code,\"output\":true"
    else
        rm -f "$result"
        echo "# rollout $rid left no output"
        event rollout-ended "\"request\":\"$rid\",\"exit\":$code,\"output\":false"
    fi
    $DOCKER rm -f -v "$name" >/dev/null
}

# The gateway refused the sweep executor at its share: no later sweep rollout can run.
starved() {
    [ -f "$OUT/control/executor-exhausted" ]
}

# One held-out rollout: $1 the task, $2 the arm (0 is the base harness), $3 its label,
# $4 the repeat. Only adopted arms receive the adopted harnesses.
held_out() {
    task=$1 arm=$2 label=$3 repeat=$4
    name="$JOB-$label"
    printf '%s\t%s\t%s\t%s\n' "$label" "$task" "$arm" "$repeat" >> "$OUT/inputs/plan.tsv"
    echo "# held-out rollout $label: $task, arm $arm, repeat $repeat"
    event held-out-started "\"label\":\"$label\",\"task\":\"$task\",\"arm\":$arm,\"repeat\":$repeat"
    job "$name" 3g $WITHHELD_MASK -e MROS_PHASE=held-out -e MROS_TASK="$task" -e MROS_ARM="$arm" -e MROS_LABEL="$label" \
        -e MROS_EXECUTOR_EFFORT="${MROS_EXECUTOR_EFFORT:-}" -e MROS_GATEWAY_TOKEN="$MROS_HELD_OUT_TOKEN" -e MROS_BASE_FINGERPRINT="${MROS_BASE_FINGERPRINT:-}"
    [ "$arm" -eq 0 ] || $DOCKER cp "$OUT/inputs/adoption.tar" "$name:/work/adoption.tar"
    # Arm 0 runs the run's base harness: Harness²'s stock one, or the registered version MROS gave.
    if [ "$arm" -eq 0 ] && [ -n "${MROS_BASE_FINGERPRINT:-}" ]; then
        $DOCKER cp "$OUT/base-harness.tar" "$name:/work/base-harness.tar"
    fi
    $DOCKER start --attach "$name" || true
    if $DOCKER cp "$name:/work/out/$label" - > "$OUT/inputs/heldout/$label.tar" 2>/dev/null; then
        event held-out-ended "\"label\":\"$label\",\"output\":true"
    else
        rm -f "$OUT/inputs/heldout/$label.tar"
        echo "# held-out rollout $label left no output"
        event held-out-ended "\"label\":\"$label\",\"output\":false"
    fi
    $DOCKER rm -f -v "$name" >/dev/null
}

echo "# worker image $MROS_IMAGE; improvement tasks $MROS_TRAIN_TASKS; held out $MROS_HELD_OUT_TASKS; modes $MROS_MODES; k=$MROS_K; seed $MROS_SEED"
mkdir -p "$OUT/requests" "$OUT/inputs/sweep" "$OUT/inputs/heldout" "$OUT/control"
event job-started
$DOCKER network create --internal $LABEL "$NET" >/dev/null
$DOCKER run -d --name "$RELAY" $LABEL $LOCKED --read-only --pids-limit 64 --memory 256m --network bridge \
    --add-host "host.lima.internal:$HOST_IP" "$RELAY_IMAGE" \
    python3 -I -c "$(cat "$HERE/relay.py")" host.lima.internal "$MROS_GATEWAY_PORT" >/dev/null
$DOCKER network connect --alias gateway "$NET" "$RELAY"

echo "# step 0: the masks every sweep container gets"
# No agent runs here, so its output is kept as the run's record of the masks.
masks=0
$DOCKER run --rm $LABEL $LOCKED --network none --read-only --tmpfs /tmp:rw,size=64m $WITHHELD_MASK $HELD_OUT_MASKS \
    -e HOME=/tmp -e HARNESS2_RUNS_DIR=/tmp/runs -e MROS_PHASE=mask-check -e MROS_HELD_OUT_TASKS="$MROS_HELD_OUT_TASKS" \
    $MODELS $SWEEP "$MROS_IMAGE" python -c "$DRIVER" > "$OUT/inputs/mask-check.txt" || masks=$?
cat "$OUT/inputs/mask-check.txt"
event mask-check "\"exit\":$masks"
[ "$masks" -eq 0 ]

echo "# step 1: Harness² adapts on the improvement tasks; each rollout gets a container of its own"
job "$IMPROVER" 3500m $WITHHELD_MASK $HELD_OUT_MASKS -e MROS_PHASE=sweep -e MROS_IMPROVER_EFFORT="${MROS_IMPROVER_EFFORT:-}" \
    -e MROS_GATEWAY_TOKEN="$MROS_IMPROVER_TOKEN" -e HARNESS2_JUDGE_API_KEY=unused-the-sweep-never-scores -e MROS_BASE_FINGERPRINT="${MROS_BASE_FINGERPRINT:-}"
# A registered base harness (H4's option): the files MROS wrote from the registry.
if [ -n "${MROS_BASE_FINGERPRINT:-}" ]; then
    echo "# the run starts from a registered harness version, not Harness²'s stock harness"
    $DOCKER cp "$OUT/base-harness.tar" "$IMPROVER:/work/base-harness.tar"
fi
$DOCKER start "$IMPROVER" >/dev/null
$DOCKER logs -f "$IMPROVER" &
LOGS=$!
handled=" "
count=0
while [ "$($DOCKER inspect -f '{{.State.Running}}' "$IMPROVER" 2>/dev/null || echo false)" = true ]; do
    if starved; then
        echo "# the executor's share is spent, so no later rollout can run: stopping the sweep; adoption and judging go on with what exists"
        event sweep-stopped '"reason":"executor share exhausted"'
        $DOCKER stop -t 20 "$IMPROVER" >/dev/null 2>&1 || true
        break
    fi
    for rid in $($DOCKER exec "$IMPROVER" ls /work/broker/requests 2>/dev/null || true); do
        case "$rid" in r[1-9] | r[1-9][0-9] | r[1-9][0-9][0-9]) ;; *) continue ;; esac
        case "$handled" in *" $rid "*) continue ;; esac
        handled="$handled$rid "
        count=$((count + 1))
        if [ "$count" -gt "$MROS_MAX_ROLLOUTS" ]; then
            echo "# rollout $rid refused: the schedule allows $MROS_MAX_ROLLOUTS"
            event rollout-refused "\"request\":\"$rid\",\"reason\":\"over the schedule\""
        elif starved; then
            echo "# rollout $rid not run: the executor's share is spent"
            event rollout-refused "\"request\":\"$rid\",\"reason\":\"executor share exhausted\""
        else
            sweep_rollout "$rid"
        fi
        $DOCKER exec "$IMPROVER" touch "/work/broker/results/$rid.done" >/dev/null 2>&1 || true
    done
    sleep 2
done
wait "$LOGS" 2>/dev/null || true
LOGS=""
SWEEP_STATUS=$($DOCKER inspect -f '{{.State.ExitCode}}' "$IMPROVER")
echo "# the sweep ended with status $SWEEP_STATUS after $count rollout request(s)"
event sweep-ended "\"exit\":$SWEEP_STATUS,\"requests\":$count"
$DOCKER cp "$IMPROVER:/work/runs" - > "$OUT/store.tar" 2>/dev/null || rm -f "$OUT/store.tar"
STORE_SAVED=1
$DOCKER rm -f -v "$IMPROVER" >/dev/null

ADOPTED=1
if [ -f "$OUT/store.tar" ]; then
    echo "# step 2: what the sweep adopted (no model, no network)"
    ADOPT="$JOB-adopt"
    $DOCKER create --name "$ADOPT" $LABEL $LOCKED --network none --read-only --tmpfs /tmp:rw,size=256m --volume /work --memory 1g \
        -e HOME=/work/home -e TMPDIR=/work/tmp -e HARNESS2_RUNS_DIR=/work/runs -e MROS_PHASE=adopt $MODELS $SWEEP -e MROS_EDITABLE="${MROS_EDITABLE:-}" \
        "$MROS_IMAGE" sh -c 'mkdir -p "$HOME" "$TMPDIR" && exec python -c "$0"' "$DRIVER" >/dev/null
    $DOCKER cp "$OUT/store.tar" "$ADOPT:/work/store.tar"
    ADOPTED=0
    $DOCKER start --attach "$ADOPT" || ADOPTED=$?
    event adoption "\"exit\":$ADOPTED"
    $DOCKER cp "$ADOPT:/work/adoption" - > "$OUT/inputs/adoption.tar" 2>/dev/null || rm -f "$OUT/inputs/adoption.tar"
    $DOCKER rm -f -v "$ADOPT" >/dev/null
else
    echo "# step 2 skipped: the sweep left no store"
fi

if [ "$ADOPTED" -eq 0 ] && [ -f "$OUT/inputs/adoption.tar" ]; then
    echo "# step 3: the base harness and each adopted harness on the held-out tasks"
    n=0
    r=1
    while [ "$r" -le "$MROS_REPEATS" ]; do
        ti=0
        for t in $HELD_OUT_LIST; do
            ti=$((ti + 1))
            i=0
            # Arms take turns going first, so no arm always runs at the same point in time.
            while [ "$i" -le "$MROS_ARMS" ]; do
                n=$((n + 1))
                held_out "$t" $(( (i + r + ti) % (MROS_ARMS + 1) )) "h$n" "$r"
                i=$((i + 1))
            done
        done
        r=$((r + 1))
    done
else
    echo "# step 3 skipped: the sweep adopted no harness, so there is nothing to compare on held-out tasks"
fi

echo "# step 4: judging (the grading material and only the judge's token; no agent code)"
JUDGE="$JOB-judge"
job "$JUDGE" 3g -e MROS_PHASE=judge -e PYTHONNOUSERSITE=1 -e MROS_HELD_OUT_TASKS="$MROS_HELD_OUT_TASKS" \
    -e MROS_SWEEP_STATUS="$SWEEP_STATUS" -e HARNESS2_JUDGE_API_KEY="$MROS_JUDGE_TOKEN" \
    -e JUDGE_MAX_COMPLETION_TOKENS="${MROS_JUDGE_MAX_TOKENS:-32768}"
$DOCKER cp "$OUT/inputs" "$JUDGE:/work/in"
$DOCKER start --attach "$JUDGE" || true
$DOCKER cp "$JUDGE:/work/out/results.json" "$OUT/results.json" 2>/dev/null || echo "# judging left no results"
$DOCKER rm -f -v "$JUDGE" >/dev/null
event judging-ended "\"results\":$([ -f "$OUT/results.json" ] && echo true || echo false)"
# A sweep that stopped on an error fails the run, results or not; one with some failed
# tasks (status 2) does not, and the results show which.
[ -f "$OUT/results.json" ] && [ "$SWEEP_STATUS" -ne 1 ]
