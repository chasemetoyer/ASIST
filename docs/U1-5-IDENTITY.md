# U1.5: identity and illustration, its rules noted before the code

U1.5 gives the interface A.S.I.S.T.'s identity and its drawings, as the design system decided them
(`docs/ASIST-DESIGN-SYSTEM.md` §1, §8, §9) and the master plan names them (§1). It changes the
interface only: U1's no-backend rule holds (`git diff a6622f1 -- src/ workers/` stays empty).

## 1. Already decided
- **The name:** A.S.I.S.T. is the public name, and branding only. MROS stays the internal name of the
  binary, the data paths, the databases, the API routes, the environment variables and the event kinds.
  A rename of any of those would be a separate, approved migration.
- **The wordmark:** "A.S.I.S.T." in letter-spaced small caps in the serif (U1.0).
- **The long form**, "Autonomous Synthesis and Iterative Self-Training Lab", appears only together
  with its clarifying line: "In A.S.I.S.T., self-training means the lab revises its agents' working
  methods: their prompts, guardrails, skills and tool guidance. It never trains a model's weights."
- **No copy says Harness² "trains", "learns" or "fine-tunes".**
- **Agents:** the profile's name, and a monogram in the mono. No faces, no mascots.
- **Runs and experiments: the identity glyph** (U1.0: included).
  - A static 5×5 symmetric pattern, seeded by the config hash, from a simple cellular rule.
  - Decorative: shown only in headers and tabs, never with axes, never animated. It is labelled
    "identity glyph" for screen readers.
- **Empty states:** one original ink drawing, one sentence, one action, and never a fake example
  dataset. The drawings are drawn in-house, and you approve each one (U1.0).
- **Decoration never imitates data, and never animates idle** (the master plan's risk 11).

## 2. What U1.5 builds
1. **The name, where the interface names itself:**
   - the window's and the browser tab's title;
   - the rail's header: the wordmark replaces the "M" mark and "Metoyer Research OS";
   - the rail's footer: "A.S.I.S.T. {version}" in place of "MROS {version}".
   **Only there** (your answer, §4): the interface's other words keep "MROS" as the name of its
   engine acting ("MROS's own check", "the MROS window"), as the server's own messages do, and the
   About screen says so once.
2. **An About screen, Settings' last section** (your answer, §4): the wordmark, the long form with its
   clarifying line, the version, and one line saying that MROS is the internal name of its engine, its
   files and its API, so that's the name its own words use. It is the only place the long form
   appears. The rail's footer links to it.
3. **The identity glyph** (`IdentityGlyph`), for experiments and runs.
   - **Seed:** a 32-bit FNV-1a hash of the experiment's command and config, as canonical JSON (keys
     sorted). So two experiments with the same configuration share a glyph. It's decoration, so a
     collision only means two experiments look alike.
   - **Rule:** the hash's bits choose an elementary cellular rule and its first row of three cells. The
     rule grows five rows, and each row is mirrored to five cells, so the pattern is symmetric.
   - **Where:** an experiment's header in the Experiment Explorer, and the run log's header and its
     dock tab. Nowhere with axes or data. The dock tab sits in U1.3's approved dock baseline; if the
     glyph moves it, that baseline is retaken and shown to you old beside new.
4. **Agent monograms** (`Monogram`): two letters from the profile's name ("Novelty Analyst" is "NA"),
   in the mono, in a hairline square, beside the name and hidden from screen readers, since the name
   says it. **Where:** the Control Center's profile cards, a profile's panel, and a profile chat's
   header.
5. **The empty-state drawings:** one each for the empty states that stand for a whole view or pane:
   - Research Memory with no records;
   - the Experiment Explorer with no experiments;
   - the Task Explorer with no tickets;
   - Activity with no events;
   - Run history with no runs;
   - Skills with no catalog;
   - the Research pane with no objective;
   - a new chat;
   - an empty project's Files.

   Each is drawn as an SVG in the ink of the text (one stroke color, `currentColor`, so both themes
   work), at about 160 × 112 px, and hidden from screen readers: its sentence carries the meaning.
   **You approve each drawing before it's wired in.** One you decline is redrawn or left out, as you
   say. `EmptyState` gains an optional drawing; its sentence and action stay as they are.

