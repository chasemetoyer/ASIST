# U2.1: the Overview, its rules

Written before its code, under `docs/U2-PLAN.md` (79eaa65): presentation only, no server change, no new
package, nothing removed. You approve this batch's images yourself.

## 1. The page
- **Its route is `/overview`, and it's the start page.**
  - At launch the app opens there.
  - At its top, a link goes back to where you were: U1.3's resume, as a link. Your last location is never
    the Overview itself, which isn't saved as one.
  - With no last location, there's no link.
- **The rail:** "Overview" is its own entry at the top, above Pinned and the groups.
  - It belongs to no group, so ⌘1–5 still focus the five groups, as before.
  - The palette lists it, and its breadcrumb is "Overview" alone.
- **The layout:** full width, its grid capped near 1,100 px. Its part of the code is loaded when it's
  opened, as the other pages' are.
- **Its order, your decision:**
  1. the state line;
  2. Research, with Needs you beside it;
  3. Agents, and Latest results;
  4. Spending;
  5. below the first screen: your decisions, the full approval cards, and the links that were "At a
     glance"'s.

## 2. Each part, from existing reads only
- **The state line:** one sentence in words, built from the parts below. For example: "Nothing is running.
  Your research objective is stopped at evidence repair and waits on you; 2 tickets are blocked.
  $58.14 metered."
  - Each figure keeps its label: "metered".
  - "Nothing is running" only when no ticket is running and no slot is working.
- **Research:** each research objective not ended, from the research list and each one's own view.
  - Its title, and its state in words, as the Research pane's line gives it.
  - **The workflow strip:** its plan's stages, from `TechDiagram` (U1.2's component, adopted here), each
    done, current or to come.
    - The order is the UI's own list of stage words (`ui/src/research.ts`). A unit test checks it against the
      server's stage lists, read from `src/`, so the two can't drift.
    - An R3 objective shows R2's stages as one finished group, then R3's.
    - A conditional stage shows only once its plan has taken it.
  - **Its records,** each count with its label: claims; verified by MROS's check; each standing, in the
    Research view's words (a claim the judge held says why: overstated, not supported by its passage, …);
    reviews.
  - A link to its panel.
  - **With none,** it says so: "No research objective is active."
- **Needs you:** U1's `needsYou()` items, plus two:
  - **A continued (R3) plan that stopped.**
    - Today the list reports a continued plan as "continued" even when it has stopped, so "Needs you" never
      showed your R3 objective, stopped at evidence repair.
    - The Overview reads the objective's own view, says where it stopped, and links to its panel.
  - **A continuation ending within 14 days:** "Its continuation ends in N days: ask to renew", linked to its
    panel, where the renewal is.
- **Agents:** each set-up profile.
  - **Its status mark and word, from the tickets naming it:**
    - running: working;
    - queued: waiting;
    - blocked: blocked;
    - none: idle.

    Reads: the running, queued and blocked tickets (`/api/tickets?all=1&status=…`).
  - **Its active version's name.**
  - **The engine's line:** slots working, queued and waiting.
  - **A second line only from these reads.** The mockup's "last turn 2 days ago" isn't promised.
- **Latest results:** the 5 newest events of these result kinds, from the event log:
  - claims recorded with their check's status;
  - turns held;
  - runs finished;
  - sweeps' results;
  - harness versions created, evaluated or adopted;
  - TaskBench and refinement outcomes;
  - judge calibrations.

  Each in words with its source (MROS's record, or an agent's report), its time, and a link to Activity
  filtered to it. Nothing beyond the server's own outcome words is claimed (U1-B1).
- **Spending:** the metered total, then each card against its ceiling as a bar.
  - Each bar carries its words ("$29.07 metered of $80.00") and a text equivalent.
  - **A disclosure holds every line "At a glance" showed:**
    - at reservation;
    - the providers' own figure;
    - reported by runtimes;
    - Modal's estimate;
    - unattributed;
    - "By card": the 6 most spent, and a note saying so when there are more, as "At a glance" had;
    - Refresh.

## 3. What moves from the Agent Control Center's "At a glance"
Every block moves to the Overview, and none is lost:

| Block | On the Overview |
| --- | --- |
| Needs you | Needs you, its items unchanged, plus the two above |
| Spend | Spending; its six lines and "By card" in the disclosure, each `data-spend` and `data-card` kept |
| The engine | the Agents block's engine line |
| Profiles | the Agents block, one row each |
| Information (Open the activity, Open the tasks) | its links, below the first screen |
| Requires your authorization | the same heading, below the first screen: the same approval cards, Approve and Deny gated by your presence, its explanation, its caps |

The Agent Control Center keeps a line pointing to the Overview. Its inventory rows are ticked as moved,
with where to.

