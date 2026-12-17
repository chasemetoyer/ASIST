# U1.6: customization, its rules noted before the code

U1.6 makes the interface yours: the preferences the plan lists (`docs/U1-PLAN.md` § U1.6), saved on the
server, and Settings reorganized. It changes the interface only: U1's no-backend rule holds
(`git diff a6622f1 -- src/ workers/` stays empty).

## 1. Already decided
- **The preferences** (the plan, and the design system §11): theme; density; base font size, 90–130%;
  reduced motion, on top of the system's setting; rail pinning and order; saved filters per view;
  table columns; inspector position.
- **Density** (the design system §6): two densities, compact and comfortable, "chosen per view, with
  a user override".
- **Motion** (the design system §9): transitions between real states only, and none under reduced
  motion.
- **Settings** has four sections: Appearance, Agents, Research and Storage. U1.5 added About as the
  last.
- **Colored markdown:** "applied, or removed if you prefer". You chose removal (R4, 2026-11-07), and
  U1.4 removed its switch. The stored value stays, since removing it would change the server, and
  nothing reads it.
- **The verification** (the plan, and the test matrix's U1-P1): preferences survive a restart;
  130% text breaks no layout; reduced motion removes every transition.

## 2. Your answers (2026-11-07), asked before these rules
1. **The rail: "Pin and reorder".** A Pinned group at the top of the rail holds the pages and projects
   you pin. The five groups go in your order, and ⌘1–5 follow the order shown. You set them in
   Settings › Appearance and from each rail entry.
2. **Filters: "Remember the last ones".** Each explorer reopens with the filters you last applied,
   saved on the server. A line says the view is filtered, and Clear resets it.
3. **The inspector: "Right or bottom".** It goes beside the list, as now, or under it with the list
   above. The bottom dock stays below both.
4. **Settings › Research: "The claim judge".** MROS's claim judge card goes here, since it sets the
   judge for later mandates in every project. It also stays in each project's Research pane.

## 3. Where the preferences are kept, with no change to the server
The server already keeps two stores, and both merge the top-level keys they're sent:
- **`/api/settings`, your settings:** theme, and now `density`, `textScale` and `reduceMotion`.
  - Like the theme, they're appearance, so a change shows on Activity as "settings-changed". That
    event names the keys, never the values, as it has since I1.1b.
  - Other windows pick up the change from the event stream.
- **`/api/ui-state`, the layout:** the rail's width, the inspector's width and the dock's state,
  and now `railPinned`, `railOrder`, `inspectorPosition`, `inspectorHeight`, one `filters:<view>`
  key per explorer, and one `columns:<table>` key per table.
  - Each is a top-level key of its own, since the server merges top-level keys only.
  - Nothing here goes on the timeline: filters change often, and they're layout.

The server stores whatever it's sent, so **the page checks every value it reads.** A missing or
unknown value falls back to its default, and a number out of range is clamped.

**The defaults reproduce U1.5's look exactly:** compact, 100%, motion as the system says, the
inspector on the right, the groups in today's order, nothing pinned, no filters, and each table's
own columns. So every approved baseline and reference image stays as it is, apart from Settings,
whose sections move.

**Painted first.** Density, text size and motion are copied to browser storage, like the theme
(U1.1), and applied before the first frame, so the page never flashes or jumps when it loads.
Settings' values win when they arrive.
- As with the theme, the copy is updated only when a read of your settings succeeds, never when one
  is merely invalidated.
- Otherwise a change in Settings would flash the old value back (U1.1's lesson).

## 4. What U1.6 builds, in three batches, each shown to you
### Batch 1: Settings, density, text size, reduced motion
- **Settings reorganized:**
  - Appearance: theme, density, text size, reduce motion; batch 2 adds the rail and the inspector;
  - Agents: the harnesses, and the recurring-difficulty thresholds;
  - Research: MROS's claim judge, the same card as in the Research pane. It's exported from where
    it lives (`panel/ResearchPane.tsx`), not moved, so its must-keep wording (RP-9, RP-11, RP-16)
    stays in the file its rows cite;
  - Storage: the data folder;
  - About, last, as U1.5 made it.

  Every line Settings shows today stays, word for word, in its new place.
- **Density: Compact or Comfortable,** for lists and tables.
  - Compact is the default, and it's today's look: two-line list rows 44 px tall, table rows 32 px.
  - Comfortable makes them 56 px and 40 px, with their padding to match.
  - Reading text (chat, the reading views) keeps its 66-character measure and spacing in both,
    since it's set for reading already. That's the "per view" part of the design system's rule.
- **Text size: 90%, 100%, 110%, 120% or 130%.**
  - It sets the page's root font size. Every size set in rem scales with it, so text and the
    spacing set in rem grow together.
  - Borders, and the rail's and inspector's widths, which you set by dragging, stay in px.
  - Fixed-height rows (Research Memory, Tasks, Activity, the tables) are sized from it: base
    height × scale, rounded. A row then never clips its two lines.
- **Reduce motion: a switch.** Motion is off when the switch or your Mac's own setting says so.
  - "Off" means every CSS transition and animation (the spinners, the tooltip's fade) and the
    terminal cursor's blink.
  - A spinner then stands still beside its words, such as "Working…".
- **The footer's jump to About, made robust.** The claim judge's card comes to sit above Storage
  and About, and its data arrives late, so U1.5's re-scroll on each read wouldn't cover it.
  - While the jump is pending, any change in the page's height brings About back into view.
  - It's pending until you scroll, click or press a key, or until 5 s pass.
  - So a section added later can't push About off the screen again.
- **U1.5's owed checks:**
  - a second click on the footer scrolls back to About, with a test and a mutant;
  - E1 holds back the read that now lands on screen above About, found by a probe, not assumed;
  - the two About mutants run three times each again, since Settings' layout changes.

### Batch 2: the rail and the inspector
- **The Pinned group,** at the top of the rail, above the five groups. It has no ⌘ number of its
  own.
  - **A pinned page is a shortcut:** it also stays in its group, so a group never empties and
    ⌘1–5 always have a target.
  - **A pinned project moves up into Pinned** with its chats, as pinned folders do, and leaves
    Workspace's list while it's pinned.
  - **This split is my proposal, not part of your answer.** Your answer said only "a Pinned group
    for pages and projects you pin". Batch 2's review shows it as its own item, with the
    alternative of both behaving alike.
  - **You pin and unpin** from a pin button on each rail entry and project, shown on hover and
    on keyboard focus, and from Settings › Appearance › Rail.
  - A pinned page or project that no longer exists is skipped.
- **The groups' order.** Settings › Appearance › Rail lists the five groups with Move up and Move
  down.
  - Workspace keeps the remaining height wherever it sits. Groups before it stack at the top, and
    groups after it sit at the bottom behind a rule, as System does now.
  - ⌘1–5 focus the groups in the order shown.
  - The palette and the breadcrumbs keep each group's name.
- **The inspector: Right or Bottom,** in Settings › Appearance, for Research Memory, Tasks and
  Activity.
  - Bottom puts it under the list, resized by its top edge, with its height saved
    (`inspectorHeight`).
  - The list always keeps room for at least three rows. The dock stays below both.

### Batch 3: filters and table columns
- **Filters remembered** in Tasks, Activity, Research Memory and the Experiment Explorer.
  - Each saves the filters you apply under `filters:<view>`, and reopens with them.
  - A link that applies filters (Needs you's `?status=blocked`) counts as applying them.
  - `?open=<id>` opens an item and leaves the filters alone.
  - A line under the filters says the view is filtered as you left it, with Clear. Clear resets
    the filters and saves the reset.
  - A date range is saved as the dates you chose, not as "the last N days".
- **Table columns:** a table's column chooser saves the columns you show (`columns:<table>`), and
  the table opens with them.
  - A saved column that no longer exists is ignored, and at least one column always shows (U1.2's
    rule).
  - Today one table has a chooser: Providers & Spending's ledger (U1.2's DataTable). Adding
    choosers to other tables isn't in U1.6.
- **The restart check, then U1.6's done record.**

## 5. Checks
- **Unit tests:**
  - every preference read back: its default, an unknown value, and an out-of-range number
    clamped;
  - the row heights for each density and text size;
  - the rail: order and pins applied, unknown ids skipped, and ⌘1–5 mapped to the order shown;
  - each explorer's filters saved and read back;
  - a table's saved columns read back.
- **WebKit tests,** each with axe in both themes on the surfaces it changes:
  - **Each preference applies everywhere.** Each is set in Settings, then checked on every page
    it touches.
  - **Each preference persists** after a reload, with browser storage emptied, so the server is
    the source.
  - **Preferences survive a restart:** the test starts its own MROS, sets every preference, stops
    it, starts it again on the same data, and finds them all.
    - It runs isolated, as the suite's own MROS does: a temporary data folder, file secrets
      (never the Keychain), a free port.
    - It stops its MROS in a `finally`, even when a check fails.
  - **A stale browser copy loses to the server:** with browser storage holding other values than
    Settings, the server's values apply after load and never flicker back.
  - **90% and 130% text break no layout,** on every page and opened state of the reference run, in
    both densities:
    - nothing scrolls sideways;
    - no fixed-height row or box clips or overflows its text;
    - truncation with an ellipsis, and line clamps, count as design, not breaks.
  - **Reduced motion removes every transition and animation.** The test runs twice: with the
    switch on, and with the system's setting on and the switch off. A scan of the page at rest
    would miss what moves only on demand, so each source is exercised:
    - a spinner is made to render (a pending send), and its `animation-name` must be none;
    - an element with a tooltip is focused, and its `::after` must have no transition;
    - a terminal already open when the switch flips must stop blinking (`cursorBlink` false), so
      the setting reaches a live terminal, not only new ones;
    - every element's computed transition and animation are none on every page.
  - ⌘1–5 follow the groups' order, and pins work by keyboard alone.
- **Mutation testing,** one mutant per change tested, on the final code. A mutant that depends on
  timing runs three times and must fail all three.
- **The defaults change nothing, checked byte for byte:**
  - the component suite passes with no baseline updated;
  - a reference run on batch 1's code at the defaults reproduces exactly every image that two runs
    of U1.5's code reproduce byte for byte, apart from Settings. Images that vary between two of
    U1.5's own runs (times, ids) are compared by their text instead.
- **Images:**
  - each preference's effect is shown to you before and after: comfortable, 130%, the pinned and
    reordered rail, the inspector at the bottom, a remembered filter;
  - U1.0's committed images stay as they are.
- **Nothing lost:** Settings' text keeps every line, reordered. Each other change is explained.

## 6. Batch 1, as built (2026-11-08)
Built as §4 says. Each finding below was fixed before you saw the batch.
- **Two quick changes could flash the first one's old value back.** A read of your settings asked
  before the second change could land after it.
  - Now, while a change of yours is being saved, a read of your settings doesn't overwrite the page.
  - The test holds each save 1.5 s before MROS has it and answers each read 0.5 s late, so that read
    lands between the two.
- **130% text broke seven places, now fixed:**
  - the claim judge's model buttons in the Research pane couldn't wrap;
  - Harness Evolution's canary task select ran past its column;
  - a row of the Experiments pane ran 5 px past the pane;
  - a stacked approval card's button couldn't wrap;
  - the breadcrumb squeezed the current page's name to a letter;
  - the Files pane squeezed its branch;
  - the Recent calls table squeezed its Error column's header.

  Each fix applies above 100% only, or leaves 100% byte for byte, so U1.5's look stands at the default.

  **Correction (2026-11-08, found by U1's gate: `docs/U1-GATE-RESULTS.md`, item 8):** one fix didn't.
  Letting the two canary forms' field column shrink (`minmax(0,1fr)`) also changed Harness Evolution at
  100%. Each "reasoning" menu moved to a second line, 12 px taller in all. The Task menu now stays inside
  its card: in U1.5's approved image it ran past the card's edge at 100% too. The byte-for-byte check
  couldn't see this, because Harness Evolution's images vary between runs and aren't among the 50 it
  compares.
- **Wrapping a label at 100% moved its text by a sub-pixel,** as the byte-for-byte check found. So a label
  wraps only above 100% text: a `larger-text` variant, made with the theme's generator.
- **One exception, for your approval.** At 130% the Recent calls table scrolls sideways, since its columns
  don't fit its card and cutting them would hide figures. WCAG 1.4.10 (reflow) excepts data tables. §5
  said nothing may scroll sideways, so the layout check now lets a data grid scroll sideways, and says so.
- **The layout check was extended.** The first one looked only for text cut downward. A review capture
  showed the breadcrumb's "N", so it now also finds text cut sideways, and an ellipsis left less than
  three characters' room.
- **Three changes proved unneeded.** Mutants that survived showed it:
  - clamping the text size: the nearest step already does it;
  - scaling the table's header: its text fits 28 px at every size;
  - a width cap on Harness Evolution's fields: a grid item stretches to its column;
  - letting the improvement form's field column shrink: none of its fields is too wide.

  They're reverted. The two canary forms' columns, which their mutants showed are needed, stay.
- **A test that couldn't fail was rewritten.** The motion test relied on a terminal surviving a full
  page load, but the dock's tabs are kept on the server and shared by the suite. It now clears the dock
  first, and keeps its terminal open by moving within the app.
- **The defaults, byte for byte:** 44 of U1.5's 50 reproducible images reproduce exactly.
  - Settings, in both themes, changed by design.
  - The Tasks and Activity empty states, in both themes, differ only inside their empty date fields.
    WebKit draws today's date there: U1.5's runs were on 2026-11-07, these on the 8th. Their text
    matches.
  - The other 30, which vary between U1.5's own runs, match by their text.
  - The component suite passes with no baseline updated.
- **Another open window didn't follow a change,** and the theme had the same gap since U1.1. §3 said
  other windows pick up a change from the event stream. The event invalidates your settings, but outside
  Settings no part of the page read them, so nothing read them again. The app's shell now reads them
  wherever you are. A test proves it with a second window, and checks that Activity names the keys,
  never the values.
- **Axe on what batch 1 changed:** every surface it touched, at 130%, comfortable, with reduce motion
  on, in both themes. No serious or critical finding.
- **A U1.4 test read Compute's destination options before they'd arrived.** It failed once in a full
  run, on a page batch 1 doesn't touch. It now waits for the options, and passed three runs out of three.
- **On the final code:**
  - 131 unit, 110 component and 128 WebKit tests pass, and the typecheck passes;
  - reduced motion on all 40 pages and opened states, under the switch and under the system's setting:
    nothing on any of them moves;
  - 39 mutants, one per change tested, each built and each failed by its own check;
  - the five that depend on timing (the save guard, and the jump to About's four) failed all three
    runs each.

## 7. Batch 1, approved by you on 2026-11-08
- **Batch 1: "Approve batch 1".** You saw it on its review page, with its checks, and the pages at the
  defaults and at 130% beside each other.
- **Data tables: "Allow it".** Above 100% text a data table may scroll sideways, since cutting its
  columns would hide figures and WCAG 1.4.10 (reflow) excepts data tables. Nothing else may scroll
  sideways, and the layout check enforces both.
- **In advance, the rest: "approve all batches and the rest of u automatically"** (your words, during
  batch 1's commit). Batches 2 and 3, and U1.7 and U1.8, go ahead without stopping for your approval;
  each still gets its review page and its record here.
  - Not covered, by your standing rules: rebuilding the app (U1.8's packaged-app checks), which still
    waits for your OK and a backup first; the research list's server fix, its own approved change after
    U1's gate; any new package; any spending.
  - Where a choice is mine rather than yours, it's marked so in the doc it belongs to.

## 8. Batch 2, as built (2026-11-08), approved by you in advance
Built as §4 says, with these choices of mine and these findings:
- **Pages are shortcuts; projects move up** (§4's proposal, marked there as mine). Since you approved the
  rest in advance, it stands. If you'd rather both behaved alike, say so.
- **A window too short for a bottom inspector** (my choice; §4 hadn't said).
  - At 130% in an 800 px window, Activity's title and filters leave its list and a 200 px inspector too
    little room. The inspector then opens on the right, and at the bottom again the next time it opens
    with room.
  - The list and a bottom inspector share one height, so the choice can't flip back and forth while it's
    open.
- **An inspector isn't placed before your layout is read.** A test that held the read back 1.5 s found
  this. Placed early, it went on the right; beside it, the list's filters wrapped more, the room looked
  smaller, and it stayed there.
- **If your layout can't be read, an inspector still opens, on the right** (found at review, before the
  commit).
  - Waiting for your layout, an inspector would have waited forever when the read failed.
  - It now waits only until the first read settles, answered or failed, and opens on the right if it
    failed, as before U1.6.
  - "Answered or failed" alone wasn't enough. With no data, each new read of a failed query puts it back to
    pending, so an inspector that mounted on the failure read again, unmounted, and looped twice a second.
    It waits on "read once", which stays settled.
  - A test answers the read with a 500 and finds the inspector on the right.
- **A pin button sits over its entry's end, in a box of its own, hidden at rest.** So the rail at rest is
  U1.5's byte for byte, and the entry stays its group's only button, which is how U1.3's tests read a
  group. A project's pin button comes after its "+", which keeps U1.3's keyboard path to the "+".
- **Two U1.3 tests changed, not what they check:**
  - ⌘K's results are now read inside the palette, since Settings' new select has options too.
  - "Every page reachable by keyboard" presses Alt+Tab until the entry has the focus, since each entry's
    pin button is a stop after it.
- **Two saves at once could lose one** (a probe lost 1 pair in 40). MROS merges each save of your settings
  or layout by reading, then writing. Each window now sends them one at a time.
  - The server's own fix, merging in one step, is a server change, so it's outside U1 and yours to decide.
    I suggest doing it with the research list's, after U1's gate.
- **The page itself never scrolls** (found while checking Settings' jump to About).
  - Labels kept for screen readers, and a few panels at 130%, reached below the window, so the page was
    taller than the window (Settings' was 985 px in an 800 px window). A jump, such as Settings' footer to
    About, could then scroll the whole app, rail and all.
  - The app's own top box now holds them, with paint containment, so the app scrolls only inside its
    panes. The box fills the window and never scrolls, so a fixed element keeps its place.
  - It's on the app's box, not on the page's `#root`, which the component gallery shares.
  - The layout check now fails if the page itself can scroll, and the About test fails if the jump
    scrolls it.

## 9. Batch 3, as built (2026-11-08), approved by you in advance
Built as §4 says, with these choices of mine and these findings:
- **Where it's kept:** `filters:tasks`, `filters:activity`, `filters:memory`, `filters:experiments` and
  `columns:recent-calls` in your layout, each checked when read (`ui/src/shell/viewPrefs.ts`): a key a
  view doesn't have is dropped, a value it can't take is its default, and a date must be a real date and
  time as its field gives it.
- **The line shows only when a view opens with filters you left** (my reading of "filtered as you left
  it"). It goes when you apply or clear in that visit. Its Clear is described by the line, since the
  form's own Clear is beside it.
- **Tasks' sort is kept with its filters** (my choice): you apply them together. It filters nothing, so on
  its own it brings no line.
- **A link's filters replace yours** (my reading of "counts as applying them"). Needs you's count is of
  every blocked ticket; merged with your other filters, the list could show fewer than it said.
- **`?open=` leaves your filters alone, Experiments included** (found while building). The Explorer's
  detail needs the experiment in its list, so one your remembered phase hides is looked up among every
  phase's. Tasks and Research Memory already read an opened item by its id.
- **Each list waits for your filters**, saying it's loading, so it never lists unfiltered first or shows
  its empty state meanwhile. A test holds your layout's read back 1.5 s and watches every request and
  every empty state.
- **A save made before the first read had answered could be lost in this window** (found at review,
  before building, and confirmed by a test).
  - A link's filters are saved as the page opens. That first read could be answered before MROS had them,
    and Tasks reopened by the rail within 5 s brought the old filters back.
  - Reading again once the save landed wasn't enough: react-query neither cancels nor repeats a first
    read that's still under way.
  - Each read of your layout is now overlaid with every save it may have missed: those not yet answered
    when it was sent, and those sent since, in the order made (`ui/src/api.ts`). A save answered before a
    read was sent is in that read, so another window's later change still shows.
  - A unit test pins each case with a stand-in for MROS that answers when told.
- **If your layout can't be read,** each list loads unfiltered (batch 2's "read once" signal).
- **The ledger's columns:** the table only reports the columns you choose, and the ledger saves them, so
  the shared table needs no layout of its own and the component gallery is unchanged.
- **Tests that filter put it back.** The suite shares one MROS, and filters are now kept, so the ten
  test files that apply filters reset them after each test, with no change to what they check. Two of
  them (Journey 3 by keyboard, and the Task Explorer by keyboard) were found by the full suite, after
  a search for the others missed them. Batch 3's file first checks that no filter was left in force.
- **Going back before a view has shown is the same visit.** On a first visit a view's code loads first,
  and until it shows, React keeps the view you left mounted. Return before then, and it's the view you
  left, so no line. The tests wait for the other view to show, as a visit would.
- **The restart check** starts its own MROS on its own temporary data, as the suite's is started (file
  secrets, a free port), sets every preference, stops it, starts it on the same data, and finds them all
  in MROS and on the page. It stops its MROS in a `finally`.

## 10. U1.6, done (2026-11-08)
Batch 1 approved by you, batches 2 and 3 in advance ("approve all batches and the rest of u
automatically"). Commits: batch 1 ff7e08f, batch 2 837265f, batch 3 in the commit with this record. No server change: the diff
of `src/` and `workers/` since I1's deploy (a6622f1) is empty.

**The plan's deliverables (`docs/U1-PLAN.md` § U1.6), each kept on the server:**
| Preference | Where you set it | Kept as | Batch |
| --- | --- | --- | --- |
| Theme | Settings › Appearance | `theme`, your settings (since U1.1) | — |
| Density | Settings › Appearance | `density`, your settings | 1 |
| Text size, 90–130% | Settings › Appearance | `textScale`, your settings | 1 |
| Reduced motion, on top of the system's | Settings › Appearance | `reduceMotion`, your settings | 1 |
| The rail's pins and order | Settings › Appearance › Rail, and each rail entry | `railPinned`, `railOrder`, your layout | 2 |
| Filters per view | each explorer's filters | `filters:<view>`, your layout | 3 |
| Table columns | the ledger's column chooser | `columns:recent-calls`, your layout | 3 |
| The inspector's position | Settings › Appearance | `inspectorPosition`, `inspectorHeight`, your layout | 2 |

- **Settings** is in Appearance, Agents, Research and Storage, with U1.5's About last (batch 1).
- **Colored markdown** was removed at your choice (R4), in U1.4.

**The plan's verification (and the test matrix's U1-P1):**
- **Preferences survive a restart:** a test starts its own MROS on its own temporary data, sets every
  preference above, stops it, starts it on the same data, and finds each one in MROS and on the page
  (batch 3).
- **130% breaks no layout:** the layout check runs over every page and opened state of the reference
  run at 90%, 100% and 130%, compact and comfortable at 130%. It checks that nothing scrolls sideways
  (data tables excepted, your call of 2026-11-08), nothing is cut, no ellipsis is squeezed under three
  characters, no fixed-height row overflows, and the page itself never scrolls. On U1.6's final code it finds nothing. Each batch's
  own surfaces are checked the same way at 100% and 130%, with axe in both themes.
- **Reduced motion removes every transition:** the motion check runs over every page with the switch on,
  and with the system's setting on and the switch off; the spinner, a tooltip and a live terminal are
  each made to move (batch 1). On U1.6's final code nothing moves.

**Done when "each preference applies everywhere and persists":**
- Density and text size apply to every fixed-height row and the page's text; reduced motion to every
  page; the rail's order to ⌘1–5; the inspector's position to all three explorers that have one; the
  filters to all four explorers; the columns to the one table with a chooser.
- Each persists in a fresh window with browser storage emptied, so MROS is the source; a stale browser
  copy loses to it without a flicker; and each survives a restart.

**Every mutant killed on each batch's final code:** batch 1, 39; batch 2, 36; batch 3, 43.

**For you to decide, outside U1:** the server's fix for two saves at once (§8), with the research list's,
after U1's gate. Nothing in U1.6 needs it: each window sends its saves one at a time.
