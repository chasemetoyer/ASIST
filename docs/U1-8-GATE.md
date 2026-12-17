# U1's gate (U1.8): pre-registered

**Version 1, pre-registered on 2026-11-08, before any of its new test code,** and committed on its own:
the commit order is the evidence. It follows `docs/U1-PLAN.md` § U1.8 and every row of
`docs/I1-U1-TEST-MATRIX.md` § U1. Nothing here is edited after its test code exists. A change after
that is a new version of this document, with why and at whose word, and each check is reported
against the version it ran under. Results go in `docs/U1-GATE-RESULTS.md`, never here.

**Version 2, 2026-11-08, at your word, after Parts 1 and 2 ran (ff97589) and before U1-P3 ran.** Only
Part 3's item 6 changed: U1-P3's method and measure, which version 1 left to you. You chose "Plain host,
after collection", an option U1.7's diagnosis made possible (`docs/U1-7-PERFORMANCE.md` §9). Parts 1
and 2 ran under version 1, and the rest of Part 3 is unchanged.

**Version 3, 2026-11-08, at your word ("Version 3 and rerun"), after U1-P3's first run (recorded in
2bf9b3d) and before its rerun.** Only U1-P3's measure changed: its windows. Version 2's windows, minutes
20–30 and 111–120, caught different pages of the 20-minute cycle the load moves through
(`docs/U1-GATE-RESULTS.md`, item 7), so version 3 takes one whole cycle each. It was chosen after seeing
the first run, so it is judged only on a fresh run; the first run stays recorded under version 2. The
rest of U1-P3, and of the gate, is unchanged.

**What your advance approval covers** ("approve all batches and the rest of u automatically",
2026-11-08): the offline parts, Part 1 and Part 2. **It doesn't cover, and each is asked of you when
reached:** rebuilding `dist/MROS.app` (your store backed up first), anything that spends, and the
reviews only you can give (Part 4).

## What the gate decides, and what it doesn't
- **Each matrix row gets one status:**
  - **passed:** every check named for it ran and held;
  - **failed:** a check ran and didn't hold;
  - **partly checked:** what ran held, and what wasn't checked is named;
  - **not exercised:** it couldn't run yet, with why and what it waits on;
  - **yours:** a review only you can give, with what's ready for it.
- **A row passes only if its tests assert all of it.** Before the gate runs, each named test is read
  against its row. Where a test asserts less, the missing part becomes new gate code if it can be
  checked offline; otherwise the row is "partly checked". It is never shown as passed.
- **No overall verdict.** Whether U1 is complete is your call. The offline part passing completes
  nothing by itself; the packaged parts need your rebuild.
- **Every check is deterministic.** None rests on a model's behavior.

## Part 1: offline, run now
### 1a. Rows held by tests that exist (rerun under the gate)
| Row | Held by |
| --- | --- |
| U1-K1 | `ui/tests/contrast.test.ts` |
| U1-K2 | `ui/tests/noLiteralColors.test.ts` |
| U1-K3 | `ui/e2e/theme.spec.ts` |
| U1-K4 | `ui/tests/contrast.test.ts`, `ui/tests/color.test.ts` |
| U1-C1 | `ui/components/integrity.spec.ts` |
| U1-C2 | `ui/components/integrity.spec.ts` |
| U1-C3 | `ui/components/table.spec.ts`: 100,000 rows first painted in under 1 s, fewer than 200 in the page, End reaching the last |
| U1-N1 | `ui/e2e/journeys.spec.ts` |
| U1-N2 | `ui/e2e/journeys.spec.ts`, its keyboard-only walks of Journeys 3 and 6; the manual walk is in Part 3 |
| U1-N3 | `ui/tests/identifiers.test.ts`, `ui/tests/u14checks.test.ts`, and the diff of `src/` and `workers/` since a6622f1, which must be empty |
| U1-A2, in part | `ui/components/dialog-tabs.spec.ts` (dialogs trap focus; tabs work with the arrow keys) and `ui/e2e/u14-last.spec.ts` (the ring on a focused field). "Visible everywhere" is new gate code (1b); the manual pass is in Part 3 |
| U1-P1 | `ui/e2e/u16b3.spec.ts` (every preference across a restart); the reference run's layout mode (every page and opened state at 90%, 100% and 130%, both densities at 130%) and its motion mode (the switch, and the system's setting) |
| U1-P2 | the build's first-load check (`ui/scripts/first-load.mjs`, with its unit tests) and `ui/e2e/z-scale.spec.ts` |
| U1-D1, in part | `ui/e2e/u15.spec.ts` (the identity glyph is static); the rest is 1b and Part 4 |
| U1-B1 | `ui/tests/u15.test.ts` |