## 4. Checks
- **The five-second test** (`ui/e2e/overview.spec.ts`), registered in U2's plan.
  - **Where:** at launch, at `/`, it lands on the Overview with no scroll:
    - in a window of 1280 × 800 at 100%, light and dark;
    - in a window of 1000 × 800 at 90%.
  - **What must sit within the first screen:** each active objective's title, stage and state; each set-up
    profile's mark and word; every needs-you item; 5 latest results; the metered total and each card's
    bar.
  - **Its data:** your store's idle shape. A continued plan stopped at evidence repair, its continuation
    ending in 12 days, comes from an intercepted list and view, labelled as mocks. The tickets and
    profiles are real.
- **Nothing lost:**
  - every moved block's text and controls are found on the Overview, its disclosures open;
  - the tests that read "At a glance" move to the Overview, none weakened.
- **The suites, axe and the focus walk,** including the Overview with its disclosure open. The first load
  stays under 600 kB.
- **Mutants:** one per new rule, including the two new needs-you items, the start page and the stage order
  check.
- **Your approval:**
  - the Overview's images;
  - the Agent Control Center's;
  - the rail and palette baselines, which change.

  Before and after, at your settings.
- **After a rebuild, at your OK:** the five-second test, read-only on your app, writes blocked.

## 5. As built: where it differs from the rules above, and why
Corrected above, each with its reason:
- **The state line's example** said "$58.14 metered this month". `/api/spend`'s total covers every call in the
  ledger, not a month, so the line says "$58.14 metered." and nothing more.
- **An objective's records:** the rules said "held by the claim judge". No record carries a "held" count; each
  claim carries its standing, which says why when the judge held it. So the line gives each standing in the
  Research view's words ("1 overstated, 1 requires review"), then the reviews when there are any.
- **Spending's disclosure** shows "By card" as "At a glance" did: the 6 most spent, and a note saying so when
  there are more. The rules' "all cards past the 6 shown" was wrong.
- **Your decisions** keep their heading, "Requires your authorization".

Added, to meet the rules:
- **Each latest result links to Activity filtered to its kind.** Activity had no such link, so it now reads
  `?kinds=` as Tasks reads `?status=`: a link's filters are applied in place of yours and saved (U1.6).
- **The rail's entries are 28 px tall, not 32.** The Overview's entry took 40 px, and the rail ran 32 px past
  an 800 px window, which U1.3's test forbids (Workspace keeps at least 208 px; nothing scrolls at 800 px).
  Spacing alone (gaps, paddings) would have filled the window exactly, with no room to spare, so each entry
  gives 4 px. The projects' and chats' rows are
  unchanged.
- **The Research pane's renewal line** said to approve "on At a glance". It now says "on the Overview or on
  Providers & Spending".

Found in review, and fixed:
- **"Ask to renew" in Needs you** now follows the Research view's own rule: only while the continued plan is
  stopped (the only time the server takes a renewal, even after the continuation ends), within 14 days of its
  end, and not while a renewal card for it already waits. Needs you lists that card instead.
- **An objective not started** was left off the Overview, though the rules say every objective not ended. It's
  listed now, worded "Not started." as the Research pane words it.
- **Each part's name** is its heading's words alone ("Spending"); its link to its page sits beside the heading.
  A screen reader had named the region "Spending Providers & Spending ›".
- **The workflow strip's labels** collided: the current stage's ran into the next one's ("ImplementationPilot"),
  the others were cut to a few letters ("Evi…"), squeezed under three characters at 130% (the layout check),
  and the current one's state hue failed contrast for "waiting" (axe). Now each label spans two slots, never
  touching the next on its row (labels alternate rows); the current stage's spans four, bold in the text color,
  its glyph carrying the hue (Design A: hues are marks), and the labels it would touch are hidden. Every name
  stays in the strip's text for screen readers. R2's group node is labelled "R2".
- **Below the first screen,** "Information" keeps its own height beside the approval cards.

At your store's volume (for you to approve):
- **Your store, read 2026-11-08, read-only, counts only:** nine profiles set up, the test agent among them; two
  blocked tickets, none running or queued; two open stagnation proposals, on two profiles; no pending card; 62
  cards with a ceiling; version names up to 108 characters; objective titles up to 51.
- **The first build failed the five-second test at that volume.** Spending's bars fell 132 px below the first
  screen at 1280 × 800 and 100%, and 96 px below it at 1000 × 800 and 90%. Needs you's five items wrapped to four
  lines in its narrow column, and the nine agents took two lines each. The test wasn't loosened; the layout
  changed:
  - Research and Needs you share the row 7 to 5 (it was 8 to 4), so Needs you's items wrap less.
  - **Agents:** each one at work, blocked or waiting has a line of its own, with its mark, its word and its
    tickets. The idle ones are named together after "Idle:", the word for each of them (Design A gives idle no
    mark). Each one's runtime and version moved into the part's disclosure, "Each one's runtime and version".
  - **Latest results:** one line each, its words then whose word it is and when.
  - **Spending:** its metered total on the heading's line.
- **The margins now:** the bars end 76 px above the first screen's edge at 1280 × 800 and 100%, and 19 px above
  it at 1000 × 800 and 90%.
