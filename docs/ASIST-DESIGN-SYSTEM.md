# The A.S.I.S.T. design system: the charter for Design A

**Status: Design A chosen by you (2026-11-06); U1.0's choices made by you on 2026-11-07, each
marked "Decided" below and listed in §13; nothing applied yet.** The items once marked **[decision]**
were yours at U1.0. Today's interface keeps OpenResearch-derived tokens and layout
(`docs/reuse-ledger.md`) until U1 applies this charter.

**Sources:** AColorBright's "Aesthetics of AI" report and article, used as conceptual references
only:
- Non-Brand Academia, p.16;
- Technical Illustrations, p.17;
- Sketch and Scribble, p.15;
- Morphing Objects, p.19;
- Generative Art, p.23;
- Gentle Humanists, p.27;
- Nerdy Idealists, p.28.

Also your reference images, especially the stepwise technical diagram in "How Tinker works". No
organization's assets, marks or distinctive combinations are copied.

## 1. Identity
**Name:** A.S.I.S.T., Autonomous Synthesis and Iterative Self-Training Lab, kept by you
(2026-11-06). It is public branding only; internal MROS identifiers are unchanged.
- **Never implying that Harness² updates model weights** (your rule). The interface says A.S.I.S.T.
  The long form appears only with its clarifying line (master plan §1), and no copy says Harness²
  "trains", "learns" or "fine-tunes".
- **Decided (2026-11-07): the wordmark is letter-spaced small caps in the serif** ("A.S.I.S.T."),
  not the mono.

**Statement:** *Scientific rigor meets emergent intelligence.* An independent laboratory for
exploring intelligence and autonomous systems, made inspectable. It communicates:
- exploration, precision, curiosity and experimental thinking;
- emergence, scientific humility, human agency and trustworthy autonomy.

**Three philosophies, in order of weight:**
1. **Non-Brand Academia (foundation):**
   - substance shown rather than styled;
   - typography and layout do the work;
   - color spent only on meaning.
2. **Nerdy Idealists (personality):**
   - raw data one keystroke away;
   - keyboard-first;
   - monospace wherever numbers live;
   - candid, peer-to-peer wording;
   - small text-mode touches, never mascots.
3. **Gentle Humanists (warmth):**
   - warm neutrals;
   - plain-language agent narratives;
   - original ink drawings only in empty states and onboarding;
   - one warm accent reserved for the moments a human steps in.

Design A (§3), your choice, keeps Non-Brand Academia as the foundation, and uses the other two in
small measure: Nerdy Idealists' mono numbers and keyboard, and Gentle Humanists' warmth only where a
human acts.

## 2. The non-negotiable principles
1. **Decoration never imitates data.**
   - Functional graphics carry units, axes or legends, and link to their source rows.
   - Decorative graphics never do, never animate idly, appear only in empty or onboarding states,
     and are left out of exports.
2. **Every statement shows its facts, apart** (master plan §3):
   - its origin, its verification (method and result), its standing, and for an operation its
     authorization;
   - each by a mark or a word in the text color, never by color (§2.4);
   - the judge's verdicts are model judgments, never the seal of an MROS check;
   - an approval is an authorization, never shown as a verification.
3. **Two axes, two vocabularies.**
   - Operational state (queued, working, waiting, blocked, failed, done, cancelled).
   - Scientific outcome (pre-registered, supported, refuted, inconclusive, exploratory).
   - They take colors from different families: a refuted hypothesis is never styled as a failure.
4. **Each visual channel's values have one meaning each.**

   | Channel | Owned by | Values |
   | --- | --- | --- |
   | Chip glyph | operational state | filled dot: working; half dot: waiting; triangle: blocked; cross: failed; check: done; struck word: cancelled; open ring: queued |
   | Tag (a small-caps word on a tinted ground, with a side bar) | scientific outcome | supported; refuted; inconclusive; exploratory; pre-registered, with a lock |
   | Label in a statement's meta line | origin | the agent's monogram and name; MROS; the judge (its model); you; a source's id; a provider |
   | Mark beside a statement | verification, with its result | seal: an MROS check passed; broken seal: it failed; balance: a model judgment, with its verdict and "calibrated 90.2%" or "uncalibrated"; pen nib: your review, with your verdict; quote mark: an agent's review, with its verdict; the word "unchecked": none |
   | Word in the meta line | standing | settled; open, with a question mark; contested; superseded, linking the newest; changed outside MROS |
   | Key mark, on operations only | authorization | your card (its id); your action; MROS's rules |
   | Line style, in charts and diagrams | whether it has happened | crisp: recorded; dashed: planned, not yet happened |
   | Texture, in charts | missing values | stipple: no value yet; diagonal hatch: censored, with its reason |
   | Hand-drawn stroke | human notes | only on your notes and the agents' hypothesis layer, and it can be switched off |

   Nothing borrows another channel:
   - an agent's words are marked by their origin label and a quote rule, not a dashed underline;
   - an exploratory result is marked by its tag, not a dashed outline;
   - an MROS check is a seal, never a check mark, and a model judgment is never a seal;
   - an authorization is a key mark, never a verification mark;
   - inconclusive is a tag, never stipple.
