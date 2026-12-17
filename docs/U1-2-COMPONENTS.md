# U1.2: the shared components, with their rules noted before the code

**Noted 2026-11-07, before any component is written** (`docs/U1-PLAN.md` § U1.2). The rule for
every component: behavior stays as it is today, the structure is consolidated, and the styling
follows the charter (`docs/ASIST-DESIGN-SYSTEM.md` §2.4, §5, §7). The components live in
`ui/src/components/`.

## Tooling: a change from the plan, and why
The plan names Playwright's component mode (`@playwright/experimental-ct-react`). That package's
last release is 1.62.1 (2026-08-07). This project runs `@playwright/test` 1.65.0, and the two must
be the same version, so component mode isn't available.

**Instead, with no new package:**
- **A component gallery,** `ui/gallery/`. Each component is shown in each of its states, with fixed
  data. The project's own Vite serves it, configured by `vite.gallery.config.ts`, and only while its
  tests run. It is never part of the app's build (`ui/dist`).
- **`playwright.components.config.ts`:** WebKit, starting the gallery's server itself. Each story
  is rendered in both themes, with axe and a visual baseline per story and theme. You approve the
  baselines.
- **The gallery's stylesheet,** `gallery/gallery.css`, imports the app's theme and names `../src` as
  a Tailwind source. The gallery's Vite root isn't the app's, so without it some of the components'
  classes weren't generated (`border-dashed`, found in step 5d). Every component test was rerun with
  the complete styles.
- **Pure formatting modules** keep their `node --test` tests.

