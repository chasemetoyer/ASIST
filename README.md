<div align="center">

<h1><img src=".github/readme-assets/asist-mark.svg" alt="" width="56" align="absmiddle" /> A.S.I.S.T.</h1>

A local-first lab on your Mac where AI research agents work under your approvals.

<p><em>Autonomous Synthesis and Iterative Self-Training Lab</em><br />
<sub>In A.S.I.S.T., self-training means the lab revises its agents' working methods: their prompts, guardrails, skills and tool guidance. It never trains a model's weights.</sub></p>

<p>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="License: MIT" /></a>
<a href="https://github.com/chasemetoyer/ASIST/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/chasemetoyer/ASIST/ci.yml?branch=main&style=flat-square&label=CI" alt="CI status" /></a>
<img src="https://img.shields.io/badge/platform-macOS%20(Apple%20silicon)-lightgrey?style=flat-square" alt="Platform: macOS on Apple silicon" />
<img src="https://img.shields.io/badge/status-research%20preview-orange?style=flat-square" alt="Status: research preview" />
</p>

<p><picture><source media="(prefers-color-scheme: dark)" srcset=".github/readme-assets/asist-overview-dark.png"><img src=".github/readme-assets/asist-overview-light.png" alt="A.S.I.S.T.'s Overview page: research, agents, the work that needs you, latest results and spending against each ceiling" width="760" /></picture></p>

<hr />

<p>Give coding agents a research objective and a lab to work in. Codex, Claude Code and OpenCode plan the work, read the literature, run experiments and report back. While they work on an objective, each one runs in a macOS sandbox, under a mandate you sign, with every model call metered against a ceiling you set. The lab keeps each run's provenance, records every event, and decides when work is done by its own checks, never by the agent's word.</p>

<p><a href="#get-started"><b>Get started</b></a> · <a href="#how-it-works">How it works</a> · <a href="#status">Status</a> · <a href="docs/README.md">Documentation</a> · <a href="CONTRIBUTING.md">Contributing</a></p>

<p><sub>macOS on Apple silicon · build from source · no telemetry</sub></p>

</div>

## Get started

There are no prebuilt downloads yet. A.S.I.S.T. builds from source on a Mac with Apple silicon.

**You need:** the Xcode Command Line Tools (`xcode-select --install`), Rust (stable; tested with
1.92), Node.js 22.12 or later (tested with 24), Git, and Python 3 for the demo project's experiments.

```sh
git clone https://github.com/chasemetoyer/ASIST.git
cd ASIST
./scripts/build-macos-app.sh   # builds the UI, the release binary and dist/MROS.app (ad-hoc signed)
open dist/MROS.app
```

To install it, drag `dist/MROS.app` to `/Applications`. The script installs nothing outside the
repository. On first launch, macOS asks once to let the app use its Keychain item, where secret
values are kept. The app bundle carries the engine's internal name, MROS. Its window and pages are
A.S.I.S.T.

<details>
<summary>Use it from a terminal</summary>

The bundle's `Contents/MacOS/mros` is also the command-line tool:

```sh
mros up [--port 4801] [--no-browser]   # serve the UI at http://127.0.0.1:4801 and open it in your browser
mros app                               # open the desktop window
mros token                             # print the API token, for scripts and curl
mros tools install trackio             # install the pinned trackio, into A.S.I.S.T.'s data folder
mros audit-credentials                 # count credential-shaped values in the store (never a value)
mros --version
```

Every `/api` request needs the token from `<data dir>/api-token`, sent as the `x-mros-token`
header. `mros up` hands it to your browser in the URL fragment, which never goes over the network.
Approving spending and handling secrets also need the window's presence secret, which `mros up`
doesn't print in release builds. Data lives in `~/Library/Application Support/MROS` (override with
`MROS_DATA_DIR`).

</details>

<details>
<summary>What else you can connect</summary>

Everything below is optional, and nothing costs money until you approve it.