5. **Motion is a transition between real states,** at most 200 ms, off under reduced motion. Nothing
   moves to look busy.
6. **Readable first.** WCAG 2.2 AA everywhere. Long-form text is set for reading; dense views are
   set for scanning.
7. **Avoid:**
   - neon-on-black sci-fi, starfields, glowing orbs or blobs, agent mascots;
   - gradients that encode nothing;
   - diagrams not generated from real state.

## 3. The direction: A, "Lab Notebook" (your choice, 2026-11-06)
The three directions specified for your choice all kept §2 and Non-Brand Academia's foundation:
substance shown rather than styled, typography and layout doing the work, color spent only on
meaning. You chose A. B and C stay below for the record; nothing in this charter uses them.

### A. Lab Notebook (chosen)
| | |
| --- | --- |
| Leads with | The foundation alone; Nerdy Idealists' mono numbers and keyboard, and Gentle Humanists' warmth only where a human acts |
| Visual character | A research notebook: warm graphite (dark) or paper (light), hairline rules, index tables, a generous reading measure, quiet chrome |
| Typography | Serif for reading (reports, claims, agent narratives); a neutral sans for the interface; mono with tabular figures for every number, id, seed and path |
| Palette | Warm neutrals (§5) plus the semantic families |
| Density | Compact for tables and timelines (32 px rows); comfortable for reading (66-character measure) |
| Illustration | Original ink spot drawings in empty states only; hairline technical diagrams only where generated from real state |
| Navigation | A grouped rail, a command palette (⌘K), inspectors on the right, a bottom dock for logs and terminals |
| Strengths | Most legible in dense views; scales to large histories; lowest cost; ages slowly |
| Weaknesses | Least distinctive at a glance; depends on typographic craft |
| Accessibility | Fewest contrast risks; the serif must be checked at small sizes in dark mode |
| Cost | Low to medium |
| Fit with the six views | Strong for all six; best for the Activity Timeline and Task Explorer |

### B. Field Instruments (not chosen, kept on record)
| | |
| --- | --- |
| Leads with | Nerdy Idealists: raw data and the keyboard first, technical diagrams as the main illustration |
| Visual character | A lab's instrument panel: near-black (dark) or bright white (light) canvases, graphite frames, mono labels in small capsules, live technical diagrams of pipelines and lineage, generated from real state |
| Typography | Mono-led interface (labels, tables, ids) at 12 px minimum; a sans for prose; serif only in reports |
| Palette | Neutral near-black (`#0a0a0a`) or white, plus the semantic families. Your references' saturated cobalt, green, yellow and coral appear only through those families, where the color-difference test allows |
| Density | High everywhere, with a comfortable mode for reading |
| Illustration | Generated diagrams of real state; a static generative glyph per run and agent from its config hash (§8) |
| Navigation | Workspace tabs, dockable panels, keyboard-first, ⌘K |
| Strengths | Most distinctive; strong technical credibility; diagrams teach the system |
| Weaknesses | Pulls toward the dark sci-fi corner the report maps; diagrams can drift into decoration; long prose is harder to read in a mono-led layout |
| Accessibility | Small mono labels on near-black fail easily; needs strict tokens and the 12 px minimum |
| Cost | High (a diagram renderer and many states) |
| Fit with the six views | Excellent for Harness Evolution and the Experiment Explorer; weaker for Research Memory's reading |

