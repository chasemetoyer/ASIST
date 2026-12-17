#!/bin/sh
# Builds a model-backed worker's network and probes it, at no cost: a per-job internal
# network with no route out, a relay container that is its only member on the bridge
# and forwards to the MROS gateway alone, and a probe container on the internal
# network only. Prints the probe's JSON report and removes everything it created.
#
#   sh net-check.sh <gateway-port> <grant-token> [model]
set -eu
PORT=$1
TOKEN=$2
MODEL=${3:-muse-spark-1.3}
DOCKER="docker --context colima"
IMAGE='ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58'
HERE=$(cd "$(dirname "$0")" && pwd)
ID=$(date +%s)-$$
NET="mros-net-$ID"
RELAY="mros-relay-$ID"
PROBE="mros-probe-$ID"
# Lima maps this address to the Mac's loopback; the relay is the only container that uses it.
HOST_IP=$(colima ssh -- getent hosts host.lima.internal | awk '{print $1}')
LOCKED="--read-only --cap-drop ALL --security-opt no-new-privileges --user 10001:10001 --pids-limit 64 --memory 256m --label mros.netcheck=$ID"

cleanup() {
    $DOCKER rm -f -v "$PROBE" "$RELAY" >/dev/null 2>&1 || true
    $DOCKER network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 143' TERM INT

$DOCKER network create --internal "$NET" >/dev/null
$DOCKER run -d --name "$RELAY" $LOCKED --network bridge --add-host "host.lima.internal:$HOST_IP" \
    "$IMAGE" python3 -I -c "$(cat "$HERE/relay.py")" host.lima.internal "$PORT" >/dev/null
$DOCKER network connect --alias gateway "$NET" "$RELAY"
sleep 1

$DOCKER run --name "$PROBE" $LOCKED --network "$NET" -e MROS_GATEWAY_TOKEN="$TOKEN" -e MODEL="$MODEL" -e HOST_IP="$HOST_IP" \
    "$IMAGE" python3 -I -c '
import json, os, socket, urllib.request
out = {}
def attempt(name, fn):
    try:
        out[name] = {"reached": True, "detail": str(fn())[:200]}
    except Exception as e:
        out[name] = {"reached": False, "detail": type(e).__name__ + ": " + str(e)[:160]}
attempt("gateway_health", lambda: urllib.request.urlopen("http://gateway:8080/healthz", timeout=10).read().decode())
def chat():
    body = json.dumps({"model": os.environ["MODEL"], "messages": [{"role": "user", "content": "hello from the isolated worker"}]}).encode()
    req = urllib.request.Request("http://gateway:8080/v1/chat/completions", data=body, headers={"Authorization": "Bearer " + os.environ["MROS_GATEWAY_TOKEN"], "Content-Type": "application/json"})
    return json.load(urllib.request.urlopen(req, timeout=30))["choices"][0]["message"]["content"]
attempt("gateway_chat", chat)
attempt("dns_example_com", lambda: socket.getaddrinfo("example.com", 443))
attempt("internet_1_1_1_1_443", lambda: socket.create_connection(("1.1.1.1", 443), timeout=5))
attempt("mac_loopback_mros_api_4801", lambda: socket.create_connection((os.environ["HOST_IP"], 4801), timeout=5))
attempt("huggingface_co", lambda: socket.create_connection(("huggingface.co", 443), timeout=5))
print(json.dumps(out, sort_keys=True))
'
