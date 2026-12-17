# U1.4: the views restyled, with their rules noted before the code

**Noted 2026-11-07, before any view changes** (`docs/U1-PLAN.md` § U1.4). U1.4 restyles every page
in Design A, makes the inventory's U1.4 fixes and the removals R3–R7, and ticks the inventory in
full. It changes no route, API or identifier (U1-N3), and no backend.

## 1. What "restyled" means, checkably
**Type** (design system §4).
- **Reading text** is set in the serif, at 16 px, a 1.6 line height and a 66-character measure.
  - It means claims, reports, agent narratives and chat messages.
  - It is defined once, as the `reading` class, and checked by its computed font on each view
    that has reading text.
- **The interface** is set in the sans, at a 1.45 line height.
- **Every number, id, seed and path** is set in mono, with tabular figures.
- **Sizes:** 12, 13, 14, 16, 20, 24 and 32 px only.
  - 13 px and 32 px are new tokens (`text-dense`, `text-display`), written through
    `scripts/theme-values.json` and `scripts/theme-write.py`, so `theme.css` still regenerates
    byte for byte. Tailwind's own `3xl` is 30 px, not 32.
  - The 25 one-off sizes (`text-[11px]` and the like) are retired.

**Color** (§5, your decision of 2026-11-07).
- Words keep the text colors. A hue colors only a mark: a glyph, a tag, a bar or a border.
- The 182 colored words become marks. An error is its words in the text color, after a hue mark
  (`InlineError`), or U1.2's `ErrorState`.

**Focus:** no element removes its focus ring. Each `outline-none` is removed, so the global ring
applies. **Found in U1.4's last step:** U1.1's global ring sits outside Tailwind's layers, so it already
outranked every `outline-none`. From U1.1 on, the class removed no ring (checked in WebKit). Removing it
is hygiene that keeps this rule true in code; batches 1–5's notes that a field "no longer removes its
focus ring" overstated it, and the inventory's notes are corrected.

**Components** (U1.2):
- every approval surface on `ApprovalCard`;
- statuses as `StateChip`;
- outcomes as `OutcomeTag`;
- a statement's facts as `FactsLine`;
- tables as `DataTable` where they are tabular;
- page parts as `Section`, `Card` and `Row`;
- empty, loading and error states from `States`.

**Density and width:**
- compact (32 px rows) for tables and timelines;
- comfortable for reading;
- the explorer views at full width;
- reading text at its measure.

**The checks, unit tests whose allowlists can only shrink.** Each records every file's count from
the tree at this commit, and fails if a count rises. U1.4 ends with every list empty:
- hue classes on words;
- sizes off the scale;
- `outline-none`;
- approve and deny calls outside `ApprovalCard`.

**The must-keep wording, word for word:** a test that each literal piece of every row in the
inventory's must-keep table still appears in the UI's source. A restyle can't reword an integrity
string.

**axe per view,** in both themes: no serious or critical violation.

## 2. Order
**The plan's order:**
1. the six I1 views: Activity, Tasks, the Agent Control Center, the Experiment Explorer, Harness
   Evolution and Research Memory;
2. then chat, Providers & Spending, Compute, Environment, Settings, Skills and Instances;
3. then the side panel's panes.

**Two exceptions:**
- **"Ask to renew" and the continuation's expiry come first,** because of R3's deadline (its
  continuation expires on 2026-11-20 at 22:52 EST). They live in the Research pane.
- **Activity is finished in full and shown to you before the rest,** so you approve the direction
  before seventeen more pages follow it. The rest come in a few batches, each shown.

## 3. The fixes, sorted against what the API already offers
Each is UI-only unless marked. Each has a test.

