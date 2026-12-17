# U1: GUI design and customization, the executable plan

**Complete (2026-11-08), by your call at U1's gate** (`docs/U1-GATE-RESULTS.md`). 17 rows passed and
none failed. Two are partly checked: U1-A1, its VoiceOver pass not done, and U1-P3, measured in a
stand-in for the app's window. The plan below is kept as it was carried out.

**Status: Design A chosen by you (2026-11-06). U1 started on 2026-11-07 at your word ("Start
U1"), before I1's gate passed:** two of its rows failed as pre-registered (I1-D3, the Control
Center's and Harness pages' polling, which is U1.7's to remove; I1-DEV2 as written), some offline
rows and P1 are partly checked, and P2 and K2's walkthrough are not exercised, all listed in
`docs/I1-GATE-RESULTS.md`. You chose to start U1 rather than finish the open ones first. U1.0's choices are made (`docs/ASIST-DESIGN-SYSTEM.md` §13). U1 is in Design
A (§3). Until U1 applies a change you approve, "The OpenResearch-style layout stays until you approve
changes" (ROADMAP).

**U1's base commit is a6622f1** (I1's gate as run, Part 3 included): the no-backend-change check
below diffs from it, since "I1's gate commit" doesn't exist while the gate is partly checked.

**What U1 delivers.** A.S.I.S.T.'s approved design language, applied coherently across the six I1
views, the inspectors and the existing pages, with user customization. It is tested against the
journeys in `docs/I1-U1-MASTER-PLAN.md` §5.

**How U1 depends on I1.** It uses only I1's contracts:
- each statement's facts: origin, verification, standing, and authorization for operations;
- the two vocabularies, operational state and scientific outcome;
- the inspector per object kind and the entity URL scheme;
- the chart data contract;
- the semantic token names.

U1 never requires an I1 endpoint or record to change for a visual reason. Anything that seems to is
raised as a separate proposal.

**No backend change.** U1's gate checks that `git diff a6622f1..HEAD -- src/ workers/`
is empty, apart from exceptions you approve one by one, each listed in the stage notes. User
preferences need none: `ui_state` and the settings already keep any key they are given.

