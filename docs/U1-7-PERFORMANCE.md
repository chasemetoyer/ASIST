# U1.7: performance and robustness, the rules (pre-registered 2026-11-08, before its code)

**Approved by you in advance** ("approve all batches and the rest of u automatically", 2026-11-08). So
this is the record, not a question. Each choice of mine is marked as mine. No server change: U1's
no-backend rule holds (the diff of `src/` and `workers/` since a6622f1 stays empty).

## 1. What the plan asks (`docs/U1-PLAN.md` § U1.7)
- Lazy-loaded routes, and the bundle split, under 600 KB for first load.
- Memoized heavy views.
- Run logs capped and virtualized; file previews and diffs virtualized.
- No query refetched more than once for one event.
- **Verification:** I1.3's budgets re-measured after the restyle; a long session (two hours of a
  scripted objective with the app open, memory steady within 10%); the bundle's size checked in the
  build.
- **Done when** the budgets hold on the synthetic large store.
- **Also U1.7's:** I1's gate failed I1-D3 as pre-registered for the Agents and Harness pages, which
  still poll (`docs/I1-GATE-RESULTS.md`). U1's plan gives their polling to U1.7.
- **Test matrix:** U1-P2 (first load under 600 KB; I1's budgets hold) is U1.7's. U1-P3 (memory
  within 10% over two hours, in the packaged app) is U1.8's, since it needs the rebuild you approve.

## 2. Today, measured before any U1.7 change
- **First load:** one script of 1,320 KB (383 KB gzipped) and a 68 KB stylesheet. Only the four
  explorers load on use. The script's largest parts, before minifying:
  - react-dom, 638 KB;
  - the terminal (xterm), 326 KB;
  - the lineage graphs (React Flow with d3), about 316 KB;
  - the markdown renderer and its parsers, over 400 KB;
  - the pages themselves, 276 KB.
- **Polling:** 10 queries on the Agents page and 7 on the Harness page poll on a timer. The Research
  pane (4), Compute (1) and Providers (3) do too.
- **Run logs** have been capped at 512 KB since I1.3, and are drawn as one block of text. **File
  previews** (up to 512 KiB) and **Harness² diffs** (one block per file, wrapped) are drawn the same
  way.
- **I1.3's budget** (each view's first page under 1 s on the synthetic store) runs in every full
  WebKit suite (`ui/e2e/z-scale.spec.ts`). It passed throughout U1.6.

## 3. The rules
### 3.1 First load under 600 KB
- **Raw, not gzipped (my reading).** Gzipped, today's bundle is already 383 KB, so that reading
  would pass before any work. The app is served from this Mac, so what it costs is parsing, which
  follows the raw size.
- **What's counted:** what `dist/index.html` loads before the app can draw: its script, every script
  it preloads, and its stylesheet, minified. Fonts aren't counted; each loads when text first uses it.
- **Checked by the build** (`npm run build`), since there's no CI. Over 600 KB, the build fails and
  prints what it counted.
- **Split at feature boundaries only:** every page, the terminal, the lineage graphs and the markdown
  renderer load on use. Never inside a shared component the gallery draws, so its baselines can't
  move.
- **No loading flash in normal use (my addition).** Once the first view is drawn, the app fetches the
  other views' code in the background, when the window is idle. A view you open then draws at once,
  as today.

### 3.2 Polling on the Agents and Harness pages (I1-D3)
- **A poll is removed only where every change to its data sends an event** that the page's catch-up
  maps to that query. This is read in the server's code, not taken from the families table's labels.
