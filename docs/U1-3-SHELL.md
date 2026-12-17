# U1.3: the shell, navigation and docking, with its rules noted before the code

**Noted 2026-11-07, before any shell change** (`docs/U1-PLAN.md` § U1.3). U1-N3's identifier list
came first, alone (`18bb8e2`): it is read from a6622f1's files, so it can't check itself.

**The rule for every part:**
- Nothing that works today stops working.
- Routes, APIs and identifiers stay.
- Behavior changes only where the plan, an inventory fix or an approved removal says so, and
  each such change is named below.

## 1. The keyboard layer
One registry, `ui/src/shell/shortcuts.ts` (pure, unit-tested), and one listener in the shell.

| Keys | What it does | Where |
| --- | --- | --- |
| ⌘K | Opens the command palette | Everywhere, text fields and the terminal included |
| ⌘N | New Chat, in the open chat's project, else the first project. With no project it says "Create a project first" (SH-26) | Not while typing |
| ⌘W | Closes the open tab where the focus is: the dock's, else the side panel's | Not while typing. A browser keeps ⌘W for itself |
| ⌘B | Shows or hides the rail. While the rail is auto-hidden (a narrow window with the panel open), it shows the rail over the page until ⌘B, Esc or a navigation (SH-20, CH-3) | Not while typing |
| ⌘1–⌘5 | Moves the focus to the rail's group 1–5 (Research, Agents, Record, Workspace, System), showing the rail. It opens and creates nothing | Not while typing |
| ⇧⌘F, ⇧⌘A, ⇧⌘E, ⇧⌘D | Toggle the side panel's Files, Artifacts, Experiments and Research, as today | Chat routes; not while typing |
| ⇧⌘T | Toggles the dock's terminal, for the open chat's project | Chat routes; not while typing |
| Esc | Closes the inspector | Not in the terminal, not in a text field inside the inspector, and not while a dialog or the palette is open |
| J | Shows the inspector's raw JSON (U1.2) | Inside the inspector, not typing |

**My readings, recorded:**
- **Typing.** The inventory's fix (SH-20, CH-11) reads "no shortcut but ⌘K and Esc inside a text
  field or the terminal". Taken literally, Esc in the terminal would break vim, less and readline.
  So:
  - in a text field, only ⌘K and Esc work;
  - in the terminal, only ⌘K works, and Esc is input to the shell;
  - Esc in a text field inside the inspector doesn't close it, since that would drop a draft.
- **Only ⌘N writes,** and never while typing. No other shortcut creates, approves or spends
  anything.
- **⌘1–5 focus a group** rather than open a page, because Workspace's first entry, New Chat,
  creates a chat.
- **One Esc.** The shell's Esc ignores an event already handled, and any event from inside a
  dialog. U1.2's Dialog and the palette close themselves first, so one Esc never closes two things.
- **Everything advertised is wired.** Every shortcut named in a tip or in `aria-keyshortcuts`
  maps to a registered handler. SH-27 records the failure this prevents.
- **In the app's window:**
  - The window has no menu, so ⌘W and ⌘N reach the page. That is proven only after a rebuild
    you OK.
  - Until then the tests run in WebKit and say so.

## 2. The grouped rail
**The groups, in ⌘1–5 order:**
1. **Research:** Research Memory, Experiments.
2. **Agents:** Agent Control Center, Tasks, Harness Evolution.
3. **Record:** Activity.
4. **Workspace:** New Chat, and the projects with their chats.
5. **System:**
   - Compute, with Instances inside;
   - Environment;
   - Providers & Spending;
   - Settings;
   - Skills.

**Layout:**
- Research, Agents and Record sit at the top.
- Workspace's project list scrolls in the middle.
- System sits above the footer.
- Each group is a labelled list under a small-caps heading, inside `<nav aria-label="Main">`.

**Every entry keeps its accessible name,** but one: "Customize" becomes "Skills". That is a label
change only: the route stays `/customize` (U1-N3).

**The native window's ties:**
- The header keeps today's titlebar strip: the brand in a browser, the drag area in the window,
  and Hide sidebar.
- Nothing new goes in the 44 px strip beside the traffic lights.
- The groups add no background, so the rail stays transparent over the window's material.

**Inventory fixes:**
- **SH-45:** a project row's "+" now shows on keyboard focus too, not only on hover, so the keyboard
  reaches it.
- **SH-26:** New Chat with no project says "Create a project first: New project, under Projects."

**The Skills page (removals R1 and R2):**
- **Its content:** the catalog imported from `GET /api/skills`. That is each skill's name, files,
  description and unknown commands, and the catalog's import date and source.
- **Importing and equipping** stay on the Agent Control Center's Skill catalog card, which the page
  links to.
- **Removed:**
  - R1: the upload placeholder, "No skills yet." and "Skills uploaded here…";
  - R2: the LaTeX templates section.
- **Inventory:** their rows are ticked as removed, with your approval's date (2026-11-07).