### C. Field Notes (not chosen, kept on record)
| | |
| --- | --- |
| Leads with | Gentle Humanists: warm materials, plain-language narratives, human annotation |
| Visual character | Warm paper (light) or deep ink (dark), a switchable annotation layer for your notes and the agents' hypotheses, softer tints for grouping, illustration-led onboarding |
| Typography | Serif-led (headings and reading); a humanist sans for the interface; mono only for data |
| Palette | Cream (`#fbf7ee`) and deep ink (`#15171c`) neutrals, plus the semantic families; one warm human accent |
| Density | Low to medium, with a compact mode for tables |
| Illustration | Commissioned original drawings for onboarding and empty states; sketched strokes only on your notes |
| Navigation | A simpler rail; guided flows for objectives and reviews; ⌘K |
| Strengths | Warmest; most approachable; strongest for onboarding, narratives and reading |
| Weaknesses | Weaker for dense observability; sketchiness can read as provisional; cream-and-line-art looks resemble ones particular labs own, so the drawings must be clearly original |
| Accessibility | Tints on paper risk contrast; careful pairing needed |
| Cost | Medium to high (commissioned art) |
| Fit with the six views | Strong for Research Memory and onboarding; weak for the Task Explorer and Activity Timeline |

**Why A fits:**
- **Density.** The Activity Timeline and Task Explorer need many rows legible at small sizes, and
  A's index tables handle that.
- **Accessibility.** A has the fewest contrast risks.
- **Cost.** A needs no diagram renderer beyond the primitive I1 builds anyway, and no commissioned
  art.

**What A gives up:** distinctiveness at a glance. B would have served Harness Evolution and the
Experiment Explorer better; C, onboarding and Research Memory's reading.

## 4. Typography
**Families, all under the SIL Open Font License and bundled, with no network fonts.**
**Decided (2026-11-07): Source Serif 4, Inter and JetBrains Mono.** The choice was among Source
Serif 4 or Newsreader, Inter or IBM Plex Sans, and JetBrains Mono or IBM Plex Mono. Choosing approved
the fonts, not their download: at U1.1 you are asked for the exact packages, versions, sources,
sizes and licences before anything is fetched.

**How A uses them:** the serif for reading (reports, claims, agent narratives), the sans for the
interface, mono for every number, id, seed and path.

**Bundled (U1.1):** the Latin and Latin-extended weight files from fontsource's packages, pinned in
`ui/package.json`, with their licenses in `ui/public/fonts/`.

**Scale (px):** 12 (meta), 13 (dense UI), 14 (body UI), 16 (reading), 20, 24, 32 (titles).
- Today's one-off sizes, 18 of them between 10 and 12.5 px, are retired.
- Line height: 1.45 for UI, 1.6 for reading.

**Numbers:** tabular figures, always in mono; right-aligned in tables; units stated.

**Math:** KaTeX (MIT) for formulas in designs and reports. **Decided (2026-11-07): yes.** It is a
dependency, so its exact package, version and size are asked for when it is added.

## 5. Color
**Design A's starting neutrals,** verified for contrast in U1.1 by an automated test. No value
ships below AA.

| Role | Dark (graphite) | Light (paper) |
| --- | --- | --- |
| Canvas (plots, terminals) | `#0b0b0b` | `#ffffff` |
| Base | `#111110` | `#f7f5f0` |
| Panel | `#1a1917` | `#ffffff` |
| Hairline | `#2e2c29` | `#e2ded6` |
| Text | `#ece8e0` | `#1b1a17` |
| Subtext | `#b9b3a8` | `#4a4741` |
| Muted (≥ 4.5:1, a computed check) | `#8f8a80` | `#6b675f` |

**The semantic families.** Each value also has its glyph, tag or mark, and its word (§2.4).
- **Operational state** (a hue and a chip glyph):
  - working: cobalt;
  - waiting: slate;
  - blocked: amber;
  - failed: vermilion;
  - done: ink;
  - cancelled: muted;
  - queued: an open ring in ink.
- **Scientific outcome** (a hue and a tag; deliberately not red and green):
  - supported: teal;
  - refuted: violet;
  - inconclusive: warm grey;
  - exploratory: sand;
  - pre-registered: ink, with a lock.
- **A statement's facts:** no hue. Labels, marks and words in the text color (§2.4), so origin,
  verification, standing and authorization never compete with state or outcome.
- **The human accent:** one hue, used only on approvals, reviews and your notes. It must stay clear
  of amber and vermilion, so neither saffron nor clay qualifies, and of the outcome hues. A rose or
  a leaf green are candidates. **Decided (2026-11-07): the test below decides**, once the other
  semantic colors have values (U1.1): whichever of rose and leaf green clears it by more. If neither
  clears it, you are asked again.
  - **Result (U1.1, 2026-11-07): rose,** `#ff8dc3` dark and `#651e46` light.
  - Rose scored 1.16 and leaf green 1.13, in a joint search of all eleven colors, after your two
    decisions below.
  - The record is `docs/U1-1-COLOR-TEST.md`.
