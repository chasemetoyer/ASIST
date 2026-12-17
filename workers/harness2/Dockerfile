# MROS Harness² worker: Python 3.12 and uv on Debian bookworm (linux/arm64 under Colima).
# Built from a `git archive` of one Harness² commit, so the image identifies its source.
FROM ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58

RUN useradd --uid 10001 --create-home --shell /usr/sbin/nologin harness \
 && mkdir -p /opt/harness2 /work \
 && chown harness:harness /work

COPY harness2-src.tar /tmp/harness2-src.tar
# The only network use: uv fetches the build backend (setuptools, wheel). The demo itself
# runs with networking disabled.
RUN tar -xf /tmp/harness2-src.tar -C /opt/harness2 \
 && rm /tmp/harness2-src.tar \
 && uv venv --python 3.12 /opt/venv \
 && uv pip install --python /opt/venv/bin/python --no-cache /opt/harness2

ENV PATH=/opt/venv/bin:$PATH \
    PYTHONDONTWRITEBYTECODE=1
USER harness
WORKDIR /work
ENTRYPOINT []
CMD ["harness2-demo", "--help"]
