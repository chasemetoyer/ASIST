# U2.5: the Agent Control Center, and Activity with its timeline, their rules

Written before its code, under `docs/U2-PLAN.md` (79eaa65): presentation only, no server change, no new
package, nothing removed. It goes ahead on its own, as you asked (2026-11-09), and its review page comes when
it's done. Your app isn't rebuilt while you're away.

## 1. What your store holds (read 2026-11-09, read-only, counts and lengths only)
- **9 agent profiles, all set up.** None has a ticket running or queued; one has the 2 blocked tickets.
- **20 objectives:** 16 done, 2 cancelled, 1 failed, 1 blocked. The longest objective's text is 3,326
  characters in 4 paragraphs, and its family is 22 tickets.
- **15 skills in the catalog,** each drawn with its description in the Tasks section, above the objectives.
- **The event log:** 6,292 events over 6 days, 4,431 of them on 2026-11-06; 9 restarts. The newest 200, the
  list's first page, span 51 hours.

Today the Control Center draws its runtimes table first, then the profiles, then the Tasks section with the
sign-in and skill catalog cards (the 15 skills in full) above the 20 objectives, all in view. Activity has no
picture of when things happened: a list, 200 rows a page.

## 2. The Agent Control Center, in order
1. **The title and one line of state:** the agents (how many are set up; working, blocked, waiting, idle, in
   the Overview's words), the objectives not ended and their states, how many have ended, and the engine's
   slots.
2. **Research agent profiles:**
   - each card says its status after its name: a mark and a word (working, blocked, waiting, idle, from the
     tickets naming it, as the Overview's), with its tickets' counts; then its purpose and harness, as today;
   - the explanation's first sentence in view, the rest under "More about agent profiles".
3. **Tasks:**
   - the explanation's first sentence in view, the rest under "More about tasks";
   - the engine's line, the notices and "New objective", as today;
   - **the objectives:** those not ended in view; the ended ones (done, failed, cancelled, dropped, not
     approved) under "Ended: N objectives", a disclosure whose summary says how they ended.
4. **Active runs,** as today.
5. **Set-up, moved to the end:** "Execution runtimes" (the table, as today); the sign-ins card; the skill
   catalog card, its first line as today, its skills under "Its N skills", a disclosure.
6. **A ticket open:**
   - the objective's first sentence in view, the rest under "The objective, in full";
   - its family's first 8 rows, the rest under "All N in its family";
   - the rest as today.

## 3. Activity, in order
1. **The title and one line of state:** what the chart and the list hold, in words: how many events, from
   when to when, how many in each lane, how many need you, how many restarts.
2. **The filters,** and "Since you were away", as today.
3. **"When things happened": a timeline of the events the list holds.**
   - Two lanes on one time axis, named at their left: MROS's record, and Reported (the list's lanes).
   - Each bar is one time bin's events in its lane, all to one scale, its unit stated ("events per hour").
   - Restarts are marked across both lanes, and events that need you above them; a legend names both marks.
   - Clicking a bin's column shows its events in the list: its edges become the Since and Until filters,
     applied as your own filters are.
   - **Its table equivalent** is under "The chart as a table": each bin with events, its counts, and a button
     that shows them, so the keyboard reaches every bin.
   - **"Chart 200 older events"** loads the list's next page, when there is one; the chart never reads
     anything the list doesn't.
4. **The list,** as today.

## 4. Checks
- **The first screen at your volume,** at 1280 × 800 at 100% and 1000 × 800 at 90%, with no scroll (the reads
  answered in flight: a mock, labelled):
  - the Control Center: the title, the line of state, and every profile's status word;
  - Activity: the title, the line of state, the chart with both lanes and its time axis, and the list's first
    rows.
- **The chart counts what the list holds:** its bins add up to the rows loaded, lane by lane.
- **The chart's link:** a bin clicked, or its table button pressed, sets Since and Until to its edges, and the
  list then holds exactly that bin's events.
- **Nothing lost:** each page's text, read with every disclosure open, holds every line it held (reference
  states with them all open).
- **The tests** that read these pages open what they read, none weakened; axe and the focus walk with the
  disclosures open; mutants, one per rule; a review page.