- **The five-second test now also runs at your store's volume** (three windows, the reads answered in flight:
  mocks, labelled), beside your store's idle shape.
- **The registered wording changes:** "each set-up agent profile, with a status word and mark" (`docs/U2-PLAN.md`)
  is met as "its word, its own or its group's, and its mark where its state has one". An idle profile has no
  mark (Design A), and its word is its group's. The review page asks you to approve this, and the rail's 28 px
  entries.

## 6. Approved
You approved this batch's images by hand on 2026-11-09 ("Approve them"), from the review page with before and
after at your settings and at your store's volume:
- the Overview as the start page, its first screen and what's below it;
- the Agent Control Center without "At a glance", and its line pointing to the Overview;
- the rail: the Overview's entry first, and each entry 28 px tall;
- the five-second test's agents measure, met as each profile's word, its own or its group's, and its mark where
  its state has one;
- the rail's and the palette's component baselines, both themes;
- the reference images: `docs/u2-gate/u21-approved-images.txt`, what later batches compare against.

**The checks behind it, on the final code:** 171 unit tests; 115 component tests with the new baselines; 175
WebKit tests; 25 mutants killed, each after its checks passed with none applied; the reference runs (images,
layout, reduced motion, axe at 100% and 130%), all passing. Nothing lost by text, but four headings reworded
("At a glance", "Spend", "Profiles", "The engine").

**Not checked:** VoiceOver, and your own app, which isn't rebuilt. A rebuild needs your OK and a backup first;
then the five-second test runs read-only on your app, writes blocked.

## 7. Your app: rebuilt, and the five-second test there
**Rebuilt on 2026-11-09 at your word ("Rebuild now"),** in the order used for U1's gate:
1. **Nothing running,** read-only, at 01:54 EST: R3 stopped at step 30 (r3-repair); no ticket running or
   queued; no card pending. The app wasn't running.
2. **Fingerprints of your store, before:** 3,099 rows in 42 signed tables, 6,290 events, 33 backup files.
3. **Your store, backed up:** `backups/mros-before-u2.db`, integrity ok, 12,500,992 bytes, sha256
   `d2dc4074bc51c00a…`, its 3,099 signed rows all there.
4. **The app as it was kept:** `dist/MROS-after-u1.app`, its signature valid. The older copies are untouched.
5. **The rebuild:** `dist/MROS.app` from f4f960e (U2.1 and U2.2), its signature valid; their new words are in
   it and not in the kept one. First load 516.9 kB.
6. **You opened it,** near 02:00 EST.
7. **Fingerprints after:** none of the 3,099 signed rows changed, went missing or was added; one new event,
   the app's start; no backup file changed, and the new backup's three files were added.

**The five-second test on your app,** read-only, every write blocked (none was tried), at your settings (light,
compact, 90%):
- **1280 × 800: passes.** Your one objective with its stage and state, the nine agents (the test agent blocked
  with its two tickets, the eight others idle), the five things that need you, the five latest results and the
  three cards' bars, all in the first screen; the strip's labels clean.
- **1000 × 800: failed.** Spending's total sat at 810–828 px and its bars at 835–878 px, below the screen's
  800. The cause: your objective's line gave the stop's whole diagnosis, each of the five held claims with why
  and what you can do, eight lines at that width. The test data's diagnosis had been one short phrase, so the
  automated test passed where your app didn't.
- **The fix:** the line now says what the judge held ("R3, evidence repair: stopped. MROS's claim judge held 5
  of its claims."), the whole diagnosis one step away under "Why, in full". The tests' diagnosis is now shaped
  as yours; they check the line and the disclosure, and a mutant putting the whole diagnosis back in view is
  killed. Your app gets the fix at its next rebuild, at your OK and after a backup.

**Rebuilt again on 2026-11-09 at your word ("Rebuild again"),** to bring the fix (b6b59dc) to your app:
1. **Nothing running,** read-only, at 02:28 EST: as before. **Fingerprints before:** 3,099 signed rows, 6,291
   events, 36 backup files.
2. **Your store, backed up:** `backups/mros-before-u2-fix.db`, integrity ok, 12,500,992 bytes, sha256
   `9c26be97b593f5c9…`, its 3,099 signed rows all there.
3. **The app as it was kept:** `dist/MROS-u2.app` (f4f960e), its signature valid.
4. **The rebuild:** `dist/MROS.app` from b6b59dc, its signature valid, the fix's words in it and not in the kept
   one. You quit it and opened it again at 02:31 EST.
5. **Fingerprints after:** none of the 3,099 signed rows changed, went missing or was added; one new event, the
   app's start; no backup file changed, and the new backup's three files were added.

**The five-second test on your app again,** read-only, every write blocked (none was tried), at your settings:
**it passes in both windows,** 1280 × 800 and 1000 × 800 at 90%. Your one objective (its line now "R3, evidence
repair: stopped. MROS's claim judge held 5 of its claims.", the rest under "Why, in full"), the nine agents,
the five things that need you, the five latest results and the three cards' bars are all in the first screen,
the strip's labels clean.
