# The model-backed Harness² worker: Harness² with its pinned OpenCode and JobBench,
# installed exactly as `harness2-setup jb` does. The network is needed only while this
# image is built; jobs run on an internal network whose only way out is the relay to the
# MROS model gateway, so the executor cannot reach Hugging Face, GitHub or anything else.
FROM ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58

# git and npm are what harness2-setup needs (npm only to install its pinned Bun).
RUN apt-get update \
 && apt-get install -y --no-install-recommends git ca-certificates nodejs npm \
 && rm -rf /var/lib/apt/lists/*
RUN useradd --uid 10001 --create-home --shell /usr/sbin/nologin harness \
 && mkdir -p /opt/harness2 /opt/mros /work && chown harness:harness /opt/harness2 /opt/mros /work

COPY --chown=harness:harness harness2-src.tar /tmp/harness2-src.tar
USER harness
WORKDIR /opt/harness2
ENV UV_CACHE_DIR=/tmp/uv-cache PYTHONDONTWRITEBYTECODE=1 HF_HUB_DISABLE_TELEMETRY=1
# An editable install keeps Harness²'s ROOT (dependencies/, runs/) inside /opt/harness2.
RUN tar -xf /tmp/harness2-src.tar -C /opt/harness2 && rm /tmp/harness2-src.tar \
 && uv venv --python 3.12 .venv \
 && uv pip install --python .venv/bin/python -e '.[render]' \
 && rm -rf /tmp/uv-cache
ENV PATH=/opt/harness2/.venv/bin:$PATH

# Pinned OpenCode (+ compat patch), Bun 1.3.11, job-bench-eval (+ patch, overlays, locked
# venv) and the JobBench dataset, whose revision setup records.
RUN harness2-setup jb \
 && rm -rf /tmp/uv-cache /home/harness/.npm /home/harness/.bun/install/cache /home/harness/.cache

# What the agent must not see is kept apart from the tasks: each task's rubrics and task
# card, and the files it expects the agent to find online. A rollout runs with an empty,
# read-only mount over /opt/mros/withheld, so none of it is reachable there; judging
# runs in a separate container that sees it through the links left in the dataset.
RUN set -eu; cd /opt/harness2/dependencies/job-bench-eval/dataset/main; \
    for f in */*/RUBRICS.json */*/task_card.md */*/files_required_to_search; do \
      [ -e "$f" ] || continue; mkdir -p "/opt/mros/withheld/$(dirname "$f")"; \
      mv "$f" "/opt/mros/withheld/$f"; ln -s "/opt/mros/withheld/$f" "$f"; \
    done; \
    echo "withheld: $(find /opt/mros/withheld -name RUBRICS.json | wc -l) rubric files, $(find /opt/mros/withheld -name task_card.md | wc -l) task cards, $(find /opt/mros/withheld -maxdepth 3 -name files_required_to_search | wc -l) search folders"

# OpenCode reaches both model APIs only through the gateway, with the job's grant token.
# Its providers come only from MROS's config: the models.dev catalog is neither fetched
# (there is no network to fetch it over) nor merged in.
COPY --chown=harness:harness opencode.json /opt/mros/opencode.json
ENV OPENCODE_CONFIG=/opt/mros/opencode.json \
    MROS_GATEWAY_URL=http://gateway:8080/v1 \
    OPENCODE_DISABLE_MODELS_FETCH=1 \
    OPENCODE_DISABLE_AUTOUPDATE=1 \
    OPENCODE_DISABLE_SHARE=1

WORKDIR /work
ENTRYPOINT []
CMD ["harness2-check", "--bench", "jb"]