## 3. Landmarks and skip links
- **One `<main id="main">`** holds the main area.
- **Two skip links,** first in the tab order and visible on focus:
  - "Skip to the content";
  - "Skip to the navigation", which shows the rail if it's hidden.

## 4. Breadcrumbs
**On every page:** at the top of the main area, a `<nav aria-label="Breadcrumb">` reads
group › page.
- With an inspector open, the inspected object's title is the last step.
- The current step carries `aria-current="page"`.
- Groups aren't pages, so their steps are plain text.

**On a chat:** the header reads Workspace › {project} › {chat}, and its `h1` stays the chat's title.

## 5. The inspector column
**One shell frame for every inspector:** Activity's, Tasks' and Research Memory's.
- It sits on the right.
- It resizes by its left edge, between 320 px and half the window.
- Its width is saved to `ui_state` as `inspectorWidth`.
- Each inspector keeps its accessible name and its `data-*` hooks.

**Every resize handle works by keyboard:** the rail's, the side panel's, the inspector's and the
dock's.
- Each is a focusable `role="separator"` with `aria-valuenow`, `aria-valuemin` and `aria-valuemax`.
- The arrow keys move it by 16 px, and Home and End take it to its limits.
- It saves on release, not on every move.

**Flat keys:** `ui_state` merges top-level keys only (`merged` in `src/api.rs`), so every saved size
is a key of its own. A nested object would replace its siblings.

## 6. The command palette (⌘K)
**The control:** U1.2's Dialog (focus trapped, Esc closes it, focus returns), with a combobox input
over a listbox. ↑ and ↓ move, and Enter opens.

**It only navigates.** It approves, denies, spends and starts nothing. An approval opens its card's
page, where presence applies.

**What it finds:**
- **Pages:** every rail entry, and Instances, each with its group.
- **The open project's panes,** and the dock's terminal.
- **Actions:**
  - New chat (as ⌘N);
  - New project;
  - show or hide the rail;
  - the theme: system, light or dark. That is a setting, not an authorization.
- **By name:** chats and projects, which are already loaded.
- **From two characters:**
  - tickets, from `/api/tickets?all=1&q=`;
  - research records, from `/api/research-memory?q=`;
  - experiments: the Experiment Explorer's own first page of `/api/experiments` (its newest 100),
    filtered in the page, because the API has no text search.
  - **Corrected while building:** this doc first said an older experiment could still be found by
    its id. It can't. The Explorer lists only that first page, and the API has no id filter, so an
    experiment past it can't be shown even by its id. Asked for one, the Explorer says so.
- **An id typed whole** opens its object.

**Opening an object:** its view's `?open=<id>`. That is an added query parameter, not a route
change, and Tasks, Research Memory and the Experiment Explorer read it.