6. **The app's icon, redrawn** (your answer, §4), in Design A's paper and ink. It's an original serif
   "A", drawn as a path, never set in someone else's font. It's drawn by `scripts/make-icon.swift`, so
   it changes only at the next rebuild, which still needs your OK and a backup first. You approve it
   at each size before it's committed.

## 3. Checks
- **Unit tests:**
  - the long form appears in one component only, the About screen, which holds its clarifying line;
  - no string in the interface says "trains", "learns" or "fine-tunes" of Harness² or of an agent;
  - the glyph is deterministic, symmetric and 5 × 5, and the same configuration gives the same glyph.
- **WebKit tests,** each with axe in both themes:
  - the title and the wordmark;
  - the About screen;
  - the glyph's place and its label;
  - the monograms;
  - each empty state's drawing, sentence and action.
- **Mutation testing,** one mutant per change tested, on the final code.
- **The changed pages' images,** before and after, and the drawings each on their own, all shown to
  you. U1.0's committed images stay as they are.
- **Nothing lost:** "Metoyer Research OS" and "MROS {version}" give way to the name, and each other
  change is explained.

## 4. Decided by you on 2026-11-07, asked before the code
1. **How far the name reaches: "Brand surfaces only".** About 130 strings in the interface's own words
   name MROS as the system acting, and the server's own messages do too, which U1 can't change. They
   keep "MROS" as the engine's name, and About explains it once.
2. **The app's icon: "Redraw it".** It takes effect at the next rebuild, at your OK.
3. **KaTeX: "When a view needs it".** It's added when a view first shows a formula, with its download
   asked then. U1.5 adds no dependency.
4. **The About screen: "Settings' last section",** with the footer's version linking to it.

## 5. Approved by you on 2026-11-07, before they were wired in
- **The nine drawings:** "Approve all nine".
- **The icon:** "Approve the icon". It takes effect at the next rebuild, at your OK.

## 6. Found while building U1.5
- **In U1's test runs, the Research pane's list fails whole.** It is outside U1: see inventory RP-6
  and "For you to decide, outside U1".
  - One objective whose mandate MROS can't read fails the whole list
    (`src/engine/research_plan.rs:1631-1643`). The test fixtures' synthetic objective names a
    mandate that was never written (`md_synthetic`).
  - Since U1.4's batch 1 added the sweep fixture to the reference run, its images of the Research
    pane show "mandate md_synthetic not found" where the pane's empty state belongs. U1.4's
    approved images show it too; it was missed at that review.
  - So U1.5 shows the pane's drawing against a list answered empty in flight: a mock, named so
    in the test and on the review page. Its real look waits for one of the two server fixes,
    which are yours to decide.
- **The footer's jump to About now keeps all of About in view.** A mutant that removed the jump
  survived the first run of the mutation tests. Its WebKit test could pass while Settings was still
  loading and short, with About briefly on screen.
  - That showed a real fault too. About was brought into view once, as Settings opened. A section
    above it whose data arrived later, inside the part on screen, then pushed it down. WebKit holds
    the visible part in place when content arrives above it, but not inside it. So About's heading
    was left near the bottom edge, with most of About below it.
  - Now it's brought into view again as each section's data arrives, and a second click on the
    footer scrolls again.
  - The test holds back in flight the thresholds' read, which only Settings makes: the real answer,
    1.5 s later. Then it checks that About's last line is fully in view and that the page was
    scrolled.
  - Both mutants of the jump fail it on every one of three runs: one with no jump, one that jumps
    only once. The unmutated code passes all three.

## 7. Approved by you on 2026-11-07, at U1.5's review
- **U1.5: "Approve U1.5".** You saw it on the review page: the baselines old beside new, the name
  before and after, About, the glyph, the monograms, every drawing in place (the mocks named so),
  the Research pane's error, and every page at U1.5's end.
- **The research list's server fix: "After U1's gate".** It will be its own approved change after
  U1.8: the fixtures write their mandate, and the list skips and marks an objective it can't read.
  Until then U1's backend diff stays empty.