| Rows | The fix | Where |
| --- | --- | --- |
| R3's deadline | Every expiry in words: approval cards (`ApprovalCard`), mandates, the research choice card, R3's continuation | each view |
| R3's deadline | "Ask to renew" on a continued objective whose plan is stopped. It asks `POST /api/approvals` for a `research-continuation-renewal` card, a $0 card you approve at the window | the Research pane |
| AC-124 | "New objective" shows that it is loading | the Control Center |
| AC-28 | At a glance counts open stagnation proposals, from the profiles it already reads | the Control Center |
| AC-48, AC-72, PS-12, CH-29, HE-129 | Cards whose action is applied on their own page (adoption, rollback, a research choice, a chat's turn) are approved there; the generic lists say where (§4) | the Control Center, Providers & Spending |
| PS-8, the panels | Each capped list says how many it shows | Providers & Spending, the Control Center, the panes |
| AC-217 | A rubric's verdicts carry "a model's judgment, not MROS's verification" | the Control Center |
| AC-173, AC-194 | The mandate line says each effect in words, and adds the judge's share and the literature-query cap | the Control Center |
| RP-58 | The research choice card shows its title, detail and expiry | the Research pane |
| AC-21, RP-14, RP-16, CH-30, HE-42, HE-65, HE-116, HE-130, HE-131, HE-178, ST-9, EN-2, EN-3, EN-8, EN-11 | A button that needs you at the window, disabled, carries the presence explanation beside it | each view |
| RP-3 | A continued plan's line reads the plan's real state | the Research pane |
| AC-123 | Stale words reworded | the Control Center |
| CP-9 | "Set up" sends Modal to Providers & Spending, and says SSH hosts come from `~/.ssh/config` | Compute |
| CP-4 | "View history (n)" counts what Run history lists: each listed project's experiments' run counts | Compute |
| EP-21 | **Reworded, not re-pointed.** An experiment has no folder of its own: runs execute in the project's root, an agent's in its sandbox copy (`src/runs.rs`, the manifest's `cwd`). So the control says it opens the project's files, and an agent-made experiment names where its code is | the Experiments pane |
| EX-24, CH-31, CH-41 | Failures that showed nothing show their error (ST-3 goes with R4) | the Experiment Explorer, chat |
| U1.2's note | Research Memory's citations: a long id no longer overflows its node, and three columns are readable in the inspector | Research Memory |
| U1.3's note | Needs you's "N blocked tickets": one blocked ticket opens its inspector (`?open=`), several open Tasks filtered to blocked | the Control Center, Tasks |

**Outside U1, needing the server, so named here rather than dropped:**
- RP-66's ceiling for "Another round": its data has none.
- Paging past the approval lists' caps (50 and 100) and the research list's 200 roots. The pages
  say how many they show.
- Whether denying and "Stop spending" should need you at the window. That is still your question.
- A chat's turn card surviving a reload (CH-29). MROS's card for a turn names no chat and holds no
  message, so after a reload no chat can find it again or send its message. Found at batch 4's
  review (2026-11-07): batch 2's notes had said batch 4 would fix it. U1.4 does the other half:
  neither generic list approves a turn's card, and a card left behind can be declined on either.

The pages keep their gating as it is today, and the presence explanation says it as it does now.

## 4. The twelve approval surfaces
- **Each moves onto `ApprovalCard`, its behavior kept.**
  - Its Approve does what it does today.
  - Its Decline is gated, or not, exactly as on that page today. Whether Decline needs presence
    stays your open question.
  - A test per site checks both.
- **One behavior change, the stranded-adoption fix, pre-registered precisely:**
  - On the generic lists (At a glance, Providers & Spending), a card whose action is applied on its
    own page shows where it's applied, with a link, instead of a plain Approve.
  - Those kinds are adoption, rollback, a research choice, a chat's turn and a Harness Evolution
    adoption.
  - A plain Approve there approved without applying.
- **Its limits:**
  - nothing becomes approvable without presence;
  - nothing is approved anywhere it couldn't be before;
  - one place stops offering an Approve that stranded the card.

### Addendum, noted 2026-11-07 before batch 2's code
Reading the code for batch 2 found what the stranded-adoption fix needs. Each item is shown to you
as its own question at the batch's review.
- **The profile panel finds its own cards.**
  - It reads, from `/api/approvals`, the pending `harness-adoption` cards for its profile that
    carry no `subject.improvement`, and the pending `harness-rollback` cards for it.
  - So its card survives a reload, and a card an agent asked for is approvable there too. Today the
    card is the panel's memory only (AC-72), so a link to it would land on nothing.
  - A Harness Evolution handoff card (`subject.improvement`) is never applied through the profile's
    adopt route.
- **At a glance routes each kind.** Decline stays as it is there: it needs you at the window.
  - A profile's `harness-adoption`, and `harness-rollback`: a link to `/agents?profile=<id>`,
    which opens that profile's panel.
  - `research-choice`: a link to `/agents?ticket=<objective>`, which opens that objective's
    panel, with its research view. A plain Approve is refused there today (409).
  - A Harness Evolution `harness-adoption` (`subject.improvement`): words, no link. Harness
    Evolution holds that card in its memory only (HE-129); its link comes with batch 3's fix.
  - `agent-turn`: words, no link. Its card names no chat, and the chat's own card is lost on a
    reload (CH-29, batch 4). Approving it here would strand the turn.
  - The last two depart from "with a link", as said.
- **Every other kind is approved at a glance through `approveApplied`.** It's the same request,
  and it also shows "Approved, but not applied: …" when the engine couldn't apply the card
  (AC-48's second point).
- **New parameters on /agents,** each read once and then dropped from the address, as `?open=`
  is: `?profile=<id>` and `?ticket=<id>`.
- **Not built:** a rescue for adoption cards already approved elsewhere and never applied. That
  is your call. **You chose "Not now"** at batch 2's review (2026-11-07).

**Corrected the same day, still before the code.** The addendum assumed a Harness Evolution
handoff card carries `subject.improvement`. It doesn't:
- The card is a `harness-adoption` card with exactly a profile's own subject (`profile`,
  `version`, `digest`, `current`, `code`; `src/improve.rs`, `adopt`).
- Harness Evolution applies it through the same function as the profile's adopt route. It checks
  that the approval names the candidate's version, then calls `profiles::adopt` and emits the same
  `harness-version` event (`src/api.rs`, `adopt_improvement` and `adopt_harness`).

So:
- **The profile panel finds every pending adoption and rollback card for its profile,** whichever
  page asked for it.
- **At a glance links every adoption to its profile.** There is no "words, no link" case for
  Harness Evolution.
- **This also gives a Harness Evolution card somewhere to be applied** after its own page loses it
  (HE-129). Batch 3 still makes that page find its card.

### Addendum, noted 2026-11-07 before batch 4's code
- **Providers & Spending's approvals list is the other generic list.** It does what At a glance does
  since batch 2:
  - a card applied on its own page shows where instead of Approve (the same routing);
  - every other card is approved through `approveApplied`.

  Its Deny stays ungated, as on that page today.
- **Run history says it is loading** instead of "No runs yet." (IN-4), as EX-24's fix does for the
  Explorer's results.
- **Two more failures that showed nothing show their error,** like EX-24, CH-31 and CH-41: Compute's
  default-destination select (CP-6) and Settings' theme (ST-2).

### Addendum, noted 2026-11-07 after batch 4's review, before the code
You chose "Fix them next" for two failures that still showed nothing:
- **Chat's Stop (CH-38):** a Stop that fails shows its error above the message box, as a failed
  Cancel does (CH-31). The error clears when you send your next message.
- **A variable's delete (EN-11):** a delete that fails shows its error in the variable's row, under
  its value, where a failed save shows its own. The row shows its latest action's error: a save
  clears an earlier delete's error, and a delete an earlier save's.

Each is UI-only, with a test on the throwaway MROS whose failure is a mock.

**Found while reading the code, and left as it is:** after a failed Cancel on a profile chat's turn
card, approving that card leaves the Cancel's error above the message box until the next Cancel. A
test would have to press Approve with you at the window, which would send a turn through the model
gateway, so it isn't changed.

### Addendum, noted 2026-11-07 before batch 5's code
Batch 5 is the side panel's panes: Research, Experiments, Files and Artifacts. Reading their code
settled these, before any of it changes:
- **The research choice card moves onto `ApprovalCard` (RP-58), its behavior kept.**
  - It shows the card's title, detail, ceiling and expiry. Today it shows none of them.
  - It has no single Approve. Each candidate keeps its own "Choose this question", and the round keeps
    "Another round" and "End the plan". All of them stay in the card's body, in today's order, so the
    narrow pane keeps its width for them. `ApprovalCard`'s Approve becomes optional for this, as its
    Decline did in batch 3; every other card is unchanged.
  - Gating is unchanged: Choose and Another round need you; End the plan doesn't, and is off only while
    it runs.
- **The judge's calibration card moves onto `ApprovalCard` (RP-16), its behavior kept.**
  - "Approve its calibration ({ceiling})" needs you, as today, and it has no Decline, as today.
  - "What the approval covers", a disclosure today, becomes the card's detail, shown on it, as
    Harness Evolution's run approval did in batch 3.
  - Once approved, "Start the calibration" is the card's further action, needing you no more than
    today. "Ask to approve a calibration" stays a plain button: there is no card yet.
- **Presence, in the pane's own words where it has them.** The plan's Resume and the choice card keep
  "This needs the MROS window: your choice, another round, resuming and your reviews are yours alone.",
  and each claim keeps "Your review needs the MROS window." Each control that needs you points to its
  explanation (`aria-describedby`). The judge's card has none today (RP-14, RP-16), so it shows AC-45's
  words once, as approval cards do elsewhere.
- **A continued objective's line reads its plan's real state (RP-3).** The list (GET /api/research)
  gives a continued plan's state and stage only. So for each continued objective, the pane also reads
  its research view (GET /api/research/{root}), the same read an opened objective makes, under the
  same key, and words its line from that plan. Until the read returns, the line says it's loading.
  Other objectives' lines are unchanged.
- **The list says what it shows:** "{n} research objectives in this project, from MROS's newest 200
  objectives." The server reads the newest 200 objectives and keeps the research ones, so the pane
  can't tell when an older one is left out. It says where its list comes from, never a count it can't
  compute.
- **EP-21, reworded:**
  - The experiment's files control (a row's icon, a tree card's "Code") is labelled "Open the project's
    files", with each one's name saying its experiment, and the tree card's button reads "Files".
  - An agent-made experiment's line says where its code is: its branch's last commit, which isn't
    what Files shows.
- **Hues that marked nothing go.** The file icons' colors (blue code, amber data, purple images, teal
  text) and the experiment card's colored hovers become the text's own colors. The card's red or green
  "Runs" square, color alone, becomes a mark.
- **The run log keeps its look.** Its view is the dock's, whose image you approved in U1.3, so its
  restyle changes no pixel of that baseline. U1's component suite checks it.
- **Private files' Save stays as it is (SP-15).** It isn't off without you, though the server needs you:
  pressing it then fails with the server's presence message, which says why. U1.4 keeps each page's
  gating, so gating it is your call, asked at batch 5's review.

### Addendum, noted 2026-11-07 after batch 5's review, before the code
You chose "Gate it" for Private files' Save (SP-15). Without you at the window it is off, and it points to
the presence explanation, AC-45's words, shown once in the Private view, as Environment's controls do. The
server already refuses it without you, so nothing that works today stops working. The patterns box stays
editable: only saving needs you. UI-only, with a test and a mutant each.

### Addendum, noted 2026-11-07 before U1.4's last step
The last step has two parts, each shown to you before its commit.

**Part 1: the shared components, the shell's rows, and every page at U1.4's end.**
- **The last hues, sizes and focus rings, all in shared components:**
  - **The page title** (every page's `PageHeader`) moves to the design system's title size, 32 px
    (`text-display`: "32 (titles)", ASIST-DESIGN-SYSTEM.md). Today it is Tailwind's 30 px, off the
    scale. Every page's title grows 2 px, so every page's image changes.
  - **The evidence chip** goes to 12 px (it is 11), wherever a record is cited.
  - **Inspector's raw record and the technical diagram's labels** go to 12 px (they are 11).
  - **ApprovalCard's error and a chart's refusal to mix phases** show the message in the text color,
    after a red mark, as InlineError draws it.
  - **The rail's chat filter and its new-project form** use the shared fields. The form's error follows
    a red mark.
  - **The command palette's search box and the main region** lose their `outline-none`. Found while
    building: the class was dead, since U1.1's ring outranks it (see §1), so their rings showed already.
- **Approved baselines that move:**
  - U1.2's and U1.3's component baselines are pixel-exact, so the component suite names every one
    these changes move.
  - Only those are retaken, by U1.2's method: the fixed clock, kept only if three further runs match.
  - Each is shown to you old beside new. None is committed before you approve it.
- **The shell's (SH) and shared components' (UI) rows** are ticked after checking each one against
  U1-3-SHELL.md, U1-2-COMPONENTS.md and U1.3's commit (6b90da4). Batch 5 found three rows made
  earlier and never ticked.
- **Every page at U1.4's end:**
  - One reference run of every page and opened state, in both themes, kept in the scratchpad. U1.0's
    committed images in `docs/u1-reference` stay as they are.
  - Its text is §6's "after" for nothing-lost, every page at once.
  - The rows shown only after an interaction are listed, each with how it was checked.

**Part 2: Journeys 1–6, recorded (§8).**
- **Walked in WebKit on the throwaway MROS,** extending `e2e/journeys.spec.ts`, which already walks
  Journeys 3 and 6 by keyboard.
- **Each screen is labeled synthetic on the image itself:** a banner the test adds above the page
  before each screenshot. It is never part of the app.
- **Journeys 1 and 4 run on mocks,** labeled so on the image. Journey 4's candidate is labeled a mock,
  never an improvement demonstrated.
- **Journey 6's done-when** is a scripted restart checked against an independent record: the restart
  script's own log and the signed tables. It is run if the throwaway MROS can be restarted within the
  test. Otherwise the record says plainly that it wasn't.
- **The images** are masked and privacy-scanned like the reference images. They are committed in
  `docs/u1-4-journeys/` only after you approve them.

**Not in U1.4:** checking workflows in the packaged app (your correction) belongs to U1's gate
(U1.8), after a rebuild at your OK, with a backup first. The app is not rebuilt.

## 5. The removals, approved 2026-11-07
- **R3:** Settings' "GitHub publishing" switch.
- **R4:** Settings' "Colored markdown" switch.
- **R5:** "Language: English".
- **R6:** chat's "Attach a PDF or image" button.
- **R7:** the button behavior of Compute's "Configured" cards. The cards stay, with their
  information.

Each is UI-only: its stored setting stays untouched. Each row is ticked "removed, approved
2026-11-07", and a test checks its words are gone.

## 6. The inventory, ticked in full (U1-I1)
**Every row gets a status:**
- kept;
- restyled;
- moved (where to);
- reworded (by which fix);
- removed (with your approval's date).

That covers the rows U1.1 to U1.3 changed too.

**"Nothing lost," checked rather than recalled:**
- **Before:** each page's text from U1.0's reference run on a6622f1, the tree the inventory was
  taken from. It was kept in the scratchpad, outside the repository.
- **After:** each page's text from the same spec at U1.4's end, on the same fixtures.
- **Normalized:** ids, times and money amounts.
- **The rule:** every string present before and missing after must be explained: an approved
  removal, a fix's rewording, or a move (to the dock, the palette or the rail).
- **What this can't see:** text shown only after an interaction (dialogs, forms, inspectors, a
  run's log). Those rows are listed and checked by hand.

**U1-I1 itself is your review,** page by page.

## 7. The page images (U1-V1)
- **Taken with U1.0's reference spec,** updated:
  - its page list follows U1.3 (the terminal opens the dock; Customize is Skills);
  - it captures full pages, since long ones like the Agent Control Center don't fit 1280×800;
  - it masks the dock's terminal, whose prompt shows this Mac's user and host names;
  - **added at batch 3:** it also masks any path under your home folder that a page shows, marked
    `data-private-path` (Harness Evolution's Harness² source). U1.0's committed images of that page
    show it unmasked: you chose to leave them (2026-11-07), as masking the files wouldn't remove
    them from git history;
  - it runs the privacy scan on each page's text, in the scratchpad.
  - **Added in batches 1 to 3:** opened states (an inspector, a panel, a detail), which U1.0 didn't
    take, so they have no "before"; and states the throwaway MROS can't make, with reads answered
    in flight, each named a mock.
- **Shown before beside after,** per view, in both themes, for your approval.
- **These are review images, not pixel-checked regressions:** the pages show server ids and times
  that differ on every run. The pixel-checked regressions stay the components' (U1.2, U1.3).

## 8. Journeys 1–6, walked in WebKit and recorded
- **Synthetic, and labeled so:** on the throwaway MROS, with scripted runtimes and synthetic
  fixtures, and each screen labeled synthetic. They are recorded as screenshots in
  `docs/u1-4-journeys/`.
- **Not exercised:**
  - Journey 1's live team (literature to a design) needs paid model calls.
  - Journey 4's real stagnation proposal can't be manufactured (your rule).

  Their screens are shown with the synthetic fixtures, labeled, and never as an improvement
  demonstrated.

## 9. Exceptions you approved
Batch 1 (Tasks, the Experiment Explorer, Research Memory), approved 2026-11-07: "Approve batch 1; Activity's empty date fields: Keep it; the runs table: Accept; the citation nodes: Accept".
- **The Experiment Explorer's runs table** stays a plain index table, not `DataTable`: it has five
  fixed columns and nothing to sort or choose. No cell wraps; in a narrow pane the run id gives way,
  cut with an ellipsis, its full text kept (and in its tooltip).
- **Research Memory's citation picture** shows each record as a short id in mono, not "cites {id}" or
  "cited by {id}": the picture is a mouse-only drawing, "cites" is on each edge with its arrow, and
  the words and full ids are in the list under it (RM-43, RM-45).

Batch 2 (the Agent Control Center), approved 2026-11-07: "Approve batch 2; the approval changes: Accept all; the runtimes table: Accept; a rescue for adoptions already stranded: Not now".
- **The Agent Control Center's Execution runtimes table** stays a plain index table, not `DataTable`:
  three fixed columns and a fixed row, with nothing to sort or choose.

Batch 3 (Harness Evolution), approved 2026-11-07: "Approve batch 3"; U1.0's images of it, which show a path under your home folder: "Leave them".
- No new exception. Its three run approvals keep having no Decline, as before: `ApprovalCard`'s Decline
  is now optional for that.

Batch 4 (chat, Providers & Spending, Compute, Run history, Environment, Settings and Skills), approved
2026-11-07: "Approve batch 4"; U1.0's Settings images, which show a path under your home folder: "Leave
them"; CH-38 and EN-11, two failures that still showed nothing: "Fix them next".
- No new exception.

Batch 5 (the side panel's panes: Research, Experiments, Files and Artifacts), approved 2026-11-07: "Approve
batch 5"; Private files' Save (SP-15), which the server refuses without you but the pane didn't gate: "Gate it".
- No new exception. Every approval surface is on `ApprovalCard` now.

The last step's part 1 (the shared components' last fixes, the page title at 32 px, the SH and UI rows,
every page at U1.4's end), approved 2026-11-07: "Approve part 1"; the six moved component baselines:
"Approve the new six".
- No new exception.

The last step's part 2 (Journeys 1–6 recorded, and the nothing-lost record in full), approved 2026-11-07:
"Approve part 2".
- No new exception.

## Done when
- Every page is restyled, with every check's allowlist empty.
- The inventory is fully ticked, with the nothing-lost check explained in full.
- You approve the page images, view by view.
- The journeys are recorded, each labeled.

**Done, 2026-11-07, on each:**
- **Restyled, every check empty:** batches 1–5 and the last step's part 1 (442251c). The hue-word,
  off-scale and `outline-none` allowlists are empty, and every approval surface is on `ApprovalCard`.
  A count above zero fails the unit tests.
- **The inventory, ticked, nothing lost:** all 998 rows have a status. Every page's text, U1.0 against
  U1.4's end, and every row the text can't see are in `docs/U1-4-NOTHING-LOST.md`, each missing line
  and each unseen row explained. It says what it can't show: tests name only 216 of the 413 rows whose
  words appear on no page.
- **The page images, approved view by view:** batches 1–5 and part 1, at your words in §9. U1.0's
  committed images stay as they are, at your choice.
- **The journeys, recorded and labeled:** `docs/u1-4-journeys/`, 20 screens, each labeled synthetic on
  the image, 4 of them mocks and labeled so. Journeys 1 and 4 aren't exercised live: they need paid
  calls, and a stagnation proposal can't be manufactured. Journey 6's done-when is checked by two engine
  tests (a kill-9 and restart against the signed tables), not by the screens.

**Not done in U1.4, by design:**
- Checking workflows in the packaged app: U1's gate, U1.8, after a rebuild at your OK.
- The app isn't rebuilt.
- A chat's turn card surviving a reload, and the rest of §3's "outside U1" list: they need the server.