- **Each poll kept is named, with why:** data that changes outside MROS (Harness²'s status, say), or
  that no event announces. U1 can't add events.
- **I1-D3's test is rerun as pre-registered.** If a poll that's kept is genuinely live, the record
  says so. Nothing is reworded to pass.
- **The other pages' polling** (the Research pane, Compute, Providers) is outside I1-D3. It's listed
  for U1.8's gate, not changed (my choice).

### 3.3 One refetch per event at most
- **Measured first.** A test makes one real change that sends both a stream message and logged
  events, and counts the requests per query over the next 2 s.
- **Only a query fetched twice is fixed.** The fix sends the stream's invalidations and the
  catch-up's through one short shared flush, so a burst is fetched once.
- **The catch-up never skips a query because the stream already refreshed it.** That would miss a
  change that reaches only the log.

### 3.4 Run logs, file previews and diffs, virtualized
- **Above 2,000 lines (my threshold),** only the lines in view are drawn. Below it, each is drawn as
  today, byte for byte.
- **Each virtualized one gets "Copy all",** since select-all and find-in-page reach only the lines
  drawn.
- **Harness² diffs wrap today,** so their lines differ in height. Virtualized, above the threshold,
  they don't wrap and scroll sideways like a log (my choice).

### 3.5 Memoized heavy views, by a measured symptom
- **The symptom (my choice):** typing in a filter field on the synthetic store, in Tasks, Activity
  and Research Memory with their lists full. From key press to the value shown, under 50 ms (my
  threshold).
- **Only what fails is fixed.** If nothing fails, the record says it was measured and needed nothing.

### 3.6 I1.3's budgets
- Each view's first page under 1 s on the synthetic store, in WebKit, re-measured on U1.7's final
  code and recorded beside I1.3's figures.

### 3.7 The long session (my method: WebKit, not the packaged app)
- **Its own MROS,** isolated like U1.6's restart test: a debug build in test mode, its own temporary
  data and port, file secrets.
- **A separate checkout of U1.7's final commit.** MROS's debug build reads `ui/dist` from disk, so a
  build elsewhere could swap its page mid-session.
- **Load:** a scripted objective started every minute (the script runtime: no model, nothing spent).
  The window moves through Activity, Tasks, the Agent Control Center and Research Memory every five
  minutes.
- **The metric:** the WebKit page process's resident memory, sampled every minute. The median of
  minutes 20–30 against the median of the last 10 minutes, within 10%.
- **The packaged app's version (U1-P3)** is U1.8's, after the rebuild you approve.

## 4. Batches and checks
1. The split and the build's size check.
2. Polling on the Agents and Harness pages, and one refetch per event.
3. Virtualization, and the memoization symptom.
4. The budgets, the long session, and U1.7's record.

**Each batch has:**
- its own tests, failing before their fix;
- one mutant per change it tests, on its final code;
- the default look checked byte for byte against U1.5's stable images;
- the full WebKit and component suites;
- a review record sent to you, and a commit.

## 5. Batch 1, as built (2026-11-08), approved by you in advance
- **First load: 508.3 kB, from 1,387.9 kB** (the script 440.7 kB and the stylesheet 67.7 kB; gzipped,
  the script is about 136 kB). The budget is 600 kB.
- **What loads on use now:** the eight pages, the experiments pane's tree (React Flow with d3), the
  markdown renderer, and the terminal. The four explorers already did. The terminal loads its code
  inside its own box, which is drawn at once, so the gallery's dock is unchanged.
- **The build's check** (`ui/scripts/first-load.mjs`, run by `npm run build`):
  - It counts what `dist/index.html` loads before the app draws: the script, every script it preloads,
    and the stylesheet.
  - It fails over 600 kB. It also fails if a first-load script holds the code of anything that loads on
    use, each found by a string its code carries (the terminal's, React Flow's, the markdown parser's,
    and a line of each page and explorer).
  - Four unit tests run it on made-up builds.
- **The warm-up:** once the first view is drawn, the code of every part that loads on use is fetched in
  the background. WebKit has no idle callback, so in the app's window that's after a second.
- **Found while building: fetching the code wasn't enough.** React's lazy components still suspend for a
  moment on their first draw, even with their code already fetched. So each page flashed "Loading…"
  once, the first time it was opened.
  - Each part now keeps its component once its code is in, and draws it directly.
  - A part opened before its code arrived never remounts when it does: it keeps its component before
    React's own loading step ends, so it's never left drawn the slow way. A test proves that what you did
    in it survives the app redrawing around it. (I first fixed each part's way of drawing once per mount;
    its mutant survived, since the ordering already guarantees this, so that was taken out.)
- **Loading steps are marked** (`data-code-loading`, no visual change), so a test can tell code loading
  from data loading. A test opens every page in the rail after the warm-up and finds none.
- **Checks on the final code:** the whole WebKit suite (148), the component suite with no baseline
  updated, 144 unit tests, the layout and reduced-motion checks, and the defaults byte for byte (44 of
  U1.5's 50, the same six exceptions). I1.3's budget held: first pages in 92 to 154 ms on the synthetic
  store. 24 mutants, each killed: each split undone is refused by the build, and the one that searches the
  stylesheet as code breaks every real build, so its unit check was run alone.
- **One U1.6 test changed, not in what it checks.** The About jump's "you scroll away while a late section
  is on its way" clicked About in the app's first second, before the warm-up, so Settings' code arrived
  after the scroll. It now waits until Settings is drawn: its subject is the late section, not the code.
  In use, the warm-up has fetched Settings long before.

## 6. Batch 2, as built (2026-11-08), approved by you in advance
### One fetch per query for one change
- **Measured first:** one ticket cancelled while Tasks showed it in its inspector read the list twice and
  the ticket twice. The stream's message refreshed them at once; the catch-up that follows the same
  change refreshed them again about 150 ms later.
- **The fix** (`ui/src/data/flush.ts`): the stream's invalidations and the catch-up's go through one
  queue, flushed once when the catch-up ends, or after 0.3 s for a message no catch-up follows. Each key
  goes once, and none that another key already covers.
  - The catch-up never drops a key because a message named it, so a change that reaches only the log
    still refreshes what it names.
  - An update a message brings now shows up to 0.3 s later.
- The same test now reads each once.

### Polling on the Agents and Harness pages (I1-D3)
- **How it was decided:** for each of the 17 polls, every write that changes what its route returns was
  traced in the server's code, with whether it sends an event the page maps to that query.
- **Removed, four:** each is covered by events the page already maps, or now maps.
  - A ticket's diagnoses: each change writes a row naming the assignment and the ticket.
  - The notices: they're the engine-notice rows themselves.
  - Harness Evolution's versions: each insert is in the same transaction as its harness event.
  - A profile's drafts: a draft is written in the same transaction as `improvement-drafted`, which names
    its profile. The page didn't map that event to drafts; it does now.
- **Kept, thirteen, each watching something no event announces:**

| Page | Query | Its timer | What changes without an event |
| --- | --- | --- | --- |
| Agents | compute | 5 s | the SSH hosts read from your SSH config; a run's stop request |
| Agents | engine | 5 s | the dispatcher's pass count; which runtimes are installed |
| Agents | an assignment's activity | 4 s, while live | each agent request is stored with no event |
| Agents | improvements | 15 s | approvals expire by time; earlier runs are read from a file |
| Agents | a profile's proposals | 8 s | threshold changes; an adoption isn't mapped here |
| Agents | a profile's memory | 15 s | its row is written with no event, and its event can be skipped |
| Agents | a ticket's detail | 4 s | its effects, a workspace file and its tree change with no event mapped here |
| Harness | Harness²'s status | 10 s | Colima, Docker and git, read by commands |
| Harness | Harness² jobs | 1.5 s running, else 10 s | nothing announces them |
| Harness | improvements | 5 s running, else 30 s | as on the Agents page |
| Harness | an improvement | 5 s running, else 30 s | job files written mid-run |
| Harness | the canary | 5 s running, else 30 s | Docker, git, and the container's own file |
| Harness | measure | 3 s running, else 15 s | Colima, git, and the job's own file |

- **I1-D3, rerun as pre-registered, still fails for these two pages.** In their 10 quiet seconds the
  Agents page read the engine and compute, twice each (the notices no longer), and the Harness page read
  Harness²'s jobs and status. None of these is a running turn's output or status. The four views' own
  queries stay quiet.
  - Making those event-driven needs events from the server, a server change outside U1. It's listed with
    the other server fixes, for after U1's gate.
- **Found, not changed:** some events reach the page but are mapped to the wrong query. While these
  polls stay, nothing shows late. Listed for the same later change:
  - a change of the engine's workers names no query;
  - a profile memory's event names improvements, not its memory;
  - an adoption doesn't name its profile's proposals;
  - some ticket events (an assignment started, an effect queued or delivered) don't name the ticket's
    detail.

### Checks on the final code
- The whole WebKit suite (150), the component suite with no baseline updated, 147 unit tests, and the
  defaults byte for byte (44 of U1.5's 50, the same six exceptions). First pages on the synthetic store
  in 93 to 268 ms.
- Batch 2's own tests: 3 unit tests (the queue, with a mock clock, and the drafts event) and 2 WebKit
  tests (one fetch per query for one change; the four polls gone, with the page's clock run ahead and
  the event stream held off so only a timer could read).
- 14 mutants, each killed on the final code. Two first failed to build (my wording) and were reworded;
  the four poll mutants were run again once the quiet test held the stream off.

## 7. Batch 3, as built (2026-11-08), approved by you in advance
### Long texts, line by line
- **Above 2,000 lines,** a run's log, a file's preview and a Harness² diff are drawn line by line, only
  the lines in view (`ui/src/components/LongText.tsx`). Up to 2,000 lines, each is drawn as before.
- **Their lines don't wrap** (my choice, §3.4): each row has one height, so the view scrolls sideways
  instead. Today a run's log and a diff wrap; a file's preview didn't.
- **"Copy all"** sits above each, with the line count and a note that find and select-all reach only the
  lines in view. For a run's log it copies what the page keeps: its newest 512 KB, as the line above it
  already says (I1.3).
- **A line's height is measured,** so it holds at every text size. A diff's lines keep their added,
  removed and same marks.
- **Found while building: a long log at 130% stopped short of its newest line.** The log's own jump to
  the end ran before the view had measured a line at that size. The view now follows the end itself,
  after measuring.
- **Taken out again:** I first set the inner width to the longest line. No test could tell it apart,
  since lines that don't wrap already make the view scroll sideways, so it came out.

### Memoized heavy views: measured, none needed
- **The symptom (§3.5):** typing in a filter field with the list full, on the synthetic store, from each
  key press to the next frame.
- **Measured, in the full suite on the final code:** at most 18 ms in Tasks, 15 in Activity and 17 in
  Research Memory, against 50.
- So nothing was memoized. The test (`ui/e2e/z-typing.spec.ts`) stays, to catch it if that changes.

### Checks on the final code
- The whole WebKit suite (157), the component suite with no baseline updated, 148 unit tests, the layout
  and reduced-motion checks, and the defaults byte for byte (44 of U1.5's 50, the same six exceptions).
  First pages on the synthetic store in 80 to 156 ms.
- Batch 3's own tests: 1 unit test (the 2,000-line boundary) and 7 WebKit tests (a long log, file and diff
  each drawn as you scroll, with Copy all and their short forms unchanged; a long log at 130% in both
  themes, its lines never cut, with axe; and the typing measurement in the three explorers).
- 13 mutants, each killed on the final code. One first failed to build (my wording); one, lines that
  wrap, survived until the test's widest line had spaces to wrap at.

## 8. The budgets, the long session, and U1.7 done (2026-11-08)
### I1.3's budgets, re-measured on U1.7's last code commit (8a81cb4)
- **Each view's first page on the synthetic store** (100,000 events, 2,000 tickets, 5,000 records), in
  WebKit, against 1 s: Activity 156 ms, Tasks 94, Experiments 150, Research Memory 152, the Agent
  Control Center 80, Harness Evolution 103.
- **Beside I1's figures:** I1.3 measured each endpoint's first page at 3 to 69 ms of server time, and
  I1's gate measured each view's first page at 72 to 150 ms in your packaged app, on your store. The
  budgets hold, on the synthetic large store, which is U1.7's "done when".

### The long session (§3.7), as registered
- **Run as registered:** 2026-11-08, 09:52 to 11:52 EST, on its own checkout of U1.7's last code commit,
  8a81cb4: a debug MROS in test mode on its own temporary data, 120 scripted objectives (one a minute,
  nothing spent), the window moving through Activity, Tasks, the Agent Control Center and Research
  Memory every five minutes. Its page process's resident memory was sampled every minute.
- **Failed, as registered.** The median of minutes 20–30 was 190.1 MB; of the last 10 minutes, 162.5 MB.
  That's 14.5% lower, not within 10%. Resident memory never held still: its medians over 20 to 30 minutes
  ranged from 123 to 190 MB, with single samples from 75 to 233 MB.
- **What else was seen, as context only, not as the measure:**
  - Resident memory leaves out what macOS has compressed. At minute 81 the page held 87 MB resident
    against a physical footprint (which counts compressed memory) of 230 MB.
  - From then, the footprint was sampled every minute. It rose from 216 MB at minute 81 to a 304 MB peak,
    ending at 292. It wasn't sampled earlier, so it can't be set against minutes 20–30.
  - So memory, counted whole, wasn't seen to hold steady late in the session. Whether that's a leak, or
    growth with the session's data (120 objectives by its end), isn't known yet.
- **Next:** a diagnosis, not a re-grade: four runs from minute 0 with each page's own footprint, on this
  code and on the code before U1.7, with the load split apart. What they find is §9. The measure for
  U1-P3 (U1.8, Part 3) stays U1.7's unless you choose otherwise; I'll propose the footprint there.

### Where U1.7 stands: built, one verification failed
- **Its deliverables (`docs/U1-PLAN.md` § U1.7), each with where it's held:**

| Deliverable | Held by | Batch |
| --- | --- | --- |
| Lazy-loaded routes | every page, explorer, the tree, the markdown renderer and the terminal load on use; warmed once the first view is drawn | 1 |
| First load under 600 kB | 511.3 kB, checked by `npm run build` | 1 |
| Memoized heavy views | measured by its symptom (typing at most 18 ms against 50): none needed | 3 |
| Run logs capped and virtualized | capped at 512 KB since I1.3; drawn line by line past 2,000 lines | 3 |
| File previews and diffs virtualized | drawn line by line past 2,000 lines | 3 |
| No query refetched more than once for one event | one queue for the stream and the catch-up | 2 |

- **Its verification:** the budgets re-measured (above); the long session (above); the bundle's size
  checked in the build (there's no CI, so `npm run build` itself fails over 600 kB).
- **Also U1.7's, from I1's gate:** I1-D3. Four polls removed; thirteen kept, each named, so I1-D3 as
  pre-registered still fails for the Agents and Harness pages. The fix needs server events, a server
  change, listed for you outside U1.
- **Mutants on each batch's final code:** batch 1, 24; batch 2, 14; batch 3, 13. All killed.
- **Not done:** each of its three batches is done, and the long session failed as registered, its
  cause not known yet.
- **Approved by you in advance,** with the rest of U1. Each batch's record was sent to you as it was
  committed.

## 9. The diagnosis (2026-11-08): what made the session's memory grow
**Not a re-grade.** The session stays failed as registered (§8), and U1.7 stays "built, one verification
failed". These runs say why it failed. None ran two hours, so none gives the registered measure.

### Two findings, kept apart
- **The registered measure failed by falling, not by growing.** It used resident memory, which leaves out
  what macOS compresses, and macOS compresses a page's memory when it chooses. In these runs one page
  held 31 MB resident against a footprint of 89 MB in the same minute. So a median of resident memory
  follows the system's compression as much as the page.
- **The footprint grew only in WebKit as Playwright drives it.** There, every response the page
  fetches stays in the page's process until the page navigates, whatever the page's code does with
  it. In the app's own WebKit, nothing stays.

### What was run
All on the debug build of U1.7's last code commit (8a81cb4), in test mode. Each run had its own MROS,
temporary data and port, with scripted objectives (nothing spent). Each run sampled its own page's
process every minute. "After collection" means its garbage was collected first. The scripts are in
Claude's scratchpad, not committed.
- **In WebKit as Playwright drives it,** as the session ran:
  - four runs of 35 minutes;
  - two runs of 20 minutes after collection, each ending with a reload.

  The loads:
  - A, the session's: an objective a minute, the views cycled every 5 minutes;
  - B: the views cycled, no new objectives;
  - C: an objective a minute, the window on Activity;
  - D: A's on the code before U1.7 (e6ad5be).
- **A control of fetched data:** an idle page reads 100 pages of 500 events, three times (26.5 MB each
  time), dropping each at once, and then collects its garbage.
- **The same in a plain WebKit window with no inspector attached.** This is a small host built for the
  diagnosis: a WKWebView, the system's WebKit, which is the WebKit the app's window uses. It ran:
  - the control;
  - A for 20 minutes;
  - C for 20 minutes, with and without collection;
  - the control again, in Playwright's own WebKit build loaded into the same host.

### What they found
**The control (footprint after collection, MB):**

| Where | Idle | Round 1 | Round 2 | Round 3 | After a reload |
| --- | --- | --- | --- | --- | --- |
| Playwright driving its WebKit | 53 | 65 | 76 | 90 | 47 |
| The same, each read marked `no-store` | 53 | 78 | 100 | 114 | 53 |
| Playwright's WebKit build, in the plain host | 48 | 46 | 45 | 45 | 48 |
| The system's WebKit (the app's), in the plain host | 73 | 71 | 70 | 70 | 80 |

- **What kept the responses:**
  - **Not WebKit's memory cache.** It never keeps a `no-store` response, and MROS's API sends no cache
    headers.
  - **Not WebKit itself.** The same build keeps nothing without Playwright.
  - **What's left is Playwright's connection to the page.** Playwright drives the page through
    WebKit's inspector. The inspector keeps each response's body so that it can show it, and lets them
    go when the page navigates. That fits every run, though it wasn't isolated further.

**Under load (footprint, MB):**

| Run | Minute 1 | Minute 10 | Minute 20 | Trend, minutes 1–20 | After a reload |
| --- | --- | --- | --- | --- | --- |
| C after collection, Playwright | 61 | 103 | 137 | +4.45 MB a minute | 62 |
| C after collection, plain host | 88 | 100 | 90 | −0.12 MB a minute | 85 |
| C, Playwright | 58 | 101 | 143 | +4.29 MB a minute | 64 |
| C, plain host | 82 | 92 | 131 | +2.05 MB a minute | 84 |
| A after collection, Playwright | 61 | 81 | 84 | +1.01 MB a minute | 66 |
| A, Playwright | 57 | 93 | 93 | +1.52 MB a minute | 66 |
| A, plain host | 82 | 155 | 88 | −0.72 MB a minute | 89 |

- **In the app's own WebKit, what the page held stayed flat for 20 minutes under the heaviest load.**
  C after collection stayed between 88 and 109 MB, with no trend.
  - Without collection, the same load rose to 131 MB by minute 20. Under the same load, the run that
    collected first stayed flat, so that rise is garbage not yet collected, not memory the page keeps.
  - Whether the system's own collection holds it over two hours wasn't run.
- **In Playwright, the more a run fetched, the faster it grew.** C rereads Activity's list for each
  objective, and it grew fastest.
- **The code before U1.7 grew the same way** (D: 72 to 110 MB by minute 20), so U1.7 didn't cause it.
- **Element counts stayed flat in every run** (563 on Activity). The plain host also confirmed each
  minute that its page was visible, so it was never throttled as a hidden page.

### What it means
- **No fix in the app's code.** No run implicates it, so there's no batch 4.
- **What the session measured:**
  - its footprint measured Playwright's copies of the responses;
  - its registered measure, resident memory, measured the system's compression.
  - Neither says how the app's window holds memory over two hours.
- **What these runs are not:**
  - they're not the app's window, which has a stored profile, a visible window, and its own start-up
    script and messages;
  - they're 20 minutes, not two hours, so the registered measure (minutes 20–30 against the last 10)
    can't be computed from them;
  - they're the debug build, not the packaged app.
- **For U1-P3 (U1.8, Part 3), at your word:**
  - **A new option:** the plain host makes possible the session's load for two hours in the system's
    WebKit, with no inspector, on the debug build (scripted objectives, nothing spent). It would be
    "partly checked", since it isn't the packaged app.
  - **Adding it changes the gate's Part 3,** which needs a new version of `docs/U1-8-GATE.md`, so the
    choice is yours. It's asked of you there, beside a proposal to measure the footprint in place of
    resident memory.

### Where U1.7 stands now
**Built, one verification failed, its cause found.** The two-hour session failed as registered. Its
memory growth is Playwright's, not the app's. The packaged app's memory over a long session is U1-P3's
to check, by the method you choose.
