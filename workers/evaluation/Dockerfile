# R1.0: the evaluation environment, reproducing a production MROS assignment in a container.
#
# - OpenCode: the official Linux arm64 build of the version production runs, from its
#   GitHub release, its checksum verified by MROS before every build (src/evaluation.rs).
# - orx: MROS's own, built for Linux from this MROS's source with no network (Dockerfile.orx),
#   first on the command path as production's is.
# - Python: the minor version production's sandbox has (the Command Line Tools' 3.9).
# - zsh: the shell OpenCode's bash tool runs commands in, as production's SHELL says.
# - git and nc: what the agent's work and MROS's run script use.
# - The agent runs as uid 10001 ("agent", its home in its temp folder, as production's). What
#   it may only read arrives owned by uid 10002 (src/evaluation.rs writes /work that way).
#
# Built only in the Colima VM. The base image is pinned by digest; installing its packages is
# the only step with network access. The Debian packages are not pinned: MROS records the
# versions an image has (`docs/EVALUATION.md`).
ARG ORX_IMAGE
FROM ${ORX_IMAGE} AS orx

FROM python:3.9-slim-bookworm@sha256:a02e9c5406c416c504d6c9a1a306ff4080c3173f1008d192f953bd20382a2d5c
RUN apt-get update \
    && apt-get install -y --no-install-recommends git ca-certificates netcat-openbsd zsh \
    && rm -rf /var/lib/apt/lists/*
ADD opencode-linux-arm64.tar.gz /opt/opencode/
RUN /opt/opencode/opencode --version
COPY --from=orx /orx /opt/mros/bin/orx
RUN groupadd -g 10001 agent \
    && useradd -u 10001 -g 10001 -M -d /work/tmp/home -s /bin/zsh agent \
    && mkdir -p /work
USER 10001:10001