### 1b. New gate code, written after this document's commit
1. **U1-A1, every page.** The reference run gains an axe mode: every page and opened state it takes,
   in both themes, at 100% and at 130%. Any serious or critical violation fails it. Its mocked states
   are labelled mocks, as in the default run.
2. **U1-D1, decoration never imitates data.** Each decorative graphic the page draws (the identity
   glyph, the agents' monograms, the nine drawings, the favicon) carries no axis, tick, unit or number,
   and none animates at rest. Read from what each draws, in both themes. The app's icon is drawn at
   build time by `scripts/make-icon.swift`, not by the page, so it's on your charter checklist (Part 4).
3. **U1-I1, its mechanical part.** Every row of the inventory's main table carries its U1 status: kept,
   restyled, fixed, or removed with its date. The review itself is yours (Part 4).
4. **U1-V1, its mechanical part.**
   - The component suite's baselines are unchanged since your last approval of them, U1.5's commit
     8fe2ef9: `git log 8fe2ef9..HEAD -- ui/components/__baselines__` must list nothing.
   - The reference run's default look reproduces U1.5's 50 stable images byte for byte, with six
     named exceptions: `settings` in both themes (U1.6 moved its sections, by design), and
     `tasks-empty-mock` and `activity-empty-mock` in both themes, whose empty date fields WebKit draws
     with today's date. Those four are compared by their text instead, which must keep every line.
   - The approval itself is yours (Part 4).
5. **U1-A2, focus visible everywhere.** On every page, the keyboard is tabbed through each stop in
   turn, and each focused element must show a visible ring (an outline or the theme's focus ring) in
   both themes.
6. **The parity baselines retired.** A dated note in milestone 1's parity checklist said they're
   replaced by A.S.I.S.T.'s own: the component baselines and the reference run's images. The
   checklist and its files stayed, as history, until they were removed on 2026-12-16.

### 1c. What the offline gate runs
- `npm run typecheck`, the unit tests, `npm run build` (with its first-load check), the component
  suite, and the whole WebKit suite, with the scale and typing tests last.
- The reference run in its default, layout, motion and axe modes, and the byte-for-byte check.
- The new gate code's mutation checks. Earlier stages' mutation results stand in their commits.
- `cargo test` isn't rerun: U1 changes no backend (U1-N3's diff), so I1's gate's run stands.

## Part 2: live and read-only, needing nothing from you
- A read-only check that R3 is still stopped and nothing is running, as I1's gate did.
- U1.7's two-hour session (WebKit, on a debug build of its own checkout of U1.7's last code commit,
  8a81cb4) is reported as context for U1-P3, never as U1-P3 itself.

## Part 3: after the rebuild, at your OK
**Why these wait for it.** Your app predates U1: none of U1's pages is in it. A debug build on a copy
of your store couldn't verify its signatures without your signing key, and giving it your Keychain
would break I1-P3.

**The protocol, in this order:**
1. **Nothing running:** a read-only check that R3 is still stopped and nothing is running.
2. **Hashes before,** read-only, as I1-E12 took them: every row of the signed tables, the events, and
   each backup file's bytes.
