# U2.3: Tasks' inspector, its rules

Written before its code, under `docs/U2-PLAN.md` (79eaa65): presentation only, no server change, no new
package, nothing removed. You asked for the rest of U2 to go ahead on its own (2026-11-09, "you dont need my
approval for anything"), so this batch proceeds and its review page comes when it's done. Your app isn't
rebuilt while you're away: a rebuild only takes effect when it restarts, which can't be checked without you.

## 1. The remaining stages, as grouped here
`docs/U2-PLAN.md` spreads seven pages over U2.3 to U2.6, longest first, without saying which goes where:
- **U2.3:** Tasks' inspector.
- **U2.4:** Providers & Spending.
- **U2.5:** the Agent Control Center, and Activity with its timeline of when things happened.
- **U2.6:** Research, its plan's workflow as a diagram; Experiments, their runs as charts; Settings.
- **U2.7:** consistency across every page. **U2.8:** the gate, its automated parts; its read-only check on your
  app and the gate itself wait for you.

## 2. What your store holds (read 2026-11-09, read-only, counts and lengths only)
- **Your R3 objective's root ticket:** 3 rows of status history (reasons up to 41 characters); 22 tickets in
  its family; 15 effects; 1 report; 1 turn; 200 events; a mandate of 38,113 characters; its ticket record
  4,576; its continuation 3,472.
- **A blocked ticket:** 9 in its family, 2 effects, 25 events, a mandate of 2,547 characters.

Today the inspector shows all 14 of its sections open, ten of them raw records as JSON boxes: 7.5 screens and
1,961 words with a ticket open, on test data.

## 3. The inspector, in three levels
1. **The summary, as today:** the title; the status line (its state, its cause, whose words the cause is); who
   made it; the facts line.
2. **The details, in view:**
   - "Why: its status, row by row", first;
   - "Reports";
   - "Effects": the first 5, the rest under "All N effects";
   - "Its family": the first 8 rows of its tree, the rest under "All N in its family".
3. **The technical record, each closed, its summary line saying what it holds:** "The ticket" (its fields),
   "Its turns", "What it waits for", "Triggers", "Its mandate", "Extensions you approved", "Its
   continuation", "Its harness", "Its events", "Its workspace".
   - A list says its count ("Its events · 200"); a record says "present"; an empty one says "none".
   - Inside, each section as today, every field the detail returns.

## 4. Checks
- **The inspector's first screen,** at your volume (the detail answered in flight, shaped as your R3 root's: a
  mock, labelled), in its column at 1280 × 800 at 100% and 1000 × 800 at 90%: the title, the status line, who
  made it and the "Why" rows, with no scroll; every record section closed.
- **Every field the detail returns is shown (I1-K1):** with each disclosure open, every section and every field
  of the ticket record is visible, not only present.
- **Nothing lost:** the inspector's text, read with every disclosure open, holds every line it held (a reference
  state with them all open).
- **Its length,** paired with that: the inspector's height at your volume, before and after.
- **The tests** that read the inspector open what they read, none weakened; axe and the focus walk run with
  the disclosures open; mutants, one per rule; a review page, before and after at your settings.

## 5. As built
- **As the rules say, with one addition:** the details' order is why, reports, effects, its family; the record
  keeps the order the sections always had (the ticket first).
- **"Every field the detail returns is shown" (I1-K1) is stronger now:** its test opens each of the record's
  disclosures and requires every section and every field of the ticket record to be visible, not only present.
- **Two hooks for the tests,** no change on screen: the status line and the creator line carry `data-status-line`
  and `data-creator`.
- **The first screen holds at your volume** in both windows, in the inspector's column: the title, the status
  line, who made it and the three rows of why, with no scroll, every record section closed.