## 5. As built
- **A summary of the agents' statuses above the profile cards,** as the Overview's: each one at work, blocked or
  waiting on a line of its own, with its mark, its word and its tickets; the idle ones named together after
  "Idle:". Each card still says its own status after its name. At your volume, nine cards put the last ones'
  status below the first screen in both windows (measured on the cards alone: to 827 px at 1280 × 800, to 962 px
  at 1000 × 800 at 90%), so the first-screen check reads every profile's status word in the summary, its own or
  its group's, as the Overview's five-second test reads it (U2.1, approved by you).
- **The cards' content starts at their top,** so the cards in a row line up (it was centred in each card).
- **One line reworded, its meaning kept:** the runtimes table's note says MROS's engine is "(Tasks, above)", since
  the table moved below Tasks.
- **The objective's rest** is under "The rest of the objective" (the rules said "The objective, in full"): the
  disclosure holds the rest, its first sentence staying in view.
- **The timeline's button** says "Load 200 older events" (the rules said "Chart 200 older events"): it loads the
  list's next page, which the chart then draws.
- **Activity's section scrolls** when what's above the list (the filters, the away box, the timeline) is taller
  than the room it has: in a short window, with the dock open, or at a large text size. The focus walk found it:
  with a run log open in the dock, the timeline's table summary sat below the page's clipped edge, where nothing
  could reach it. (A first fix also kept the list at least 16rem tall; it broke the bottom inspector's rule that
  the list keeps three rows, so it was taken out.)
- **The timeline is compact** (lanes 30 px tall, "Load 200 older events" a link): about 130 px above the list.
- **Activity's bottom inspector needs a taller window now:** it goes under the list only while the list's box keeps
  400 px (the inspector's 200 and the list's). Measured with the away box shown, the list's box keeps 401 px in a
  1000 px window at 100% (1 px to spare, so a longer away box puts the inspector on the right, as the rule says
  for a window too short for both), 601 px at 1200 px, and 521 px at 1300 px at 130%. U1.6's test of the bottom
  inspector checks Activity's at 1200 px (100%) and 1500 px (130%, comfortable), since the suite's away box
  lists every restart; Tasks' and Research Memory's stay at 1000 and 1300.
- **How the checks ran:** the full chain ran three times. The first two were stopped on U1.6's bottom-inspector
  test (the two fixes above). Stopping the second, during its mutants, left one mutant in the source (a bin's
  Until at its start); U2.5's own link test caught it in the next smoke run, it was put back, and the mutant
  scripts now put a file back when stopped. The third run is the record.
- **Two late fixes, after the chain's fourth run,** each found by the reference run:
  - the timeline's table buttons are named "Show them: the events from … to …" (axe's rule that a control's name
    holds its visible words found "Show the events from …");
  - the table takes the figure's full width, and "Load 200 older events" sits at the end of the chart's caption
    (the layout check found the open table scrolling sideways in a 227 px column beside the link).
  After them, the specs that read Activity, the focus walk, every reference pass (images, layout, motion, axe)
  and the review shots ran again. The full e2e and the mutants are the fourth run's, on the code before them.
  The layout pass has its own 10-minute limit now, as the axe pass has 20.
- **U2.2's split explanation is one shared component** (`ui/src/components/Explained.tsx`), used by Harness
  Evolution as before and by the Control Center.

## 6. Your app's away box: a fix, written before its code (2026-11-09, at your word: "Yes, fix it")
**Why.** On your app after its rebuild, §4's first-screen check for Activity fails in all three windows
(`docs/U2-8-GATE.md` §4). "Since you were away" gives each start of the app a line of its own: nine since Nov 7,
293 px at 90% and 326 px at 100%. With the timeline under it, the list's first rows fall below the first screen.
The check's test had no away box, since the test MROS's first visit counts everything as seen.

**The rule, presentation only:**
1. **The app's starts take one line in the box, however many there are.**
   - One start: its line as today, with its time.
   - Two or more: one line, closed, that opens to each start's line as today, in their order. All with nothing
     to recover: "MROS started 9 times, with nothing to recover; the last 11/9/2026, 6:36:55 PM." Some
     recovering work: "MROS started 9 times: 2 recovering work, 7 with nothing to recover; the last …". All
     recovering work: "MROS started 3 times, recovering work each time; the last …".
   - A start recovered work when its own line names something recovered: the same counts, read the same way.
   - The line itself opens the rest, so the starts take one line, not two. At 1280 × 800 at 100% the list's first
     row must start by 668 px; with two lines it would start at 671.
