# U2.7: consistency across every page, its rules

Written before its code, under `docs/U2-PLAN.md` (79eaa65): presentation only, no server change, no new
package, nothing removed. It goes ahead on its own, as you asked (2026-11-09), and its review page comes when
it's done. Your app isn't rebuilt while you're away.

## 1. What differs today (read from the code, 2026-11-09)
- **The page template's second line,** the state in one line, is on six pages (the Overview, Harness Evolution,
  Providers & Spending, the Agent Control Center, Activity, Settings), each with its own margins. Tasks,
  Experiments, Research Memory, Compute, Run history (Instances), Environment and Skills have none.
- **Section headings:** every page's sections are 20 px (h2) with 16 px sub-sections, except Settings, whose
  sections are 24 px and its sub-sections 20 px.
- **Titles are on the design system's scale already:** 32 px on the pages (`PageHeader`, the Overview), 20 px
  on the four explorers (Tasks, Experiments, Research Memory, Activity), as U1.4 set them. They stay.

## 2. The rules
1. **One line of state on every page,** from one shared component: 16 px, in the text color, the same margins,
   right under the title (and its sentence, where it has one). A page with nothing to show yet says so in its
   empty state, which stands for its line, as today. Each line says the page's state from the reads the page
   already makes, in the server's words where it has them:
   - **Tasks:** the tickets it lists, by status, the blocked among them ("the 100 newest" when there are more).
   - **Experiments:** how many experiments, and their runs by status.
   - **Research Memory:** the records it lists, by kind ("the 100 newest" when there are more).
   - **Compute:** what runs now, and where new runs execute.
   - **Run history:** the runs it lists, by status.
   - **Environment:** how many variables, how many with a value stored.
   - **Skills:** how many skills in the catalog, and when it was imported (with none imported, its empty state).
2. **One heading scale:** a page's sections at 20 px and their sub-sections at 16 px, Settings included.
3. **Nothing else moves.** Titles, spacing between sections, rows and density stay as U1 made them.
4. **What you approved by hand stays as it is:** the Overview's line keeps its markup and its place (U2.1's
   images, approved by you). The lines U2.2 to U2.6 drew move to the shared component only where it draws them
   the same; any page whose image changes is listed with why.

## 3. Checks, registered before any code
- **Every page the rail opens, in both themes, at 100% and at 130%:**
  - its title at its scale (32 px on a page, 20 px on an explorer);
  - one line of state (or, with nothing to show, its empty state), 16 px, its left edge at the title's, within
    24 px under the title's block;
  - its section headings at 20 px and sub-sections at 16 px (Settings included);
  - nothing scrolls sideways.
- **Images:** against U2.6's reference run, the Overview's images are identical; any other page whose image
  changes is one of the pages this batch gives a line or a heading scale, or is listed with why.
- **Each new line's words** in unit tests, from reads at your store's volume (the counts are yours, the rows
  mocks).
- **Nothing lost; the tests** that read these pages open what they read, none weakened; axe and the focus walk;
  mutants, one per rule; a review page.

## 4. As built
- **As the rules say,** and:
- **The Overview's card headings keep their size:** they're its cards' headings, not page sections, as you
  approved them (U2.1), so the heading check skips the Overview. Its line keeps its markup.
- **The note that a page needs the MROS window** (Providers & Spending's, and each page's presence explanation)
  shows only outside the window, as in tests; between the title and the line, the check allows it. In your app,
  with the window, the line sits right under the title.
- **Harness Evolution's line** uses the shared component under another name: that page already has a component
  called `StateLine`, which reads its line's figures.
- **The explorers keep their sentence's spacing** while their line loads (a spacer in its place).
- **Each explorer's line holds its room while it loads,** "Reading …" in its place (two lines' room on Activity,
  Research Memory and Experiments, one on Tasks): the chain's first run found a click on Activity's "Needs you"
  missing it, as the line appeared above the filters and pushed them down (U2.5's line did this; the new lines
  would have too). The first run was stopped there and the chain run again.