- **Agent CLIs:** Codex, Claude Code and OpenCode, installed and signed in by you. The Settings
  page shows which ones it finds.
- **Colima**, for the isolated Linux workers that Harness² refinement and evaluation runs use.
- **[Harness²](https://github.com/google-research/harness2)** (Google Research, Apache-2.0): the
  workers build it from your own checkout.
- **Model providers and compute:** Meta's Model API, Baseten and Modal, each added on the
  Providers & Spending page, with free checks before any paid call.
- **OpenResearch's agent skills:** imported read-only from your own checkout of
  [alphaXiv/OpenResearch](https://github.com/alphaXiv/OpenResearch) and answered by A.S.I.S.T.'s
  own `orx` command.

</details>

## How it works

**Use the agents you already have.** A.S.I.S.T. drives Codex, Claude Code and OpenCode as its
executors, on your own sign-ins or through its metering gateway. A chat is one turn at a time. An
objective is durable work in the lab's engine.

**Objectives come with a mandate you sign.** The mandate sets the budget, the time limits, the
number of workers, how deep follow-up work may go, which literature services the agents may use,
and the effects they may have. The engine splits the objective into tickets with priorities,
dependencies and completion checks that A.S.I.S.T. runs itself. Work survives the window closing
and the app restarting, and a waiting ticket costs nothing.

**Each assignment runs in a sandbox.** A macOS sandbox profile keeps the agent away from your home
folder and SSH keys. Its network goes through an egress proxy to its runtime's allowed hosts only,
and it works on a clone of the project rather than the original. Chats with an agent profile run
in the sandbox too. A plain chat, without a profile, runs your own agent CLI as you, outside it.

**Nothing is spent without your signature.** Every paid action is an approval card you sign in
the desktop window. Approving needs a presence secret that only the window holds, and decisions are
signed with a key in your Keychain, so editing the database grants nothing. Metered model calls go
through a loopback gateway that checks each call's worst case against your ceiling before making
it, and records it in a usage ledger. For agents on your own sign-ins, the lab totals the usage
they report and stops the work at its cap.

**Research is grounded in the literature.** Agents never contact a literature service themselves.
A.S.I.S.T. sends each request (OpenAlex, arXiv, bioRxiv and PubMed, with alphaXiv as a fallback)
within the mandate's limits, records it, and hands back the answer as untrusted text. Claims are
kept as research records with the passages they quote. A model-based claim judge rates whether
each quote supports its claim, and the lab labels that rating as a model's judgment, not a
verification.

**Experiments keep their provenance.** A run is its own process group writing its own log, so it
survives the app quitting or crashing, and the next start adopts it. Each run's manifest records
its exact source (uncommitted changes included, as a patch), its config, seed and environment, and
its result is written once. Metrics show in local trackio dashboards.

**Improve the method, not the model.** The lab keeps every agent harness (prompts, guardrails,
skills and tool guidance) as an immutable, versioned record. Harness² refinement runs propose new
versions on isolated workers, and A.S.I.S.T. compares each one with the base on held-out tasks the
improver never saw. A version reaches an agent only through an adoption you approve, and it can be
rolled back. No improvement has been shown yet: the held-out comparisons so far are too small to
show one.

**See what happened, and why.** Every change is an event in an append-only log. The Overview,
the Activity timeline, the Task Explorer and the Agent Control Center show what the agents did, and
a claim opens onto its stored passage and its citations.

<details>
<summary>More screens</summary>

<p><img src=".github/readme-assets/asist-research-memory.png" alt="Research Memory: each record with where it came from, how it was checked, and what remains uncertain" width="760" /></p>
<p><img src=".github/readme-assets/asist-tasks.png" alt="Tasks in the dark theme: every ticket with its status, its objective and why it is where it is" width="760" /></p>
<p><sub>Screens from a throwaway server with synthetic data.</sub></p>

</details>

## Status

A.S.I.S.T. is a research preview, built milestone by milestone, and each milestone's status comes
from a check that was actually run. A summary of each one is in [docs/ROADMAP.md](docs/ROADMAP.md).

| Milestone | What it covers | Status |
| --- | --- | --- |
| H1–H4 | Harness² refinement, the harness registry, adoption and rollback, the improvement service | Live verified on small runs; no improvement claimed |
| S1 | The orchestration engine | Verified offline; its gate passed |
| S2 | Codex, Claude Code and OpenCode adapters | Live verified |
| S3 | Persistent, authorized tasks and recovery | Live verified |
| R1 | Task-adaptive improvement | In progress: its live gate hasn't passed |
| R2 | Autonomous scientific discovery | In progress: its live run ended at a design its review sent back |
| R3 | Closed-loop research validation | Paused |
| I1 | Unified observability | Built; its gate hasn't passed |
| U1 | Interface design and customization | Complete |
| U2 | A readable interface | Complete |

**Known issues**
- Only Apple silicon Macs are built and tested. Intel Macs, Linux and Windows aren't supported.
- There's no notarized build. A copy downloaded from elsewhere is blocked by Gatekeeper, so build
  it yourself.
- The interface hasn't had a VoiceOver pass yet.

## Privacy

A.S.I.S.T. sends no telemetry. Your projects, chats, experiments, logs and research records stay in
its data folder, and secret values stay in your Keychain, never in its database. It connects out
only to the services you enable: the literature services an objective's mandate ticks, the model
providers and compute you add keys for, and each agent runtime's own model host, through the
sandbox's proxy. It turns off the telemetry settings that Codex, Claude Code and trackio expose.

## Relationship to OpenResearch

A.S.I.S.T. began as a reconstruction of the workflow of OpenResearch's desktop app. It's an
independent implementation with its own code, design and data, and it isn't affiliated with or
endorsed by alphaXiv. No OpenResearch source file was copied. Layout constants and interaction
patterns were re-implemented under OpenResearch's MIT license, and OpenResearch's name, logo and
branding aren't used. Each item is recorded in [docs/reuse-ledger.md](docs/reuse-ledger.md).
A.S.I.S.T. never runs OpenResearch's CLI or uses openresearch.sh's services.

## Documentation

| Read | For |
| --- | --- |
| [docs/README.md](docs/README.md) | A map of the documentation |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | The binary, the store and each subsystem |
| [docs/CONTROLS.md](docs/CONTROLS.md) | Every limit on autonomous work, and how it's enforced |
| [docs/RESEARCH.md](docs/RESEARCH.md) | Literature, research records, the claim judge |
| [docs/EVALUATION.md](docs/EVALUATION.md) | The isolated evaluation environment |
| [docs/HARNESS-REGISTRY.md](docs/HARNESS-REGISTRY.md) | Harness versions, adoption and the improvement service |
| [docs/SUPERAGENT-ADAPTERS.md](docs/SUPERAGENT-ADAPTERS.md) | What each agent runtime does, as probed |
| [docs/TEST-MATRIX.md](docs/TEST-MATRIX.md) | Every test, and what it proves |

## Contributing

Issues and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) covers the build, the
tests and the project's rules, chief among them: never report a result that wasn't actually
measured. To report a security problem privately, see [SECURITY.md](SECURITY.md).

## Acknowledgements

- [OpenResearch](https://github.com/alphaXiv/OpenResearch) by alphaXiv, the reference this project
  started from.
- [Harness²](https://github.com/google-research/harness2) by Google Research, whose rendering
  functions are ported in `src/harness_render.rs`.
- [trackio](https://github.com/gradio-app/trackio), [tao and wry](https://github.com/tauri-apps),
  [lucide](https://lucide.dev), [KaTeX](https://katex.org), and the Source Serif 4, Inter and
  JetBrains Mono fonts.

## Citation

If you use A.S.I.S.T. in your research, please cite it with the metadata in
[CITATION.cff](CITATION.cff) (GitHub's "Cite this repository" button).

## License

[MIT](LICENSE). Third-party code and assets keep their own licenses, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
