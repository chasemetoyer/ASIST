# U2.2: Harness Evolution, its rules

Written before its code, under `docs/U2-PLAN.md` (79eaa65): presentation only, no server change, no new
package, nothing removed. By your decision ("First by hand, then auto") this batch proceeds without your
approval by hand, and its review page comes when it's done. Rebuilding your app stays at your OK, after a
backup.

## 1. What your store holds (read 2026-11-09, read-only, counts only)
- 30 harness versions from one root, three generations deep; one version has 14 versions made from it.
- 9 are adopted now, one per profile; 14 have been adopted at some time; 7 are evaluated (19 evaluations);
  12 are neither adopted nor evaluated.
- 5 refinement runs, at most 6 versions each. Version names run to 108 characters.

Today the page opens on its infrastructure check (the Colima worker and the demo); the versions begin
several screens down (6.0 screens and 1,471 words in all on test data; 7.2 and 1,818 with a version open).

## 2. The page, in order
1. **The title and one line of state:** how many versions, in the server's status words (draft, evaluated,
   rejected); how many profiles run one now; how many cards on this page wait for your decision. The
   standing notice follows it, whole: no version is claimed better beyond the server's outcome words (U1-B1).
2. **The lineage graph, first.**
   - **Each version a node:** its status word and mark, as the list gives them; its name, cut to fit, the
     whole name in the list and in its detail; its newest held-out result in the server's words and figures,
     as the list's line gives it ("held out +1.2 vs base (n = 12)", or TaskBench's counts); and "adopted by
     {profile}" for each profile running it now.
   - **The layout:** left to right, one generation a column, each version beside the one it was made from,
     with an arrow from it. No force layout: the positions come from the lineage alone.
   - **Folding:** a version neither adopted (ever) nor evaluated folds into one "+N drafts" node under the
     version it was made from. An adopted or evaluated version never folds, nor does any version on the way
     to one. The list below names every version, folded ones included.
   - **A legend:** the status marks, the arrow's meaning ("made from"), the units (points, n).
   - **Its words:** the versions list, right below it, is its table: each row opens the version's detail, as
     today. A click on a node opens the same detail; the keyboard's path is the list.
   - **Built on** GraphFrame (React Flow), with a left-to-right lineage added to it. It neither zooms nor
     pans, so the page scrolls over it. It loads with the page, never in the first load (600 kB).
3. **The versions list and a version's detail,** as today.
4. **Then the requests:** improvement requests (the form, the estimate, what a run needs before it can
   start, earlier refinement runs).
5. **Then the measurements:** the measured rollout, then the judge-poisoning canary.
6. **Behind disclosures, each saying its state on its summary line:**
   - **"The deterministic pipeline check":** the worker's state and the newest demo run's on the summary
     line; the worker's controls, the demo, its runs and their results inside.
   - **"How harness improvement works":** the workflow's nine steps and the four integrity rules.
   - **Each section's explanation keeps its first sentence in view;** the rest, when there is more, is in a
     disclosure right under it ("More about …").

## 3. What moves, and where
| Today | After U2.2 |
| --- | --- |
| Page header and notice | the title, its line of state, then the notice whole |
| Deterministic pipeline check, its run cards and results | its disclosure, last on the page |
| Measured rollout, the canary | after the requests |
| Improvement requests | after the versions |
| Harness versions | first, the lineage graph above the list |
| Workflow, integrity rules | "How harness improvement works" |

Every row of the inventory's HE section stays on the page, in view or behind a disclosure the keyboard
opens; each one moved is ticked with where to (`docs/U1-INVENTORY.md`).

## 4. Checks
- **The first screen, at your store's volume** (30 versions, the read answered in flight: a mock, labelled),
  in a window of 1280 × 800 at 100% (light and dark) and of 1000 × 800 at 90%: the title, the line of state
  and the graph's top, with no scroll; every version adopted now or evaluated is a node of its own.
- **The graph:** no two nodes overlap; each node's arrow comes from the version it was made from; the
  folded counts add up to the versions folded.
- **Nothing lost:** the page's text, read with every disclosure open, holds every line it held before
  (reference text check, ids, times and numbers set aside).
- **The tests** that read the page open its disclosures, none weakened; the fits test (no card overflowing
  at narrow widths) holds; axe and the focus walk run with the disclosures open; the page stays quiet.
- **Mutants:** one per rule: the graph first; never folding an adopted or evaluated version; the arrows;
  the summary lines' states; a node's result in the list's words.
- **The review page:** before and after at your settings (light, compact, 90%), at your store's volume.

## 5. As built: where it differs from the rules above, and why
- **The lineage is drawn as a tree with its connectors, on the versions list's own rows, not in React Flow.**
  - Your versions' names run to 108 characters, and one version has 14 made from it.
  - As React Flow boxes, the graph would be about 17 rows of 60 px, its names cut to about 25 characters, or
    zoomed out to 9 px text.
  - The tree keeps each name on one row at the page's text size, with its mark, status, held-out result and the
    profiles running it. A long name is cut where its note begins (about 50 characters of your 108, at 1280 px),
    twice what a box could hold; the whole name is in the version's detail. The tree is its own table, so the
    keyboard's path is the tree.
  - The rule's purpose is kept: no new library, the drawing built from the parts that existed (the lineage's
    order from `src/lineage.ts`'s rules, the list's rows). GraphFrame is unchanged.
- **The key** is a line of words above the tree, not a drawn legend: the connector, the marks, "held out" and
  "runs on".
- **"Adopted":** a version keeps its row when a profile runs it now, or when its run adopted it (Harness²'s own
  flag). The versions read doesn't say which profiles ran a version before, so a version a profile ran once,
  with no result and unflagged, folds. The fold row names it.
- **The measured rollout's explanation stays whole in view.** Its last sentence says its score is not a result,
  which belongs beside the score.
- **The headings stay in view:** "Deterministic pipeline check" and "How harness improvement works" are headings
  above their disclosures, so a screen reader still finds them among the page's headings.
- **The line of state counts the cards** of the page's four kinds (an improvement's run, a candidate's
  adoption, the canary, a measured rollout) among the newest 100 approvals, the list the page already reads.