**Quiet otherwise:** its server reads are GETs, waited 150 ms after typing, and made only while it is
open (I1-D3's quiet rule).

## 7. The bottom dock
**Where:** below the main area and the side panel.
- It resizes by its top edge.
- Its height, open state and open tab are flat keys: `dockHeight`, `dockOpen` and `dockTab`.
- **Its tabs:** "Terminal · {project}" and "Log · {experiment}". Each closes, and the dock closes
  with its last tab.

**The terminal moves here** from the side panel.
- **It opens from:**
  - the chat header's Terminal button;
  - ⇧⌘T;
  - the palette;
  - a `?pane=terminal` link, since saved last locations carry it.
- **Its project:** its tab and accessible name name the project, and it never changes project
  silently.
- **Closing it** ends its session, as closing the pane does today.
- **A behavior change:** it stays open while you navigate. Today, leaving the chat ends it.

**The run log moves here** from the Experiments pane. A card's Logs control, and a row's title, open
that experiment's runs and log in the dock.

**Inside the terminal:** no shortcut works but ⌘K. A regression test checks CH-11: ⌘B and ⇧⌘E typed
there leave its session running.

## 8. The native window's ties
- **The titlebar inset:**
  - The rail's header keeps the titlebar strip, and so does every page's top strip.
  - When the rail is hidden, the strip keeps the traffic lights' 82 px (5.125rem) inset, and
    nothing focusable sits in it.
- **The material:** with `mac-titlebar`, the rail's background stays transparent.
- **Messages:** exactly the six, checked by `identifiers.test.ts` against `app.rs`.
- **What the tests can show:** the window's look is checked in WebKit, with `__MROS_MAC_TITLEBAR__`
  set by an init script, and labelled simulated. The real window is checked only after a rebuild
  you OK.

## Tests, pre-registered
| Row | What is checked |
| --- | --- |
| **U1-N1** | Every journey's entry point is a rail entry, and ⌘K finds each by name. The entry points: J1, the Agent Control Center (then New objective); J2, Research Memory; J3, the Control Center, then Tasks; J4, Harness Evolution; J5, the Experiment Explorer; J6, Activity's "Since you were away" |
| **U1-N2** | **Keyboard-only walkthroughs in WebKit,** key presses only. **Journey 3:** ⌘2, the Agent Control Center, what needs you, a blocked ticket, its cause in the Task Explorer. **Journey 6:** ⌘3, Activity, "Since you were away", the restart, Mark as seen. **Where Journey 6 starts:** where I1 built it, Activity's "Since you were away" region, not home. The walkthrough says so |
| **U1-N3** | `tests/identifiers.test.ts` |
| **Shortcuts** | **Unit:** each key's mapping and the typing rule. **WebKit:** each shortcut works. In a text field, only ⌘K and Esc fire; in the terminal, only ⌘K, and its session survives ⌘B and ⇧⌘E. Esc defers to a dialog. ⌘N creates exactly one chat, and nothing while typing. ⌘1–5 create nothing |
| **Advertised means wired** | Every shortcut named in a `data-tip`, a `tip` or an `aria-keyshortcuts` in `src` maps to a registered handler |
| **Landmarks** | Exactly one `<main>`. The skip links are first in the tab order, visible on focus, and move the focus |
| **Resize** | Each handle works by keyboard: the arrows change `aria-valuenow`, and the saved size survives a reload. Two sizes changed in turn both survive |
| **Skills** | The page lists `GET /api/skills`' packages. None of R1's or R2's words remain |
| **The window's ties, simulated** | With `__MROS_MAC_TITLEBAR__` set: the rail's background is transparent, and nothing focusable is in the top strip's first 82 px while the rail is hidden |
| **axe** | No serious or critical violation on the shell, with the palette, an inspector and the dock open, in both themes |
| **Shell baselines** | **What:** the rail, the palette and the dock, in both themes. **How:** in the gallery, with seeded data and the fixed clock of U1.2's method. Shown to you, and committed once you approve them. **The method, noted before they're taken:** three gallery stories, each with its data seeded in the page and no server. **shell-rail:** Research Memory open, with two projects and three chats. **shell-palette:** the palette open, with nothing typed yet. **shell-dock:** a run's log tab open, showing a canned log of a few lines, with a terminal's tab behind it. The log's reads are answered in the story, the second one empty, as the server's would be, and the terminal's connection fails unseen behind its tab. They use U1.2's fixed clock (2026-11-07 12:00 UTC), UTC, en-US and WebKit at 1×, each at its story's bounds, matching pixel for pixel. They're kept only if three further runs match every one |

## Done when
- Every page is reachable by keyboard.
- Every journey's entry point is at most one step from the rail or ⌘K.
- The tests above pass.
- You approve the shell baselines.

**Done (2026-11-07),** in commits `18bb8e2` to `5cf3aa9`.
- **Built:**
  - the keyboard layer;
  - the grouped rail, with Skills (removals R1 and R2 made);
  - one `<main>` and the skip links;
  - one resizable inspector column, and every resize handle by keyboard;
  - the breadcrumbs;
  - the ⌘K palette, with `?open=<id>`;
  - the bottom dock, for the terminal and the run logs.
- **Tests:** every row above passes in WebKit.
  - They include U1-N1 and both U1-N2 walkthroughs.
  - Every page, chats included, is reached by keyboard.
  - axe passes with the palette, an inspector and the dock open, in both themes.
  - Each new test was mutation-checked. A mutant counted only once its build had succeeded: three
    first didn't compile, and were run again so they did.
- **The baselines:** you approved all six shell images, the rail's measured cost included.
- **Found and fixed at review:**
  - The rail squeezed the projects. Workspace now keeps at least 208 px, and the footer is one
    line.
  - The run log couldn't take the focus, and a plain `<pre>` carried a label. It is now a named,
    focusable region.
- **Proven in WebKit only, not in the app's window:** ⌘K, ⌘N, ⌘W and the titlebar's look (the look
  under a simulated `mac-titlebar`). The real window waits for a rebuild you OK, and `dist/MROS.app`
  isn't rebuilt.
- **A new start-up effect:** a dock tab left open when you quit reopens at the next start.
  - A terminal's tab starts a shell then, even if the last place you were wasn't a chat.
  - Before, only a saved `?pane=terminal` reopened a terminal.
- **How the walkthroughs were set up:**
  - Journey 6's seen marker is set through the API, to just before this MROS started.
  - Journey 3's walkthrough needs a search step, because Needs you's "N blocked tickets" opens
    Tasks unfiltered (noted for U1.4).
- **Behavior that changed, each named above or in the inventory:**
  - The run log left the Experiments pane, and its Back button went with it.
  - The terminal outlives navigation.
  - Resize handles save on release.
  - The footer is one line.
  - "Customize" is now "Skills".
  - R8 was made earlier, in U1.2.
- **No backend change:** `git diff a6622f1 -- src/ workers/` is empty (U1-N3).

**Order, a commit after each:**
1. the identifier list (done);
2. this doc;
3. the keyboard layer;
4. the rail, Skills and the landmarks;
5. the inspector column and the breadcrumbs;
6. the palette;
7. the dock;
8. the walkthroughs;
9. the baselines.