- **Hues are marks; words keep the text colors** (your decision, 2026-11-07).
  - A hue colors glyphs, tags, bars and borders, at 3:1.
  - Until U1.4 restyles them, today's colored words use their hue's text version, at 4.5:1 on
    every surface.
- **Data:** the Okabe–Ito colorblind-safe palette for arms and series.
  - In light, only bluish green, blue, vermillion and reddish purple reach 3:1 on white.
  - Past the colors a theme keeps, series are labelled directly (U1.1, step 2).
  - Its limits:
  - only in figures that hold no state chip or outcome tag; a test's outcome is shown as a tag
    outside the plot;
  - a sweep grid shows values as numbers on a single-hue neutral ramp, and censored cells hatched;
    it is never colored by arm;
  - more than seven series are labelled directly, not by color.

**A computed color-difference test** (U1.1; U1-K4 in the test matrix). It covers every pair of
semantic colors that can appear in one view (state, outcome, the human accent, and data where
allowed), in both themes. Each pair must:
- differ perceptually (CIEDE2000) by at least 20 in normal vision;
- differ by at least 10 under simulated protanopia, deuteranopia and tritanopia;
- reach at least 3:1 against its background.

**Decided (2026-11-07): these thresholds, as proposed.** A value that fails is changed before it
ships.

**Amended by you the same day:**
- **Inconclusive against muted and against ink** need 12 in normal vision, not 20. A warm grey
  can't be 20 from both while staying a grey.
- **The hues are held to 3:1, as marks.**

U1.1's values pass: `ui/tests/color.test.ts` and `contrast.test.ts` compute them from `theme.css`.

## 6. Layout, windows and docking
- **The shell:** rail | main | inspector (right, resizable) | bottom dock (logs, terminal). It
  respects the native window:
  - the titlebar inset for the traffic lights;
  - the rail's vibrancy;
  - the fixed set of messages the page may send the window.
- **Width:** explorer views use the full width; reading views keep a 66-character measure. Today's
  fixed 880 px column is lifted for I1's explorers only if you approve it (master plan §13 #3);
  otherwise in U1.
- **Spacing:** a 4 px grid; two densities, compact and comfortable, chosen per view, with a user
  override.
- **Layout state:** saved on the server (`ui_state`), as today.
- **The rail, grouped. Decided (2026-11-07): grouped by work, as below**, and, in your words,
  "remember to remove things that are not being used". The U1.0 inventory marks each page, control
  and feature with evidence of its use from your store (counts only) and proposes what to remove;
  you approve each removal before it is made.
  - Research: Research Memory, Experiments;
  - Agents: Agent Control Center, Tasks, Harness Evolution;
  - Record: Activity;
  - Workspace: New Chat, projects and chats;
  - System: Compute, Environment, Providers & Spending, Settings, Skills.

  Every place reachable today keeps a way in, as the question you answered showed: objectives
  still start on the Agent Control Center and in each project's Research pane (an earlier draft
  listed them under Research as a page of their own), Instances stays inside Compute, and
  Customize is renamed Skills.

  "Customize" becomes "Skills": today it holds skills and LaTeX placeholders, which clash with UI
  customization.

## 7. Components
- **Inspector:** one per object kind (objective, ticket, assignment, record, run, sweep, harness
  version, approval). It shows the title; each statement's facts; state or outcome; a "why"
  summary in plain language; relations; raw JSON one keystroke away.
- **The facts line:** under each statement, its origin label, its verification marks with their
  results, and its standing word; on operations, the key mark (§2.4). Each item opens its source:
  the turn, the check, the judgment, the review, the card.
- **Evidence chip:** a claim chip shows its standing, its MROS check, the judge's model judgment
  and your review, each apart.
- **Approval card:** one shared component, replacing more than 10 hand-written copies. It shows:
  - the title and detail;
  - the ceiling;
  - what reaches which provider;
  - Approve (needs presence, says so when absent) and Decline.
- **Data table:** virtualized, sticky header, tabular figures, column chooser, keyboard row focus.
- **Timeline:** two lanes on a shared time axis: what agents reported, and everything MROS observed,
  verified or recorded as approved. Restart markers; grouping by objective; "since you were away";
  a "stale since" marker while the stream is down.
