# U2.6: Research, Experiments and Settings, their rules

Written before its code, under `docs/U2-PLAN.md` (79eaa65): presentation only, no server change, no new
package, nothing removed. It goes ahead on its own, as you asked (2026-11-09), and its review page comes when
it's done. Your app isn't rebuilt while you're away.

## 1. What your store holds (read 2026-11-09, read-only, counts only)
- **One research objective,** R2's, continued into R3 and stopped at its first R3 stage, evidence repair. Its
  plan has 30 steps over 13 stages (16 stages started, 9 stops, 2 cards asked, 1 choice, R2's end, the
  continuation); 324 records.
- **13 experiments with 15 runs** (13 done, 1 failed, 1 cancelled), at most 4 runs to an experiment. 3 runs record
  a metric series (a loss: 2, 2 and 18 values); none has sweep results.

Today the plan is one line, with its steps one click away: there is no picture of its workflow. An experiment
shows its runs as a table and its sweeps as charts; its runs' metrics aren't shown anywhere. Settings runs about
four screens, in six sections, with no line of state.

## 2. Research: the plan's workflow as a diagram
- **In each objective's research view** (the Research pane, and a research objective's ticket on the Control
  Center), under the plan's line: "Its workflow", its stages in order, top to bottom.
  - Each stage's state as its mark and in words (done, working, stopped, waits for you, to come, not reached),
    the current one in bold, from the plan's own view as the Overview's strip reads it.
  - Who works each of R3's stages, from the server's list (`src/engine/r3_plan.rs`, `STAGES`).
  - R3's bounded loops beside their stages, from the server's own limits there: the code review sends the work
    back at most 2 times; the design gets at most 3 rounds of revision and review; a recovery repairs and runs
    again at most once.
- **A continued plan shows R2 as one finished stage,** as the Overview's strip does.
- **Each stage with steps says how many, and links to them:** its count opens "Its steps" at that stage's first
  step.
- **The diagram is a disclosure, open at first;** its summary says where the plan is ("stage 1 of 12, stopped").

## 3. Experiments: their runs as charts
- **In an experiment's detail, above its runs table:**
  - **"Its runs over time":** each run a bar from its start to its end (to now while it runs) on one time axis,
    labelled by its id and its status in words. Its table equivalent is the runs table under it; a bar clicked
    marks its row there.
  - **"Its metrics":** for the runs whose metrics hold a series, one line per run for each metric, its values in
    the order the run logged them (MROS keeps the values of each `METRIC` line, not its step), each line labelled
    at its end (never by color alone). The metric names the axis, since no unit is recorded. Its values are under
    "The values as a table".
  - **Each run's last values** (the single numbers MROS keeps beside a series) in words under the charts.
  - **"Its runs over time" only for two runs or more:** for one, the runs table says it all.
  - Both from the experiment's runs read (`GET /api/experiments/{id}/runs`), the one the Experiments pane
    already makes.
- **The sweeps, results and lineage as today.**

## 4. Settings
- **A line of state under the title:** your appearance (theme, density, text size), how many harnesses are
  available, and the claim judge's calibration in its own words.
- **The sections named in a row of links under it** (Appearance, Rail, Agents, Research, Storage, About), each
  bringing its section to the top.
- **The long explanations** (the recurring difficulties', the pinned pages') with their first sentence in view and
  the rest under "More about …", as elsewhere.

## 5. Checks
- **Research:** the workflow of a plan continued and stopped at evidence repair (your store's shape; the plan's
  read answered in flight: a mock, labelled), in the Research pane at 1280 × 800 and 1000 × 800 at 90%: R2 as one
  done stage, evidence repair stopped, the rest to come, the loops beside their stages, and a stage's count
  opening its steps.
- **Experiments:** an experiment with 4 runs, one of them with an 18-value series (your store's shape; mocked):
  the runs chart with its 4 bars, the metric chart with its lines and its table; a bar clicked marks its row.
- **Settings:** the line of state, and each section link bringing its section to the top.
- **Nothing lost; the tests** that read these pages open what they read, none weakened; axe and the focus walk
  with the disclosures open; mutants, one per rule; a review page.

## 6. As built
- **As the rules say,** and:
- **Its metrics' table links back to its source rows:** each run's id in "The values as a table" marks that run's
  row in the runs table, as a bar does.
- **The workflow also shows in a research objective's ticket on the Control Center,** under "Its research" (open
  at first): on your R3 root, about 13 rows more in that panel. Not measured at your volume.
- **A section link near the page's end** brings its section as far up as the page scrolls (Storage and About sit
  near Settings' end, below which there's too little to scroll it to the top); its check reads it that way.
- **"Its runs over time" fits its column,** measured as Activity's timeline is: drawn at a fixed width first, it
  scrolled sideways in the detail's column, which axe (a scrollable region must take the focus) and U1.5's
  nothing-sideways check both found in the smoke run.
- **The section-link test** requires each heading in view: the first run let a heading scrolled above the top pass,
  so a mutant sending every link to About survived. With it fixed, that mutant and one rewritten to build were run
  again, both killed.