## The components
| Component | Its rules |
| --- | --- |
| `Section`, `Card`, `Row` | The page section (a title, an aside, its body), the bordered card and the list row, today re-written on each page. Hairlines are decoration; a control's boundary uses `--control-border` (3:1) |
| `StateChip` | The seven states, each with its glyph and its word: working, a filled dot; waiting, a half dot; blocked, a triangle; failed, a cross; done, a check; cancelled, a struck word; queued, an open ring. The glyph takes the state's hue, as a mark; the word stays in the text color. **Today's words are kept;** the mapping is below |
| `OutcomeTag` | The five outcomes, each a small-caps word on a tinted ground with a side bar in the outcome's hue. Pre-registered carries a lock. A tag **never takes a status token**; the word stays in the text color |
| `FactsLine` | Its parts, all in the text colors, never a hue: the origin label; the verification mark with its result; the standing word; and on operations, the key mark. The marks: a seal for an MROS check that passed; a broken seal for one that failed; a balance for a model judgment, with its verdict and "calibrated 90.2%" or "uncalibrated"; a pen nib for your review; a quote mark for an agent's review; the word "unchecked" when there is none. The standing words: settled; open, with a question mark; contested; superseded, linking the newest; changed outside MROS |
| `EvidenceChip` | A claim's standing, its MROS check, the judge's judgment and your review, each apart. A judgment is never shown as a check: "a model's judgment, not MROS's verification" |
| `ApprovalCard` | One card for every approval. **What it shows:** the title and detail; the worst case and the ceiling ("Expected" for a Harness² model run); what was spent, once decided; who asked and when; the expiry in words. **Approve** carries the caller's label, such as "Approve $0.25" or "Approve and send". Without presence it is disabled, with the presence explanation beside it, word for word (`aria-describedby`). **Decline** is always offered. **Whether Decline needs presence is the caller's prop,** set as each page behaves today: that question is yours, still open. A pending card carries the human accent's bar. **Behavior:** the caller keeps its own action. The card presents and gates; it never changes what approving does. **Added in U1.4:** an optional `appliedAt`, which takes Approve's place on a list for a card applied on its own page (§4 of `U1-4-VIEWS.md`); and `onDecline` became optional, for a page that offers no Decline today (Harness Evolution's run approvals); and, in batch 5, `onApprove` became optional too, for a card with no single Approve (the research choice card, whose candidates are each chosen in its body). **Also in batch 5, found while building it:** an optional `stacked` layout, its buttons under its body, for the narrow side panel (the judge's calibration card); a pending card with nothing to press beside its body draws no column there, so its body keeps the width; a detail keeps its line breaks (only the choice card's has any); and a long id in its words breaks rather than running past the card. Unset, the card is as approved, and every component baseline still matches |
| `DataTable` | **Rendering:** virtualized rows, a sticky header, figures in mono, and a column chooser. **Keys:** row focus by keyboard, with ↑ and ↓, Home and End, and Enter to open |
| `TimelineLanes` | Two lanes on one time axis: what agents reported, and what MROS observed, verified or recorded as approved. Restart markers, and a "stale since" marker |
| `DotIntervalPlot`, `LinePlot`, `SweepGrid` | **Every chart:** axes, units, n, and its source rows. **The dot plot:** arms × seeds, with a 95% interval. **The sweep grid:** real values as numbers on a neutral ramp, with censored cells hatched and labelled with their reason; never colored by arm. **Phases:** pilot and confirmatory are never in one chart; a chart refuses mixed phases |
| `GraphFrame` | On `@xyflow/react`. Lineage runs top-down. Citations run left to right: sources, then claims, inferences, hypotheses and designs. Nodes are real records only, edges carry their relation's label, and there is no force layout. **Added at the baselines review:** each edge runs between its two records' facing sides and ends in an arrowhead at the record it points to. A citation points from the citing record to the cited one, so it runs leftward. **Added in U1.4:** optional `gap` (the space between layers) and `nodeWidth` (a narrower node, with 6 px side padding), for a narrow frame such as the inspector. Their defaults are unchanged, so the approved baselines stand |
| `TechDiagram` | Hairline boxes, crisp for what has happened and dashed for what is planned. Each stage's state is its `StateChip`. Labels are small-caps mono. It is drawn from the state it is given |
| `EmptyState`, `LoadingState`, `ErrorState` | One sentence, and one action where there is one. An error shows its message as the server sent it |
| `Dialog` | Focus is trapped inside. Esc closes it, and focus returns to what opened it |
| `Tabs` | Arrow keys move between tabs, as do Home and End. Each tab is linked to its panel (`aria-controls`) |
| `Inspector` | The frame: the title, the facts line, state or outcome, a "why" summary, relations, and the raw JSON one keystroke away |

**`StateChip`'s mapping.** Today's status words are kept as they are; inventory rows, tests and the
server's words depend on them. A glyph is drawn only where a word means the same as a design state:

| Today's word | Glyph and hue |
| --- | --- |
| running | working's filled dot |
| waiting | waiting's half dot |
| blocked | blocked's triangle |
| failed | failed's cross |
| done | done's check |
| cancelled | the struck word |
| queued | queued's open ring |
| any other (paused, interrupted, idle, dropped, refused, unknown) | none: the word alone, muted |

**What each component replaces, and where it is adopted in U1.2:**

| Component | Today | Adopted in U1.2 |
| --- | --- | --- |
| `ApprovalCard` | 14 call sites | Providers & Spending's Approvals, and At a glance's cards (compact; covered by the WebKit control test). The other 12 move in U1.4, beside its fix for stranded adoptions and choice cards |
| `StateChip` | `StatusDot`, used 15 times | All 15: `StatusDot` now draws a `StateChip` with today's words. The three ticket rows pass their own status, so blocked shows its triangle instead of "interrupted"'s stand-in |
| `OutcomeTag` | the Experiment Explorer's outcome classes | the Experiment Explorer |
| `FactsLine` | the facts written out in the I1 views | Research Memory's rows and inspector |
| `EvidenceChip` | the Research pane's claim chips, colored by standing (against §2.4) | the Research pane's claim references: standing in words |
| `DataTable` | `VirtualList` and hand-written tables | the usage ledger's recent calls |
| `Dialog` | chat's model picker (`role="dialog"`, no focus trap) | the model picker |
| `Tabs` | the side panel's tabs (no arrow keys) | the side panel |
| `TimelineLanes`, `Inspector`, `DotIntervalPlot`, `SweepGrid`, `GraphFrame` | the Activity view's lanes and inspector, the Experiment Explorer's dot plot and sweep grid (`data-cell`), the two React Flow pictures | each in its view, keeping every test hook |
| `Section`, `Card`, `Row`, the states | written on each page | Providers & Spending |
| `LinePlot`, `TechDiagram` | **no view has them today** | **None: tested in the gallery only.** They are adopted when U1.3 or U1.4 first needs them, an exception to the done-when for you to accept. (The sweep grid, first listed here, turned out to have a view: the Experiment Explorer's) |

**Every adoption keeps the hooks the tests use:** roles, accessible names ("Ticket inspector",
"Record inspector", the combobox names), and the `data-*` attributes (`data-ticket`,
`data-status`, `data-record`, `data-seq`, `data-why`). The full WebKit suite runs after each one.

**Inputs reach 3:1.** Today's text inputs, selects and textareas take `--control-border`, through one
rule in `theme.css` that applies only where they use today's `border-border`. None of the 93 pairs
`border-border` with an error border, so no error border is hidden. This closes U1.1's note on
WCAG 1.4.11.

## Tests, pre-registered
| Row | What is checked |
| --- | --- |
| **U1-C1** | **Checked at the token level.** Pre-registered and done are both ink by design (§5), so a computed-color comparison would fail on purpose. **State chips:** each renders its glyph and its word, no two glyphs share a shape, and a chip references only `--status-*` variables. **Outcome tags:** a tag references only `--outcome-*` variables. **The facts line:** it references only the text colors |
| **U1-C2** | **Without presence:** the presence explanation appears word for word, and Approve is disabled. **With presence,** Approve is enabled. **Always:** the ceiling and the expiry are shown |
| **U1-C3** | With 100,000 rows, the first render is under 1 s in WebKit, the DOM holds fewer than 200 rows, and End reaches the last row |
| **U1-A2, in part** | The dialog traps focus and returns it. Tabs move with the arrow keys |
| **axe** | No serious or critical violation in any story, in either theme |
| **Visual baselines** | One per story and theme. They are taken last, with a fixed clock (no "just now"), shown to you, and committed once you approve them. **How, noted before they're taken:** the clock is fixed at 2026-11-07 12:00 UTC, for `Date` only, so React Flow's frames still run. The time zone is UTC and the locale en-US. Each story is captured at its own bounds in WebKit, at 1×, and must match pixel for pixel. The dialog's is taken open, after one keystroke; every other story as it first renders. The spec's list of stories must equal the gallery's, so a new story can't go without a baseline. They are kept only if three further runs match every one |

## Retaken in U1.4's last step (approved 2026-11-07)
Six baselines moved with U1.4's last fixes, and you approved them in place of the old: "Approve the new
six". Each was retaken by this file's method, and three further runs matched it.
- `evidence-chip` (light, dark): the chip at 12 px; it was 11, off the scale.
- `tech-diagram` (light, dark): its labels at 12 px; they were 11.
- `dot-interval-mixed` (light, dark): the refusal to mix phases in the text color, after a red mark.

Every other baseline, U1.3's six shell baselines included, still matches.

## Found at the baselines review (2026-11-07)
The first baselines showed four defects that no test had caught. Each is fixed, and each has a test
that fails without its fix.

1. **The graphs weren't drawn in the gallery.**
   - **Cause:** the gallery's `main.tsx` lacked React Flow's stylesheet, which the app's loads.
   - **Why the tests passed:** they read React Flow's transforms, which are right even when nothing
     is placed.
   - **Now:** they read the boxes drawn on the page. Every node must be inside the frame, and none may
     overlap. Without the stylesheet, all four graph tests fail.
2. **Citation edges looped, with no direction.**
   - **Cause:** they attached at the nodes' tops and bottoms, as lineage's do.
   - **Reading:** without an arrowhead, "this claim — cites — a source" read backwards, left to right.
   - **Now:** each edge runs between the records' facing sides and ends in an arrowhead. Citation
     columns are 240 px apart, so the label fits.
   - **Tests:** each edge's line must lie between its two records and carry an arrowhead. With the old
     sides, or without arrowheads, they fail.
   - **In the app:** Research Memory's citations picture changes, and the Experiments pane's lineage
     gains arrowheads.
3. **The table's column chooser didn't look like a control.**
   - **Cause:** `inline-block` on its `summary` hid the disclosure marker.
   - **Now:** the marker is shown again, here and on the usage ledger's recent calls.
   - **Test:** its baselines (`data-table-*`). With `inline-block` put back, all four fail. This
     was checked after the baselines were committed: when `ceea8a5` was made, this fix had no test
     of its own, despite that commit's title.
4. **Chart labels collided or were cut off.**
   - **What collided:** the dot plot's unit met its top tick, as did the line plot's. The line plot's
     series labels also ran off the right edge, and its whole-number versions read "1.00".
   - **Now:** the unit has its own row above the plot, and a little padding keeps marks off the axes.
     The line plot's right margin fits its longest label, its end labels stay a line apart, and its x
     axis has a whole-number tick at each version.
   - **Tests:** a new check requires every word to be inside the chart and none to overlap. It fails
     on the old charts.
   - **In the app:** the Experiment Explorer's dot plot changes with it.

**Looked at in the app (2026-11-07).** This was done on a throwaway MROS in WebKit, in both themes,
through a temporary spec that wasn't kept. Synthetic fixtures only.
- **Research Memory, a cited claim:** "cited by … —cites→ this claim" reads the right way. The
  long record id still overflows its node, U1.4's note.
- **The Experiment Explorer:** both dot plots show the unit's row and no mark on an axis.
- **The Experiments pane:** a tree of four experiment cards, with labelled edges and arrowheads. A
  card's cursor is a pointer, not a grab.
- **Providers & Spending, recent calls:** the Columns marker shows.
- **Not seen:** a record that both cites and is cited, since the fixtures have none. Its three
  columns are computed from React Flow's fit instead: about 0.64× in the inspector's picture (about
  445 px), node text near 7.7 px. Before the columns were widened for their labels, the same picture
  drew at about 0.79×, or 9.5 px. Noted for U1.4.

**Removal R8 was made early,** in step 5d (`f1c47d4`).
- **What changed:** the shared graph frame sets `nodesDraggable={false}`, so the Experiments pane's
  cards no longer show a grab cursor.
- **Nothing that worked changed:** they never moved (inventory row EP-25).

## Done when
- Each component is used by at least one view, apart from the two gallery-only exceptions above,
  which you are asked to accept.
- Its tests and axe checks pass.
- You have approved the baselines.

**Done (2026-11-07).**
- **Views:** every component but `LinePlot` and `TechDiagram` is used by at least one view, checked
  by import. You accepted those two as gallery-only.
- **Tests:** the tests and axe checks pass in WebKit. There are 96 component tests, run three times
  over.
- **Baselines:** you approved all 48 ("Approve all 48"), each identical by SHA-256 to the review page
  you saw.

**Order, a commit after each step:** the gallery harness; then the integrity components (the chips,
the facts line, the evidence chip, the approval card); `DataTable`; `Dialog` and `Tabs`; the
visual kit; the baselines last.
