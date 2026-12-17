# U2: readable A.S.I.S.T., the plan

**Approved by you, 2026-11-08** ("Approve and start"), with your decisions at the end. It was committed
before any of U2's code, and its two checks with it: the five-second test, and nothing lost redefined for
disclosures. No server change from this commit on.

**Complete by your call, 2026-11-09** ("U2 is complete"): U2.1 to U2.7, the gate (`docs/U2-8-GATE.md`) and
Activity's away box fix (`docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md` §6). Your app runs all of it.

**Your goal (2026-11-08), in your words:** "make the existing information readable, digestible, intuitive,
and visually organized." Four things:
1. **clear visual hierarchy,** the most important first: active research, agent progress, blockers,
   results and spending;
2. **progressive disclosure:** concise summaries, expandable details, full technical logs when needed;
3. **better visualizations:** timelines, research workflow diagrams, agent status indicators, harness
   evolution graphs and experiment charts;
4. **consistent design:** spacing, typography, alignment, navigation and information density on every
   page.

**Your rule:** "Don't remove technical depth. Just make it accessible when needed." **The test:** you
understand what A.S.I.S.T. is doing within five seconds of opening it, then can investigate any agent
action, claim or experiment in detail.

## What it is, and isn't
- **Presentation only.**
  - No server change, from this plan's commit on, checked as U1's rule was: `git diff` of `src/` and
    `workers/`.
  - No new package, and no new system.
  - A view that needs data no existing read gives is listed for its own approval, never added quietly.
- **Nothing removed:** every row of the inventory (`docs/U1-INVENTORY.md`, 998 rows) stays reachable from
  its page (below).
- **Design A stays:** its tokens, fonts, charter and identity (`docs/ASIST-DESIGN-SYSTEM.md`).

## What the app shows today (measured 2026-11-08, the reference screenshots)
- **At start,** it reopens your last location, else your newest chat, else Settings. Nothing says what
  A.S.I.S.T. is doing.
- **The closest thing is the Agent Control Center's "At a glance".** It shows six lines of spending
  accounting and an authorization paragraph, but no active research, agent progress or recent results.
- **Harness Evolution's first screen** is its infrastructure check (the Colima worker and the demo). Its
  versions, scores and adoptions begin several screens down.
- **The longest pages,** at 800 px a screen, on synthetic test data (your store makes them longer):

  | Page | Screens | Words |
  | --- | --- | --- |
  | Tasks, a ticket open | 7.5 | 1,961 |
  | Harness Evolution, a version open | 7.2 | 1,818 |
  | Harness Evolution | 6.0 | 1,471 |
  | Providers & Spending | 4.8 | 1,148 |
  | Agent Control Center, a ticket open | 4.4 | 1,103 |
  | Activity | 4.1 | 1,067 |

  Every other page fits in about one screen.

## The rules every stage keeps
1. **The most important first.** Each page opens with its subject and its current state in one line;
   explanations come after.
2. **Three levels:**
   - a summary;
   - details;
   - the technical record.

   Disclosures are native `<details>` or buttons with `aria-expanded`, opened from the keyboard.
3. **Provenance at every level.**
   - A figure keeps its label at the summary level too: "$0.76 metered", never "$0.76 spent".
   - A claim keeps reported, verified and judged apart.
   - Nothing claims an improvement beyond the server's own outcome words (U1-B1).
4. **Visualizations are functional graphics.**
   - Each has units, axes or a legend, a words-or-table equivalent, and a link to its source rows (the
     charter, U1-D1).
   - They're built on the existing components (LinePlot, GraphFrame and React Flow, TimelineLanes), loaded
     only when used. The first load stays under 600 kB; it's 512 kB now.
5. **One page template:**
   - the title;
   - the one-line state;
   - the main content;
   - the details;
   - the record.

   One spacing scale and one type scale across the pages.

## Two checks, registered before any code
- **The five-second test.**
  - **At launch,** with no scroll, the first screen shows:
    - each active research objective, with its stage and state;
    - each set-up agent profile, with a status word and mark;
    - everything that needs you;
    - the five latest results;
    - spending against its limits.
  - **Where:** in a window of 1280 × 800 at 100%, and of 1000 × 800 at 90%.
  - **How:** an automated test on test data, and read-only on your app, writes blocked.
  - **Your store today is mostly idle,** so the idle state is designed first: R3 stopped at evidence repair
    and waiting on you, its continuation expiring 2026-11-20, nothing running.
- **Nothing lost, redefined for disclosures.**
  - A row is kept when its text is on its page, or reachable from it through disclosures the keyboard can
    open.
  - The text check reads each page fully expanded.
  - A page-length or word-count goal is always paired with this check, so hiding text can't meet it.
  - A moved row is ticked as moved, with where to.

## The Overview's data: all from existing reads
| Part | Read | Requests |
| --- | --- | --- |
| What needs you | approvals; blocked tickets; the research list; each set-up profile's proposals (as "At a glance" reads them today); and, new, a continuation nearing its end, from the objective's own view | 3, plus 1 a profile |
| Research | the research list; each active objective's view, for its stages, continuation and record counts | 1, plus 1 an active objective |
| Agents | the profiles; running and blocked tickets (`/api/tickets?all=1&status=…`); the engine's slots | 4 |
| Latest results | the event log, filtered to result kinds (`/api/event-log?kinds=…&limit=5`) | 1 |
| Spending | `/api/spend`, metered, each card against its ceiling | 1 |

**The mockup's second line under each agent** ("last turn 2 days ago", "4 held turns recorded") is an
illustration. Each such line is built only if an existing read gives it, as the Control Center's profile
panels read theirs; otherwise the line shows the agent's status alone.

## The stages, a vertical slice first
- **U2.0:** this plan, the two checks and the Overview's mockup, approved by you and committed before any
  code.
- **U2.1: the Overview, a new start page.**
  - It takes in the Agent Control Center's "At a glance" rather than repeating it.
  - Each part links to its detail.
- **U2.2: Harness Evolution.**
  - First, a graph of versions and their lineage, with held-out outcomes in the server's words.
  - Then the requests.
  - The infrastructure check and the long explanations sit behind disclosures.
- **U2.3 to U2.6: page by page, longest first.**
  1. Tasks' inspector.
  2. Providers & Spending.
  3. The Agent Control Center.
  4. Activity, with a timeline of when things happened.
  5. Research: the plan's workflow as a diagram.
  6. Experiments: their runs as charts.
  7. Settings.
- **U2.7: consistency across every page:** spacing, type, alignment, navigation and density, each with a
  check.
- **U2.8: the gate.**

**Each batch:**
- tests updated to open disclosures, never weakened;
- any reworded must-keep text (§12 of the inventory) listed;
- axe and the focus walk run on expanded states too;
- the first-load budget;
- a read-only check on your app;
- before and after at your settings, for your approval, on a review page.

Rebuilds of your app stay at your OK, after a backup.

## Your decisions (2026-11-08)
1. **The plan:** "Approve and start".
2. **The start page:** "Overview, one click back". The app opens to the Overview at launch, with a link at
   its top back to where you were. U1.3's resume becomes that link.
3. **Approvals:** "First by hand, then auto". You approve the Overview batch's images yourself, since it
   sets the direction. Later batches proceed, each with its review page. Rebuilds of your app still need
   your OK and a backup.
4. **The Overview's order:** "As in the mockup".
   - Research first, with what needs you beside it.
   - Then the agents and the latest results.
   - Then spending.

   The mockup is kept in Claude's scratchpad, never committed, and was sent to you on 2026-11-08.