2. **"1 event", not "1 events".**
3. **Nothing else changes:** the box's first line, its line of kinds and "Mark as seen", and everything around it.

**Checks:**
- **§4's first-screen check for Activity, with the away box shaped as yours** (26 events since you last marked
  them seen: 9 starts with nothing to recover, 15 settings changes, 2 effects delivered; a mock, labelled), at
  1280 × 800 at 100% and 1000 × 800 at 90%. Run first on 9b846d6's code, where it must fail.
- **The box:** the starts' one line, closed, holding each start's line as before; a start that recovered work
  counted as such; one start's line as today; "1 event". Nothing lost: with the line opened, the box holds every
  line it held.
- **Mutants,** one per rule: the starts' lines back in view; their count; the recovery rule; the plural.
- **Your decision 2** (Activity's bottom inspector, §5): measured with the largest box this rule allows (500 or
  more events, some needing you, starts recovering work and not, six kinds), in a 1000 px window at 100% and a
  1300 px window at 130% comfortable. If the list keeps its 400 px in both, U1.6's test checks Activity at 1000
  and 1300 px again, as before U2.5, and the decision isn't needed (yours to confirm). If not, the test stays as
  it is, and so does the decision.
- **The rest, as in each batch:** typecheck, the unit tests, components, WebKit end to end, the reference runs; a
  review page; then a rebuild at your OK, after a backup, and §4's checks on your app again.

**As built (2026-11-09):**
- **As the rule says:** the starts' one line is the disclosure's own line, each start's line inside it as before, in
  their order; one start keeps its line; one event is "1 event". A start's recovery is one function, used by its
  line and by the count, so the two can't disagree (`startRecovery`, `ui/src/views/timeline.ts`).
- **Measured on the throwaway MROS,** with your away box's shape and with the largest box this rule allows (500 or
  more events, 100 needing you, 200 starts recovering work and not, six kinds): your box's shape takes 134 px at
  1280 × 800 at 100% and 121 px at 1000 × 800 at 90% (326 and 293 px on your app before); the largest takes 150 and
  153 px, the list's first three rows still whole in both windows.
- **Decision 2 stays yours, as registered above.** In a 1000 px window at 100%, the list keeps 352 px with your
  box's shape and 336 px with the largest, short of the 400 px a bottom inspector needs, so it opens on the right.
  In a 1300 px window at 130% comfortable, it keeps 458 px with your box's shape (the inspector under the list, the
  list keeping three rows) and 411 px with the largest, short of the 419 px needed there (three rows of 73 px and
  the inspector's 200). U1.6's test stays at 1200 and 1500 px for Activity, as §5 left it.
- **Your decision 2 (2026-11-09): "Keep it."** Activity's bottom inspector keeps needing a taller window while the
  timeline and the away box are both showing, and U1.6's test keeps checking it at 1200 and 1500 px. Your
  inspector opens on the right (the default), so this changes nothing you see.
- **Tests changed, none weakened:** U2.5's two first-screen tests for Activity hold your away box's shape above the
  timeline: run first on 9b846d6's code, both failed with no whole row of the list in either window, as your app
  did, and both pass with the fix. Two new end-to-end tests for the box (the first with axe on the opened box in
  both themes), and three new unit tests. The inventory's AT-13 and AT-14 say what changed.
- **Not changed:** a start's line names five of the counts its record holds (runs re-queued or adopted, turns
  adopted or finished, effects MROS can't check). The others (effects redelivered, messages interrupted, grants and
  runs finished) have never been named, so a start with only those reads "with nothing to recover". That's as before
  and outside this fix; every start on your store has all its counts at zero.
- **The checks, cut short at your word** ("rebuild", 2026-11-09, as your computer might shut down): typecheck; 209
  unit tests; 115 components; 205 WebKit end to end; the mutants, 7 of 7 killed, the source identical after. The
  chain was stopped before the reference runs (images, layout, reduced motion, axe), though no reference state
  shows the away box, and before the review shots. **Run after the rebuild** (19:31, on b71b71b, the same code plus
  the axe test): U2.5's spec with axe on the opened box in both themes, 10 pass; the reference images against the
  gate's run, 58 identical, 8 differing only in a time's AM for PM (the gate's run was in the morning), 38 in
  run-specific values, none missing; nothing lost across U2 (5,939 lines, as at the gate); layout, reduced motion and
  axe pass; the review shots.