**How every stage works (as in I1):**
- the stage's rules noted before its code;
- tests first where behavior changes;
- the full suites;
- gitleaks by its own exit code;
- a commit;
- visual changes checked in WebKit (Playwright's) before each commit, since the app's window is
  WebKit.

**No rebuild of `dist/MROS.app` while a live run is going.** Each rebuild is at your OK, with the
same backup and verify steps as Phase 0.

---

## U1.0: your decisions, and a feature inventory (no code)
**Deliverables:**
1. Your remaining choices, from the design system's §13 (Design A and the name are decided):
   - the wordmark's style;
   - the default theme;
   - the font pair;
   - the human accent, and the color-difference thresholds;
   - the rail grouping;
   - KaTeX;
   - the identity glyph;
   - illustrations.
2. **A feature inventory of today's app,** so that no capability is lost. Every control, every
   piece of information, every keyboard shortcut and every state message, per page and pane, saved
   as `docs/U1-INVENTORY.md`.
3. **Baseline screenshots** of every page in both themes, in WebKit (Playwright's). They are
   taken only after the stored-request fix (I1.1a), so no screenshot can hold a credential.

**Done when:** the inventory is complete and reviewed, your choices are recorded in the design
system, and you have decided the proposed removals (your rail answer, 2026-11-07: "remember to
remove things that are not being used"). Removals are UI-only, made in U1.3 and U1.4.

**Done (2026-11-07).**
- Your nine choices are recorded in the design system.
- `docs/U1-INVENTORY.md` (998 rows, independently checked) and the reference screenshots in
  `docs/u1-reference/` are taken.
- You approved all eight proposed removals ("All eight"). U1.3 and U1.4 make them.

## U1.1: the semantic token layer and themes
**Deliverables:**
- `theme.css` restructured into three groups:
  - primitive values per theme;
  - semantic tokens: `--status-*`, `--outcome-*`, `--facts-*`, `--human-action`, `--data-*`,
    the surfaces and the text tiers;
  - component tokens.

  I1's aliases now resolve to Design A's values.
- Dark and light themes, plus following the system. The server's existing `theme` setting is the
  source. The page paints from a browser-storage copy of it before the first frame, refreshed
  whenever the setting changes. This fixes today's quirk, where only browser storage is read, with
  no change on the server.
- The approved fonts bundled locally (SIL Open Font License), with their licenses in
  `ui/public/fonts/`.
- `reuse-ledger.md` updated: OpenResearch's token values retired, and the retained notice adjusted
  accordingly.
- `index.html`, `desktop.ts` and the window's appearance messages kept in step, with no flash of
  the wrong theme.

**Code areas:** `ui/src/styles/theme.css`, `index.html`, `desktop.ts`, `SettingsPage.tsx`.

**Verification:**
- **A contrast test:** a unit test computes WCAG ratios from the token values for every text and UI
  pair in both themes, and fails below AA.
- **A color-difference test** (U1-K4): every pair of semantic colors that can share a view, in both
  themes, in normal vision and under simulated protanopia, deuteranopia and tritanopia.
- **A no-hard-coded-colors check:** a lint script fails on literal colors outside `theme.css`.

**Done when:** both themes pass the contrast test, and every view renders with no raw values.

**Done (2026-11-07).** The color test is pre-registered and its log is in `docs/U1-1-COLOR-TEST.md`.
On the way you made three decisions:
- a bar of 12 for inconclusive against muted and ink;
- hues as marks at 3:1, with words in the text colors (today's colored words use text versions
  until U1.4);
- all four downloads.

Rose ships as the human accent. What was built and checked:
- **Tokens:** `theme.css` is restructured into primitives, semantic tokens and component tokens,
  with today's names as aliases. The server's `theme` setting is the source, with browser storage's
  copy painting first. The fonts are bundled, and `reuse-ledger.md` is updated.
- **U1-K1 (contrast), U1-K2 (no literal color), U1-K3 (theme start-up) and U1-K4 (color
  difference) pass.** Each fails when an error is planted.
- **After an independent review:**
  - U1-K3 now records every value the theme takes. It caught a flash back to the old theme on
    every change in Settings, which is fixed: the page syncs only on a fetch's success.
  - U1-K2 also fails on Tailwind's default-palette classes and on named colors. It caught the stale
    banner's three yellows, now tokens.
  - React Flow's colors come from tokens.
  - The terminal follows a theme change while it is open.
  - Both flows and the terminal were looked at in dark.
- **The WebKit suite passes.**
- **No backend change:** `git diff a6622f1 -- src/ workers/` is empty.
- **Your app** changes only at a rebuild you OK.

## U1.2: the shared components
**Noted at U1.1 (2026-11-07):**
- **Input borders.** Today's borders now resolve to a medium line, about 1.6:1. A control's
  boundary needs 3:1 (WCAG 2.2, 1.4.11). U1.1 added `--control-border` (3:1, tested), but no input
  uses it yet. U1.2's controls adopt it, so U1.1's "done" doesn't mean components meet AA.
- **For U1.4:** Research Memory's citations picture lets a long record id overflow its node.
  It is also small. A record that both cites and is cited draws three columns, which fit the
  inspector's picture (about 445 px) at about 0.64×, node text near 7.7 px. Before U1.2 widened the
  columns so the edge labels fit, it was about 9.5 px. This is computed from React Flow's fit; no
  fixture has such a record.
- **For U1.4 (found at U1.3's Journey 3 walkthrough):** the Control Center's "N blocked tickets"
  opens Tasks unfiltered, so the keyboard walkthrough searches for its ticket. U1.3 added
  `?open=<id>`: with one blocked ticket the item could open its inspector, and with several the
  list filtered to blocked.
**Deliverables** (behavior unchanged, structure consolidated, styled per the charter):
- Inspector frame.
- The facts line: origin label, verification marks, standing word, and the key mark on operations.
- State chip and outcome chip.
- Evidence chip.
- **Approval card,** one component replacing more than 10 copies. It keeps the integrity wording
  the tests enforce.
- Section, Card and Row, today re-written on each page.
- Data table: virtualized, sticky header, column chooser.
- Timeline lanes.
- Chart kit: dot and interval plots, lines, the sweep grid.
- Graph frame: lineage and citations, on `@xyflow/react`.
- Technical diagram primitive.
- Empty, loading and error states.
- Dialog (focus trap).
- Tabs (arrow keys, tab panels).

**Tooling (D12):** Playwright with WebKit and axe-core are in place from I1.0. U1.2 adds:
- component rendering tests in Playwright's component mode;
- visual-regression baselines, approved by you.

Pure formatting modules keep their `node --test` tests.

**Verification:**
- **Component tests:**
  - each state chip renders its word and shape;
  - outcome chips never use status tokens;
  - the approval card is disabled without presence, saying why;
  - the data table virtualizes 100,000 rows.
- **axe-core** on each component story.
- **Visual baselines** per component and theme.

**Done when:** the components are used by at least one view each; their tests and axe checks pass.

**Done (2026-11-07).** Its rules were noted before the code, in `docs/U1-2-COMPONENTS.md`.
- **A tooling change:** Playwright's component mode can't run with this project's Playwright 1.65,
  since its last release is 1.62.1. A component gallery served by the project's own Vite stands in,
  with no new package. It is never part of the app's build.
- **Built:** every deliverable above, in `ui/src/components/`. Each is used by at least one view,
  checked by import, apart from two exceptions:
  - **LinePlot and TechDiagram stay gallery-only** until U1.3 or U1.4 first needs them. You
    accepted this on 2026-11-07.
  - **Inputs, selects and textareas** reach 3:1 through `--control-border`, which closes U1.1's
    note on WCAG 1.4.11.
- **Tests:** U1-C1, U1-C2, U1-C3 and part of U1-A2 pass, with axe in both themes, in WebKit. There
  are 96 component tests, and all passed in three runs.
- **The baselines:** 48, one per story and theme. They were taken with a fixed clock and matched
  three further runs. **You approved all 48 on 2026-11-07.**
- **Defects found and fixed:** reviewing the baselines found four that no test had caught. Each is
  fixed and has a test that fails without its fix:
  - the gallery lacked React Flow's stylesheet;
  - citation edges looped, with no direction;
  - the column chooser had no marker;
  - chart labels collided.
- **Removal R8** was made early, in step 5d.
- **The other suites:** the 27 WebKit end-to-end tests and the 99 unit tests pass.
- **No backend change:** `git diff a6622f1 -- src/ workers/` is empty.
- **Your app** changes only at a rebuild you OK. It hasn't been rebuilt.

## U1.3: the shell, navigation and docking
**Deliverables:**
- Design A's grouped rail, in the approved grouping. "Customize" is renamed "Skills", so it no
  longer clashes with customization.
- **The command palette (⌘K):** jump to any object, view or action. Authorizing actions still go
  through their cards, with presence.
- Breadcrumbs.
- The inspector on the right, and a bottom dock for logs and the terminal; both resizable, with the
  layout saved to `ui_state`.
- Working shortcuts:
  - ⌘N and ⌘W, which are advertised today and do nothing;
  - ⌘K;
  - ⌘1–5 for the rail groups;
  - Esc closes the inspector.
- A `<main>` landmark and skip links.

**Constraints:** the native window's ties:
- the titlebar inset matches the traffic lights' position in `app.rs`;
- the rail stays transparent over the vibrancy view;
- the page sends the window only its fixed set of messages.

**Verification:**
- Playwright keyboard-only walk-throughs of Journeys 3 and 6.
- Visual baselines of the shell in both themes.
- The no-backend-change check and the identifier grep (U1-N3 in the test matrix).

**Done when:** every page is reachable by keyboard, and every journey's entry point is at most one
step from the rail or ⌘K.

**Done (2026-11-07).** The rules and the tests were noted before the code, in
`docs/U1-3-SHELL.md`, after U1-N3's identifier list was read from a6622f1 and committed alone.
- **The shell:**
  - the grouped rail, in the decided grouping, with Skills (R1 and R2 made);
  - one keyboard layer, which leaves typing and the terminal alone;
  - the ⌘K palette, which only navigates;
  - breadcrumbs;
  - one resizable inspector column;
  - a bottom dock for the terminal and the run logs;
  - one `<main>` and the skip links.
- **The done-when:**
  - every page is reachable by keyboard, chats included;
  - every journey's entry point is a rail entry, and ⌘K finds it;
  - the keyboard-only walkthroughs of Journeys 3 and 6 complete.
- **You approved its six shell images on 2026-11-07,** with the rail's measured cost: at 820 px the
  project list has about 144 px.
- **The suites:** 115 unit, 108 component and 60 WebKit tests pass. No backend change.
- **Not yet checked in the app's window:** ⌘K, ⌘N, ⌘W and the titlebar. They are proven in WebKit
  (the look simulated), and the app isn't rebuilt.
- **A new start-up effect:** a dock tab open at quit reopens at the next start, and a terminal's
  starts a shell then.

## U1.4: the views restyled
**Order:** Activity Timeline → Task Explorer → Agent Control Center → Experiment Explorer → Harness
Evolution → Research Memory. Then the existing pages: chat, Providers & Spending, Compute,
Environment, Settings, Skills, Instances, the Research and Experiments panes.

**Per view:**
- Design A's density: compact for tables and timelines, comfortable for reading;
- its typography: serif for reading, sans for the interface, mono for numbers;
- semantic tokens;
- the shared components;
- explorer views at full width;
- reading views at a 66-character measure.

**Verification:**
- visual baselines, approved by you per view;
- axe-core per view;
- the U1.0 inventory ticked off per page, with nothing lost apart from the removals you approved
  (each ticked as removed, with the date of your approval);
- the journeys walked in WebKit and recorded (Journeys 1–6).

**Done when:** every page is restyled; the inventory is fully ticked; you approve the baselines.

## U1.5: identity and illustration
**Deliverables:**
- The A.S.I.S.T. wordmark, a favicon and the app icon; `scripts/make-icon.swift` updated.
- The About screen, with the name's expansion and its clarifying line: self-training means the lab
  revises its agents' working methods, never a model's weights (master plan §1).
- Original empty-state drawings, commissioned or in-house **[decision]**: at most 8, one per kind of
  empty state.
- The identity glyph, if approved: deterministic from the config hash, static, decorative, labelled.

**Rules:** nothing copied from other labs' marks, and nothing animated while idle.

**Verification:**
- a review against the charter's §2 checklist;
- a test that the identity glyph is deterministic and never rendered with axes.

**Done when:** the identity is applied in the app, its icon and its About screen.

## U1.6: customization
**Deliverables:** the preferences, saved on the server:
- theme;
- density;
- base font size (90–130%);
- reduced motion;
- rail pinning and order;
- saved filters per view;
- table columns;
- inspector position.

Also:
- Settings reorganized into Appearance, Agents, Research and Storage.
- The saved colored-markdown preference applied, or removed if you prefer.

**Verification:**
- preferences survive a restart;
- 130% font scaling breaks no layout (Playwright);
- reduced motion removes all transitions.

**Done when:** each preference applies everywhere and persists.

## U1.7: performance and robustness
**Deliverables:**
- Lazy-loaded routes.
- The bundle split, under 600 KB for first load.
- Memoized heavy views.
- Run logs capped and virtualized.
- File previews and diffs virtualized.
- No query refetched more than once for one event.

**Verification:**
- the I1.3 budgets re-measured after the restyle;
- a long-session test: 2 hours of a scripted objective with the app open; memory steady within 10%;
- bundle size checked in CI's build step.

**Done when:** the budgets hold on the synthetic large store.

## U1.8: U1's gate (pre-registered before its test code)
- Every requirement in `docs/I1-U1-TEST-MATRIX.md` § U1 passes.
- The six journeys are walked in the built app, as recorded walkthroughs.
- WCAG 2.2 AA holds (axe-core plus a manual keyboard and screen-reader pass).
- The feature inventory is fully ticked: each row kept, or removed at your approval.
- The visual baselines are approved by you.
- No backend change (the diff check, with its approved exceptions), and no internal identifier,
  route or API changed.
- The parity baselines are retired and replaced by A.S.I.S.T.'s own, with a dated note in
  milestone 1's parity checklist (removed on 2026-12-16).

**Then the integrated acceptance** (the master plan's §11): one real objective, from launch to
historical reconstruction, in the redesigned app.
