# Reuse ledger

MROS is an independent implementation. OpenResearch (© 2026 alphaXiv, MIT License,
https://github.com/alphaXiv/OpenResearch) was used as a behavioral reference and as a
secondary technical reference. No OpenResearch source file was copied into MROS.

| Item | Origin | What MROS took | How |
| --- | --- | --- | --- |
| Theme token **values** | Observed in OpenResearch's served CSS (`index-C38m4jxU.css`, sha256 `28c0596a…`) | Hex values for dark/light palettes, so the UI is visually recognisable | **Retired in U1.1 (2026-11-07).** `ui/src/styles/theme.css` now holds Design A's own values (`docs/ASIST-DESIGN-SYSTEM.md` §5, chosen by the test in `docs/U1-1-COLOR-TEST.md`); none is OpenResearch's |
| Font stacks (`-apple-system…`, `ui-monospace…`) | Same CSS | Font-family lists (generic platform stacks) | **Retired in U1.1.** The stacks are now Inter, Source Serif 4 and JetBrains Mono, bundled (below), with generic fallbacks |
| Layout constants (rail 300/220/480 px, panel ≥360, chat ≥380, titlebar 44 px, traffic lights x=18) | DOM snapshot + `panelLayout.ts`, `app.rs` (MIT) | Numbers only | Re-implemented |
| Interaction patterns (Table/Tree toggle, `?pane=` URL state, server-side layout state, SSE stream, loopback guard) | Observed behavior + architecture essays (MIT) | Concepts | Re-implemented |
| Icons | lucide (ISC License) — the same open icon set OpenResearch uses | `lucide-react` npm package | Dependency, not copied |

Not reused: OpenResearch name, logo, AppIcon, alphaXiv branding, paraglide message
catalogs, React components, Rust modules, openresearch.sh services.

MIT notice for the referenced project. It is retained because layout constants and interaction
patterns were derived from it. Token values no longer are: they were retired in U1.1.

> Copyright (c) 2026 alphaXiv
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this
> software and associated documentation files (the "Software"), to deal in the Software
> without restriction, including without limitation the rights to use, copy, modify,
> merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
> permit persons to whom the Software is furnished to do so, subject to the following
> conditions: The above copyright notice and this permission notice shall be included in
> all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS",
> WITHOUT WARRANTY OF ANY KIND.

## A.S.I.S.T.'s fonts and KaTeX (U1.1; dependencies, approved by you on 2026-11-07)
- **The fonts:** Source Serif 4, Inter and JetBrains Mono, all SIL OFL 1.1, from fontsource's
  packages (`@fontsource-variable/*`, pinned in `ui/package.json`).
  - Only their Latin and Latin-extended weight files are bundled (`ui/src/styles/fonts.css`).
  - Their licenses are kept in `ui/public/fonts/`. Source Serif 4's is Adobe's own notice;
    fontsource's copy names Google Inc., and `ui/public/fonts/README.md` says why.
- **KaTeX:** 0.19.1 (MIT), with its dependency commander 15.1.0 (MIT). It is installed now, and
  used once formulas are typeset (U1.4).

## Published data in U1.1's color tests (test data, not product code)
- **CIEDE2000's 34 test pairs:** from Sharma, Wu and Dalal (2005). Taken from scikit-image's copy
  (`tests/skimage/color/ciede2000_test_data.txt`, BSD-3-Clause) and written into
  `ui/tests/colorMath.test.ts` with the citation.
- **Machado, Oliveira and Fernandes's (2009) severity-1.0 matrices:** from the paper's
  supplementary data. Taken from colorspacious's copy (`colorspacious/cvd.py`, MIT) and written
  into `ui/tests/colorMath.ts` with the citation.
- **Okabe and Ito's colorblind-safe palette:** its published hex values, as the data colors in
  `theme.css`.

## OpenResearch's agent skills (S2.6; used at runtime, not vendored)
- **What:** the ORX skill packages in your checkout (`~/Desktop/OpenResearch/agent-skills`, commit `64c793e`, OpenResearch 0.2.23) and its overview `SKILL.md`.
- **How MROS uses them:** imported read-only, by you, into MROS's catalog (content-addressed in its data folder, never committed to MROS's Git). Agents get them through their harness or through MROS's own `orx skills`.
- **What MROS takes from OpenResearch's design:** the skills' command surface, answered by MROS's own `orx` (`docs/integrations/orx-commands.md`). MROS never runs OpenResearch's `orx`.
- **License:** MIT, the checkout's `LICENSE` (Copyright (c) 2026 alphaXiv), quoted above. The skills' texts are used as they are, with their provenance recorded on every package.

## trackio (S3.5; installed at runtime, not vendored)
- **What:** trackio 0.43.0 (MIT, Hugging Face's Gradio team, https://github.com/gradio-app/trackio) and the 31 packages it needs, pinned with their hashes in `tools/trackio/requirements.lock`.
- **How MROS uses it:** installed at your OK into MROS's data folder (`mros tools install trackio`), never into a Python of yours; MROS runs it only inside its sandbox: its local store, its mirror of runs' metrics, its dashboard.
- **Licenses** (from PyPI's metadata, 2026-11-03): MIT (anyio, brotli, filelock, h11, httptools, pyyaml, trackio, truststore, watchfiles), BSD-3-Clause (click, fsspec, httpcore, httpcore2, httpx, httpx2, idna, python-dotenv, starlette, uvicorn, websockets), Apache-2.0 (gradio-client, hf-xet, huggingface-hub, python-multipart), Apache-2.0 or BSD-2-Clause (packaging), Apache-2.0 and MIT (uvloop), MIT-CMU (pillow), PSF-2.0 (typing-extensions), MPL-2.0 (certifi; parts of orjson and tqdm), and numpy's BSD-3-Clause with 0BSD, MIT, Zlib and CC0-1.0 parts. None is modified.
- **What MROS takes from OpenResearch's design** (`src/local/trackio.rs` in your OpenResearch checkout, commit `64c793e`, MIT): starting the local dashboard with `trackio.show(...)` behind a thread that exits when its stdin closes; the dashboard API's calls (`POST /api/<name>`, `get_runs_for_project`, `get_metric_values`) and its `runs`, `navbar` and `sidebar` parameters; trackio's canonical project names and its `<project>.db` files. Written anew in MROS; no file copied.

## OpenResearch's literature endpoints (S3.4; design reference, not vendored)
- **What MROS takes** from `src/client.rs`, `src/commands/discover.rs` and `src/config.rs` in your OpenResearch checkout (commit `64c793e`, MIT), read only: which public services the ORX skills' `discover` and `paper` call, and how (alphaXiv's `/search/v2/paper/discover/{keyword,embedding}` and its `/{overview,abs}/<id>.md` texts; OpenAlex's `/works` with its `select`, `filter` and bioRxiv source id; bioRxiv's `/details/biorxiv/<doi>/na/json`; NCBI's `esearch` and `efetch`), the shared result fields, and the reranking by date or citations.
- **What MROS does differently:** it sends no `openresearch-cli` user agent, no `orx@alphaxiv.org` address and no e-mail at all; it follows no redirect; and a query goes out only when your mandate ticked the service. Written anew; no file copied.
