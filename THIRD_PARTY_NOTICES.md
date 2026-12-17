# Third-party notices

A.S.I.S.T. is released under the MIT License (`LICENSE`). This file lists the third-party work
it ports, derives from or ships, and the work it uses without including it. The full record of
what was taken from OpenResearch, and how, is `docs/reuse-ledger.md`.

## Ported code

### Harness² (Google Research), Apache License 2.0
- **Source:** https://github.com/google-research/harness2 (“Harness²: Recursive Agent
  Harnessing for an Open World”, arXiv:2610.14224).
- **What:** `src/harness_render.rs` is a Rust port of `compose_agent_body` and
  `render_opencode_tree` from `harness2/benchmarks/jobbench.py`, with the changes listed in that
  file's header. Its test fixture and expected output were produced by those functions.
- **Notice:** Copyright 2026 Google LLC. Licensed under the Apache License, Version 2.0. The
  license text is in `licenses/Apache-2.0.txt`. Those portions remain under that license.
- **Also:** `tests/fixtures/harness2-demo/` is a subset of the output of Harness²'s
  deterministic `harness2-demo` (commit `6868817`), kept as a test fixture.

## Re-implemented from a reference

### OpenResearch (alphaXiv), MIT License
A.S.I.S.T. is an independent implementation. It is not affiliated with or endorsed by alphaXiv.
OpenResearch's desktop app was studied as a behavioral reference, and its source as a secondary
technical reference. No OpenResearch source file was copied. Layout constants and interaction
patterns were re-implemented from it, and the theme values first taken from it were replaced
in U1.1. OpenResearch's name, logo and branding are not used. Details: `docs/reuse-ledger.md`.

```
Copyright (c) 2026 alphaXiv

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Shipped in the user interface

- **Fonts:** Source Serif 4, Inter and JetBrains Mono, each under the SIL Open Font License
  1.1, from fontsource's packages. Their license texts are in `ui/public/fonts/`.
- **KaTeX** 0.19.1 (MIT) and its dependency commander (MIT).
- **lucide** icons (ISC), through the `lucide-react` package.
- The other npm packages in `ui/package.json`, each under its own license (see
  `ui/package-lock.json`). None is copied into this repository.

## Published data in the color tests

- **CIEDE2000's test pairs** (Sharma, Wu and Dalal, 2005), taken from scikit-image's copy
  (`ciede2000_test_data.txt`, BSD-3-Clause), in `ui/tests/colorMath.test.ts` with the citation.
- **Machado, Oliveira and Fernandes's (2009) severity-1.0 matrices**, taken from colorspacious's
  copy (`colorspacious/cvd.py`, MIT), in `ui/tests/colorMath.ts` with the citation.
- **Okabe and Ito's colorblind-safe palette:** its published hex values, as data colors in
  `ui/src/styles/theme.css`.

## Used, not included

These are fetched, installed or provided by you. None of them is in this repository.

- **Rust crates** listed in `Cargo.lock`, each under its own license.
- **Harness²** itself: the worker images build it from a checkout you provide.
- **OpenResearch's agent skills:** imported read-only, at your request, from your own checkout
  of https://github.com/alphaXiv/OpenResearch (MIT).
- **trackio** 0.43.0 (MIT) and the packages it needs, pinned with their hashes in
  `tools/trackio/requirements.lock`, installed into A.S.I.S.T.'s data folder at your request.
  Their licenses are listed in `docs/reuse-ledger.md`.
- **OpenCode**, **Codex** and **Claude Code**: agent CLIs you install and sign in to yourself.
  The evaluation image downloads OpenCode's official Linux build and checks its checksum.
- **Colima**, **Docker** and the base images named in `workers/*/Dockerfile`, pinned by digest.