- **Chart kit:**
  - dot and interval plots (arms × seeds, with n and a 95% interval);
  - lines with units;
  - a sweep grid: each cell a real value on a neutral ramp, or a hatched censored cell with its
    reason.

  Every chart has axes, units, n and its source rows. Pilot and confirmatory are never in one
  chart, and tables and counts label each row's phase.
- **Graphs:** lineage (top-down) and citations (left to right: sources → claims → inferences →
  hypotheses → designs). Nodes are real records only; edges are labelled by relation. No force
  layout implies clusters that aren't there.
- **Notebook pieces:** claim card (the claim in serif), passage reader (the quote highlighted in the
  stored text), annotation layer (human notes, toggleable).
- **Technical diagram primitive:**
  - hairline boxes; crisp for what has happened, dashed for what is planned (§2.4);
  - each stage's state shown by its chip;
  - small-caps mono labels;
  - generated from real state (a plan's stages, a run's shards, a TaskBench run's phases), like a
    stepwise explainer.

## 8. Identity of agents and experiments
- **Agents:** the profile's name and a monogram in the mono. No faces, no mascots.
- **Runs and experiments:** an optional generative glyph.
  - A static 5×5 symmetric pattern seeded by the config hash, from a simple cellular rule.
  - Decorative: shown only in headers and tabs, never with axes, never animated, and labelled
    "identity glyph" for screen readers.
  - **Decided (2026-11-07): included.**

## 9. Motion, loading and empty states
- **Motion:**
  - transitions between real states only, 120–200 ms, ease-out;
  - a live dot pulses only when a new event lands;
  - `prefers-reduced-motion` turns all of it off.
- **Loading:** skeletons of the real layout; never spinners standing in for data.
- **Empty states:** one original ink drawing (commissioned or drawn for A.S.I.S.T.), one sentence,
  one action. Never a fake example dataset.

## 10. Accessibility
WCAG 2.2 AA, checked by axe-core and manual review in U1.
- **Contrast:** text at least 4.5:1, UI and graphics at least 3:1, computed from the token values in
  a unit test.
- **Focus:** visible focus rings everywhere (today 19 elements remove them).
- **Keyboard and ARIA:**
  - tab panels with arrow keys;
  - dialogs that trap focus;
  - a `<main>` landmark;
  - working shortcuts (⌘N and ⌘W are advertised today but do nothing).
- **Color is never the only signal:** shape and word always accompany it.
- **Text:** user font scaling from 90% to 130% without breaking layout.

## 11. Customization (saved on the server, not only in the browser)
- Theme: dark, light or system. **Decided (2026-11-07): the default follows the system.**
- Density: compact or comfortable.
- Base font size.
- Reduced motion (on top of the system setting).
- Rail pinning and order.
- Saved filters per view.
- Table columns.
- Inspector position.

The two quirks are fixed:
- **The theme.** The server's `theme` setting, which already exists, becomes the source. The page
  keeps a copy in browser storage and paints from it before the first frame, so the wrong theme
  never flashes. This needs no change on the server.
- **Colored markdown.** The saved setting is applied, or removed if you prefer.

## 12. What stays until you approve U1
- The OpenResearch-derived layout and tokens.
- The parity baselines (removed on 2026-12-16).
- The native window's ties.
- The integrity wording tests enforce:
  - presence explanations;
  - write-only secret inputs;
  - "a model's judgment, not MROS's verification";
  - "changed outside MROS";
  - the spending ceilings on cards.

U1.1 updates `reuse-ledger.md` when token values change.

## 13. The decisions, in one list (none open since 2026-11-07)
Decided (2026-11-06): Design A; the name A.S.I.S.T., never implying that Harness² updates model
weights. The rest were open until U1.0; nothing in I1 depends on them.
1. The wordmark's style.
2. Default theme.
3. Font pair.
4. The human accent's value, within the color-difference test.
5. The color-difference test's thresholds.
6. The rail's grouping.
7. KaTeX.
8. The generative identity glyph.
9. Commissioning original illustrations, or drawing them in-house.

**Decided by you on 2026-11-07, in U1.0's questions (asked in three rounds):**
1. The wordmark: letter-spaced small caps in the serif.
2. The default theme: follows the system.
3. The fonts: Source Serif 4, Inter, JetBrains Mono (their download asked for at U1.1).
4. The human accent: the color-difference test decides, rose or leaf green.
5. The test's thresholds: as proposed.
6. The rail: grouped by work, and what isn't used is removed, each removal approved by you.
7. KaTeX: yes (its download asked for when it is added).
8. The identity glyph: included.
9. The empty-state drawings: drawn in-house, each approved by you.