3. **The rebuild:** you quit the app; your store is backed up (a copy, hashed); `dist/MROS.app` is
   rebuilt (U1.5's redrawn icon takes effect); you start it.
4. **Hashes after its first start.** U1 changes no backend, so every row that existed must hash the
   same; the start's own new rows are counted and listed by kind. Anything else fails, listed by table
   and row.
5. **The six journeys, in the built app, read-only on your store.** Every request but a read is
   blocked and counted, and the count is reported: since U1.6, ordinary actions (Apply, Clear, a pin,
   a column, "mark as seen") write your layout or settings. Each is recorded as screenshots in Claude's
   scratchpad (never committed), labelled with whose walk it was. What each can show:
   - **Journey 2** (a claim) and **Journey 3** (monitoring work): whole, from your store's own records
     and tickets.
   - **Journey 1** (launching an objective): its form, unsent, and your existing objectives' plans and
     records. Launching one needs your approval and spends, so that part is "not exercised".
   - **Journey 4** (an improvement): your store's past TaskBench runs and their cards, read. A request
     or an adoption is "not exercised" unless you choose to make one, on its own card; nothing is staged.
   - **Journey 5** (an experiment): whatever experiments your store holds; with none, "not exercised".
   - **Journey 6** (returning after an interruption): what Activity says happened while you were away.
     Marking it seen writes, so that part is "not exercised".
6. **U1-P3, as you chose it (version 2; its measure, version 3).** The row asks for a scripted
   objective in the packaged app, but release builds have no script runtime (test hooks never ship).
   At your word, U1-P3 runs in the plain WebKit host that U1.7's diagnosis built.
   - **The page:** a plain WKWebView in the system's WebKit, the one the app's window uses, with no
     inspector attached. Its page process is the one WebKit names, and its data store is in memory only.
   - **The server:** a debug build of this gate's code (ff97589), in its own checkout, so no other build
     can change its pages. It runs in test mode with its own temporary data and port, and file secrets.
     It never touches your store.
   - **The load, as U1.7 registered it:**
     - a scripted objective started every minute, 120 in all, with nothing spent;
     - the window moving through Activity, Tasks, the Agent Control Center and Research Memory every
       five minutes.
   - **Each minute, in this order:**
     - the page process's footprint as it stands (raw);
     - then its garbage collected, by WebKit's testing call, and 3 seconds later its footprint after
       collection;
     - its resident memory;
     - the page's element count;
     - whether the page is visible.
   - **The measure (version 3):** the footprint after collection, the median of minutes 20–39 against
     the median of minutes 100–119, within 10% either way.
     - Each window is one whole cycle: Activity, Tasks, the Agent Control Center and Research Memory,
       5 minutes each. So each median is of 20 samples, 5 from each page.
     - A sample missing from either window, or a window without its four pages 5 minutes each (a page
       switch that failed), leaves U1-P3 unmeasured, reported as such. Another run is yours.
   - **Context only, never the measure:**
     - each page's median in each window (its 5 minutes), and its change;
     - version 2's windows, on this run;
     - the raw footprint, resident memory and element counts;
     - 5 idle minutes after a reload at the end.

     On the first run this measure would have given +5.0%, and the Agent Control Center alone rose
     11.1%. That is why each page's change is reported in full.
   - **Its status:** "partly checked" if it holds, since it isn't the packaged app; "failed" if it
     doesn't.
   - **Version 2's measure, which this replaces:** the median of minutes 20–30 against the median of
     the last 10 minutes (111–120), within 10% either way.
   - **Version 1's text, which version 2 replaced:**
     - The packaged app open for two hours on your store, read-only, moving through the same views with
       no new work: "partly checked", since nothing new arrives.
     - A real objective, which spends, on its own card.
     - U1.7's WebKit session as the closest evidence: "partly checked".
     - The measure was the one U1.7 registered: the median of minutes 20–30 against the last 10, within
       10%.
7. **U1-A1 and U1-A2 in the app's window:** a keyboard pass and a VoiceOver pass over each page. With
   your Accessibility and Screen Recording permissions Claude drives and records it; without them, you
   walk it, recorded as yours.
8. **U1-K3 in the app's window:** no flash of the wrong theme at start, in each theme.
9. **Last:** a read-only check that R3 is still stopped.

## Part 4: yours
- **U1-V1:** your approval of the baselines, the component suite's and the reference run's, in both
  themes. What's changed since your last approval is listed for you.
- **U1-I1:** your review of the inventory, page by page.
- **U1-D1's charter checklist,** the app's icon included.
- **Whether U1 is complete.**

## Not part of this gate
- **The integrated acceptance** (the master plan's §11; X-1 to X-4): R3's return in the redesigned
  app, after U1's gate and at your word, each paid step on its own card.
- **Listed for you outside U1, unchanged by this gate:** the research list's server fix (your decision:
  after U1's gate); the server's fix for two saves at once; and events for the polls I1-D3 still finds
  on the Agents and Harness pages. Each is yours to decide.
