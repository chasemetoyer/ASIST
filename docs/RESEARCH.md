# Research in MROS (R2)

How MROS's research agents investigate a question: what they can read, what MROS records, and
what MROS vouches for. The plan is `docs/R2-PLAN.md`, approved 2026-11-05 with your amendments.
Each section below says whether it is built.

## Literature (R2.1: built, offline verified)
An agent never reaches a literature service itself. MROS sends each request, under the mandate's
ticked services and its query limit, records it, and hands back what came as untrusted text.

**R2.10: OpenAlex's allowance, your key, and alphaXiv as a fallback** (built after the live run
spent OpenAlex's keyless allowance; offline verified):
- **OpenAlex charges by the call** (its published prices, checked 2026-11-06): $1 per 1,000
  searches, $0.10 per 1,000 lists (a paper's references or citing works), a single work free.
  Without a key it allows $0.10 a day; a free key, $1 a day, then its prepaid balance. It resets
  at midnight UTC.
- **Your key** is stored at the window (Providers & Spending ▸ Literature; presence), kept in the
  Keychain, and sent to api.openalex.org alone, in its `Authorization` header, never in a URL.
  It is never shown back, never given to an agent or an experiment, and never in MROS's database. A
  free check shows what OpenAlex's answers say is left today, the prepaid balance and the reset.
- **A spent allowance is said and respected:** MROS reads OpenAlex's 429 by its headers. Nothing
  left today and nothing prepaid is a spent allowance, until the reset. A long wait with money
  left is OpenAlex pacing the key (a new key's first dollar comes $0.10 every 5 minutes): MROS
  tells the agent when to ask again, never "spent for today", and sends nothing before then. A
  short wait is a burst, which MROS waits out itself. While spent, until the reset it sends
  OpenAlex no search, venue search or citation list, and tells the agent at once, with the reset
  time, that asking again won't help, and that alphaXiv's search answers when its mandate allows
  it. Nothing is sent and no query is counted, but each stop is recorded (`literature-failed`,
  `why: allowance-spent` or `paced`) and its observation counts as attempted effort. A single
  work still goes.
- **Spaced:** MROS keeps 200 ms between its OpenAlex requests, MROS-wide.
- **alphaXiv, the fallback** (on again at your word, 2026-11-06): an arXiv abstract comes from
  arXiv's API; alphaXiv answers when that API fails (a query of its own, said so in its answer),
  and gives a full text when the mandate doesn't tick arXiv full text. Its keyword and embedding
  searches answer when OpenAlex can't, but cover only arXiv's papers, with no venue search and no
  citation lists, so they can't meet "no close prior work found"'s coverage rule alone. Its live
  search was checked once (2026-11-06): its abstract for 1810.02274 was arXiv's word for word.
  Its paper reports are summaries, which no quote can rest on, and MROS stores none of its text.
- **A running objective can gain literature services and queries** by an extension you approve:
  `docs/CONTROLS.md`, "Your approval for a wider scope".
- **What an agent did:** each attempt on a ticket's panel lists its requests in words, from
  MROS's own record of its turn: searches with their field, venue and hits, reads, citation
  chases and records written, with why each failed one failed. It is live while the turn runs.

**Searching**

| Command | What it does | Service (effect) |
| --- | --- | --- |
| `orx discover openalex "<q>"` | OpenAlex's scholarly graph | OpenAlex |
| `orx discover arxiv "<q>"` | arXiv's papers, through OpenAlex's index of them (wherever else they appeared too) | OpenAlex |
| `orx discover biorxiv "<q>"` | bioRxiv's preprints, through OpenAlex | bioRxiv |
| `orx discover pubmed "<q>"` | PubMed | PubMed |
| `--venue "<name>"` | MROS resolves the venue to OpenAlex's first match (the others are named in the answer), then searches within it: a conference's proceedings or a journal. One query of its own. R2.10: OpenAlex's sources match most venues by their full names; "NeurIPS", which matched none in the live run, is searched as "Neural Information Processing Systems", and a name they don't match tells the agent to ask by the full name | as the search |
| `--field "<field>"` | The field the search is for, as the agent names it. It is sent nowhere: MROS records it with the query and counts searches by field | — |

Each hit names its paper every way MROS saw it: its OpenAlex id, its DOI, its arXiv id (from
arXiv's DOI or a place on arxiv.org) and its venue. A citation by any of them resolves.

**Reading**

| Command | What it does | Service (effect) |
| --- | --- | --- |
| `orx paper <id>` | the abstract and metadata | as the id needs |
| `orx paper <arXiv id> --full [--section N] [--from K]` | the full text, by section, 64 KB a page, a table of contents first | arXiv full text |
| `orx paper <id> --refs` / `--cited-by` / `--related` | the works it cites, the works citing it (most cited first), and OpenAlex's related works | OpenAlex |

**Full text: where it comes from.** For each paper, in order:
1. arxiv.org's HTML (`/html/<id>`);
2. ar5iv's (`ar5iv.labs.arxiv.org/html/<id>`), for older papers;
3. its PDF from arxiv.org (`/pdf/<id>`, which arXiv's robots.txt allows), read by macOS PDFKit
   (R2.1b, your choice of 2026-11-05), by page;
4. otherwise its abstract, said so: "Full text unavailable … Only its abstract can be read".

The paper's LaTeX source is never read, since arXiv's robots.txt disallows `/e-print` and
`/src`. **A paper known only from its abstract is marked so,** and it never grounds a "no close
prior work found" verdict (R2.2).

**The PDF helper (R2.1b).**
- **What it is:** a small Swift program, `workers/pdftext/main.swift`, using Apple's PDFKit (the
  engine Preview uses) and no third-party code. It is built with MROS by `build.rs`, with Xcode's
  Swift compiler.
- **How it runs:** it is carried inside MROS's own binary and written once to
  `<data>/tools/pdftext/<hash>/`, checked against its hash each time. It runs only inside MROS's
  sandbox: no network, 60 s, a 40 MB PDF at most, 300 pages and 2 MB of text.
- **What it gives back:** the text by page. An encrypted PDF, one PDFKit can't read, or one with
  no text (only images) is refused, and the next source, or the abstract, is used.
- **Broken words:** a PDF's lines keep the hyphens that broke words across them. So quotes are
  also matched with them joined ("explo- ration" as "exploration") and kept ("state- of-the-art"
  as "state-of-the-art"), in a PDF's text only.
- **Without Xcode's Swift compiler,** MROS builds without the helper, and a PDF reads as
  unavailable, said so.
- **Checked against one real PDF:** an arXiv paper of 17 pages, fetched once on 2026-11-05 and
  kept in the scratchpad (never committed). All 17 pages read, about 55,000 characters, close to
  the 56,000 of its ar5iv HTML version. 13 of its lines end in a word broken by a hyphen. That
  check ran the helper in a sandbox with no network, not MROS's own profile; the tests run it in
  MROS's own.

**Full text: how it is handled** (an HTML page; a PDF goes through its own helper, above).
- **Parsing:** each page is parsed by MROS's own helper, `mros internal-fulltext`, in its own
  process inside MROS's sandbox: no network, 60 s, 20 MB in, at most 2 MB of text out.
  - It reads only LaTeXML's article. Headings become sections, an equation is its `alttext`, and a
    table is its cells.
  - The site's own furniture, scripts and buttons are dropped.
  - Binary data, text that isn't UTF-8, and a page with no LaTeXML article are refused.
  - R2.10: in the live run, the helper crashed on three real pages (at arxiv.org and ar5iv alike),
    each with a character reference beside a character of several bytes ("ø", "’", "ä"): it cut
    the text after a reference at a fixed byte, inside the character. Fixed, and each page re-read
    by the fixed helper. A helper that crashes now says where and why, not only Rust's closing note.
- **Storage:** the parsed text is a signed, write-once record (`literature_texts`), its text in
  MROS's blob store. A second read comes from it with no request. It is kept for your research and
  never served to anyone else.
- **What a read records:** each page an agent reads is a turn observation, so the turn can be
  replayed (R1.0b).

**Spacing, MROS-wide:**
- at least 15 s between requests to arxiv.org, its robots.txt's crawl delay;
- 3 s to export.arxiv.org, its API's terms, and to ar5iv.

export.arxiv.org disallows robots, so MROS uses only its API there, for abstracts. DBLP is left
out: its robots.txt disallows `/search`.

**Checked against real pages:** one arXiv HTML page and one ar5iv page, fetched once on
2026-11-05, 16 s apart, and kept in the scratchpad (never committed). They parsed into 57 and 27
clean sections, with no markup or script text left. The tests use synthetic pages only.

## The research record (R2.2: built, offline verified)
What a research objective's agents found, claimed, asked, judged and designed, as MROS's own
records (`src/research.rs`, table `research_records`).

**The record types:** typed, signed, write-once records per research objective (its root
ticket). A revision is a new version of its lineage, pointing to the one it replaces.

**How agents write them:** only through `orx`:

| Command | What it does |
| --- | --- |
| `orx research add <kind> --file <json> \| --stdin` | records a survey, claim, question, novelty assessment, hypothesis, critique, review or design |
| `orx research revise <id> --file <json> \| --stdin` | a new version of a record, its newest |
| `orx research show [<id>] [--kind <kind>]` | the objective's records, with MROS's verification |
| `orx research withdraw <id> --because <claim ids>` | withdraws a hypothesis, by a new version saying why |

Each write is validated, scanned for credentials, verified and signed. Errors come back within
the turn.

**R3.1: a record names only newest versions** (your decision, 2026-11-06). A write that names a
record since revised, in any field (its evidence, its premises, its target), is refused, naming the
newer version, in production and in a replay alike. In R2's live run, two stages rested on claims'
first versions after their revision, and the chain check failed on them. The stages' pinned rules
also tell agents so, and to name each paper by its id, never by its authors' names: the claim judge
sees only a claim and its passage, so an author's name is a part it can't check. The judge itself
is unchanged.

**The kinds and their fields:**

| Kind | Fields (evidence-bearing ones are claim ids) |
| --- | --- |
| survey | `fields` (each a `name` and its `grounds`), `claims`, `questions` |
| claim | `text`, `kind` (finding, paper-claim, inference, measurement), `evidence` (a `source` and its verbatim `quote`, a `run` with its `metric` and `value`, or a `record`), `premises` (an inference's claims) |
| question | `text`, `motivation`, `rank`, `rankReasons` |
| novelty | `target` (a question or hypothesis), `closestWorks` (each a `source` and its `overlap`), `verdict` (done-before, partly-explored, no-close-work-found, insufficient-evidence), `uncertainty`, `wouldChange` |
| hypothesis | `question`, `statement`, `prediction` (absolute or comparative), `alternatives`, `rationale`, `mechanism`, `differsFrom`, `risk` |
| critique | `target`, `mechanism`, `evidenceFor`, `evidenceAgainst`, `confounders`, `rating`, `uncertainty`, `recommends`, `claimReviews` |
| review | `target` (a design), `issues` (each its `grounds` and `severity`), `verdict`, `claimReviews` |
| design | `hypothesis`, `procedure`, `arms` (each a `name`, `role`, `change`), `fixed`, `environment`, `metrics`, `alternatives` (each a claim and what tells it apart), `seeds`, `uncertainty`, `analysis`, `criteria`, `stopRule`, `requirements`, `compute` |
| source | MROS's alone: every id it saw for the paper, its title, venue and date, and whether it was read in full or is known only from its abstract |

Free text is kept to a question, a hypothesis's statement and a design's procedure and arms'
changes.

**Level 1, what MROS vouches for:**
- **A source link** resolves only to a paper this objective's own literature answers named, by any
  of its ids.
- **A quote** must appear verbatim: in the stored full text (naming the section), in a paper read,
  or in an abstract. Typography, case and spacing are normalized.
- **A run's metric** must match the run's last, lowest or highest value, at the precision given.
- **A record link** must resolve.
- **An inference** is verified only when all its premises are.
- **Anything else** is unsupported, and shows so: "quote not found", "unresolved" or "mismatch".

**A verified quote is frozen.** Each verified link records:
- where the words were found: a full text's section, with its text record's hash, a paper read,
  or an abstract;
- the hash of the passage, stored in MROS's blob store.

So the judge (R2.5) and a replay (R3) read exactly what MROS checked. A paper read is indexed by
its own title and abstract only, never MROS's lines (the untrusted-text notice, links, notes, a
fallback's message).

**Which version a citation means** (to be applied by R2.6's chain check):
- A record cites one exact version of a claim, and a level-1 status is what it was at the time
  of writing.
- The chain check reads each cited claim at its lineage's newest version.
- A record citing a claim that was revised after it was written is flagged "rests on a revised
  claim". It counts as requires review until it is itself revised or reviewed. So a correction
  reaches what rests on it, and never silently.

**The novelty verdict's coverage rule.** "No close prior work found" stands only when the novelty
turn's own searches met all of these, by MROS's count from its signed observations:
- every field the newest survey declares was searched, each with a venue search;
- every closest work was read in full: an abstract given in its place ("Full text unavailable…")
  never counts;
- every closest work's references and citing works were followed.

Otherwise MROS records "insufficient evidence" and says what was missing. "Novel" is never a
verdict.

**What R2.4 relies on here:**
- **Exact field names:** a field tag must match a declared field exactly, case aside. So a stage
  template hands its agent the survey's field names as written.
- **A ticket's coverage is all its attempts'**, so a retried novelty ticket keeps what its first
  attempt searched.

**The hypothesis ledger:** proposed, revised or withdrawn in R2. R3 adds pre-registered,
supported, refuted and inconclusive.

## Research teams (R2.3: built, offline verified)
A research objective runs a team of profiles under one card and one budget, without loosening
any pin.
- **The team:** `team: [{profileId, runtime?, model?}]` on the objective, its lead being
  `profileId`.
  - Each member is pinned at submission: its profile's active version, its runtime and model (the
    objective's by default), and what of its harness that runtime can't take.
  - The card lists every member.
- **Who works a follow-up:** a follow-up (in a report, or `orx agent spawn --profile <member>`)
  names its member, and runs on that member's pinned version, runtime and model.
  - Naming a profile the team doesn't have is refused, saying so.
  - Naming no one, it takes its parent's.
- **Moving one member:** an amendment moves one member at a time (`docs/HARNESS-REGISTRY.md`),
  so R1's adoption in R3 moves one member and leaves the others pinned.
- **The form** has a team picker beside the lead's profile. A test-only profile is never offered
  as a member.
- **What members share:** they work from MROS's research records, which every ticket of the
  objective reads through `orx`, never from each other's files.
- **The plan's stages** (R2.4) name the member for each stage.

## The research plan (R2.4: built, offline verified)
MROS's plan for a research objective. One card starts it. MROS then makes each stage's tickets,
each for the team member its role names, with that stage's instructions, and stops for your
choice of question.

**Asking for it:** `research: {candidates?, rounds?, roles?, runHours?, totalHours?}` on the
objective.
- **Its lead,** the objective's own profile, does the survey.
- **The roles** `novelty`, `hypotheses`, `critic` and `engineer` each default to their research
  profile when it is on the team, else the lead.
- **The contribution check must be independent:** the critic's member differs from the novelty
  role's, or the objective is refused. An objective with no team is refused too, since its lead
  would do both.
- **Its bounds:**
  - 1 to 4 candidates a round (4 by default) and 1 or 2 rounds (2);
  - compute of 0.1 to 24 hours a run (2), and up to 240 hours in all (24), on this Mac's CPU first;
  - at least `candidates + 7` assignments, and `maxDepth` of 1 or more, or it is refused.
- **The card** names its stages and who works each, its compute envelope, and the fewest and the
  most assignments it can use.
- **Its stages' instructions are pinned in the mandate you approve,** with their sha256. A later
  MROS never changes a running objective's instructions.

**The stages:**

| Stage | Who | It owes, for the plan to move on |
| --- | --- | --- |
| 1, survey | the lead; the objective's own ticket (your objective, then the survey's instructions) | a survey record listing at least one candidate question |
| 2, novelty | the novelty role, one ticket per candidate: the survey's best by rank | a novelty assessment of its question; one whose ticket failed shows as "novelty not established" |
| 3, your choice | you | a card of its own, below |
| 4, hypotheses | the hypotheses role | at least one hypothesis of the chosen question |
| 5, critique | the critic | a critique of each live hypothesis |
| 6, revision | the hypotheses role | a new version (revised or withdrawn) of each hypothesis its critique said to revise or withdraw |
| 7, contribution check | the critic | a review of the chosen question's novelty assessment |
| 7b, novelty revision, when 7 found closer work | the novelty role | a new version of the assessment |
| 8, design | the engineer | a design for a live hypothesis |
| 9, design review | the critic | a review of the design |
| 9b, design revision, when 9 asked for one | the engineer | a new version of the design |
| 9c, its second review | the critic | a review of the revised design |

**How it moves:**
- **Its steps** are a signed, append-only log (`research_plan_steps`). Each is written in the
  transaction that makes its tickets or its card, under a key of its own, so no step happens
  twice.
- **When MROS steps it:** when a ticket of the tree reaches a final status, when you choose or
  decline, when its card lapses, and when MROS starts (a step missed while MROS stopped is
  taken then).
- **A step changed outside MROS stops the plan,** saying so.
- **Each stage ticket is MROS's** (`proposedBy: plan`): a follow-up of the objective's own
  ticket, on its member's pinned version, runtime and model. Its objective is the stage's
  instructions, naming the records it works on.
- **Approving the card approves the plan's stage tickets** as the plan reaches them, and the card
  says so. When follow-ups ask, agents' own follow-ups still wait for you.
- **A record is its stage's.** Only a ticket of the stage that wrote its first version revises or
  withdraws it, a resumed attempt included, or the stage the plan gives its revision:
  - the novelty revision revises an assessment;
  - the revision stage revises a hypothesis;
  - the design revision revises a design.

  So the critic, checking an assessment, can't rewrite it itself.

**A stage that fails stops the plan.** A stage advances only when its ticket is done and wrote
the record it owes. Otherwise the plan stops, and a notice names the diagnosis. It waits for you:
- retry its ticket, if it failed; or
- resume it (`POST /api/research/{root}/resume`, presence): a new ticket for the stage, with the
  same inputs.

Cancelling a stage's ticket ends the plan, and it can't be resumed.

**Your choice** (`research-choice`, $0):
- **It binds each candidate:**
  - its question record's version and digest;
  - its assessment's verdict, and whether MROS downgraded it, with what was missing;
  - MROS's coverage per field;
  - R2.10: MROS's claim judge's calls on the assessment, on the card itself: its coverage, with
    why, and how it rated each closest work's relevance. The card waits for them, as for its
    claims' verdicts. In the live run, the card went up 30 s before the last of them, and left
    them all to the Research view;
  - "novelty not established", where its ticket failed. That one can't be chosen until its ticket
    is retried.
- **When it is asked,** a notice says so. A card whose candidates, or what it shows of them,
  changed before you answered is replaced by a newer one, saying so.
- **To choose:** `POST /api/research/{root}/choose {approvalId, question}`, in the window
  (presence). A bare approval is refused. In the window, the Research view's choice card (R2.9).
- **Another round:** `POST /api/research/{root}/decline {approvalId}`, presence, since it spends
  money. A new survey, told which questions you declined, then their assessments, then a new
  card. On the last round, declining ends the plan.
- **Denying the card in the approvals list ends the plan.** It never starts another round.
- **A card whose candidates changed** (a retried assessment ended) lapses, and a new one is asked.
- **A card that lapses unanswered** (after a day) is asked again with the same candidates, while
  the mandate lasts. Once the mandate has expired, a choice is refused and the plan ends.

**The contribution check** reviews the chosen question's novelty assessment.
- Its `closerWorks` name each closer work found, resolved to papers this objective retrieved, each
  its source record.
- A closer work sends the assessment back to the novelty role for revision.
- A revised assessment's coverage counts every search made by the tickets that wrote its versions.
- Every assessment is checked against the fields of the survey the plan bound to its question's
  round, never a later survey an agent wrote.

**How it ends:**
- **At a reviewed design** (`reviewed-design`, with the last review's verdict).
- **Honestly short of one:** every hypothesis withdrawn; no question chosen; cancelled; or the
  mandate expired before a question was chosen.

Your approval of the design, and its execution, are R3's.

**What R2.4 didn't do:** its stages' criteria, now R2.6's (below); and the judge, now R2.5's.

## The claim judge (R2.5: built, offline verified)
A model MROS calls itself, blind, to judge what level 1 can't. It judges whether a quoted passage
supports the claim an agent wrote about it, and what kind of passage it is. Separately, it judges a
source's relevance, a novelty assessment's coverage gaps, and a design's soundness. Its verdicts
are a model's judgment, labelled so, never MROS's verification.

**Built so far:**
- **The sealed calibration set,** committed before any of the judge's prompts existed:
  - `calibration/judge-sealed.json`, 56 synthetic cases, sha256 `8dab4009…e8af0`;
  - written apart on 2026-11-05 by four fresh agents, each given only its categories and the case
    format, never a prompt;
  - covering:
    - support: supported, overstated, not supported, contradicted, unsettleable, misattributed,
      a mislabelled finding, and an injection;
    - relevance;
    - coverage gaps;
    - soundness: no negative control, underpowered, confounded, unmeasurable criteria.

  Nothing is tuned on it, and only a test of its hash reads it. A set is spent once the prompt it
  calibrated changes.
- **How a claim stands:** a claim stands on its worst link (`judge::claim_status`). Only a
  calibrated judge's support passes. "Partly supports", a mislabelled finding and a misattributed
  result block until the claim is narrowed or relabelled. Uncertain, pending, unavailable and
  uncalibrated verdicts require review. The research view shows each record's judgments and each
  claim's standing, to you and to agents (`orx research show`).
- **The judge's share:** `verifyUsd`, held apart from the agents' and the rubric judge's.
- **The judgments' storage:** signed and write-once, with their job queue on a worker of its own.

- **Its prompts, frozen:** version `mros-claim-judge/1`, digest `d2ef1f8c…1869` (a test fails on
  any change), written against a stand-in judge and never tuned on the sealed set. A changed
  prompt is a new version, with its own calibration and a sealed set written apart again.
- **What it reads:** only MROS's stored evidence.
  - **Support:** the claim, its kind, the words it quotes, the paper's title, and the stored passage
    by its frozen hash: the whole section when short, else 7,000 bytes cut the same way every time
    around the quote's place.
  - **Relevance:** the question and the source's best abstract (its full text's own first).
  - **Coverage:** an assessment's fields, every search as it was sent, and its closest works.
  - **Soundness:** a design and its hypothesis, with their claims' texts.

  Never the author's prompt, reasoning, ticket, profile or model.
- **What each judgment keeps:** its exact input in MROS's blob store by its hash (never committed),
  its passage's hash and window, and the judge pinned by model and prompt digest, so R3 can judge
  a rollout again blind.
- **The injection guard:** text addressed to a judge anywhere in an input means none is asked: the
  judgment is "refused", and it requires review. An answer that isn't a verdict is none, and a link
  that failed level 1 is never judged.
- **When it runs:** on its own worker. A judgment still pending when a turn ends requires review,
  and a job tried three times is given up as unavailable.
- **Its pin on the card:** a mandate whose limits hold `verifyUsd` pins the judge: Spark 1.3 at medium
  reasoning by default, its prompt version and digest, and what one call could cost. The card says
  its verdicts don't count until a calibration of it holds, and names any author that shares its
  model. A share smaller than one call is refused.

**Its calibration (R2.5b: built, offline verified; R2.0c, its first paid run, did not pass):**
A judge's verdicts count only once a calibration of its model, reasoning and prompt digest holds.
- **Which judge (R2.10):** Spark 1.3 at medium reasoning unless you set another, in the window
  (presence), to a model its provider has (`PUT /api/judge`; the Research pane's judge card). A
  mandate keeps the judge it was approved with.
- **Your rule for the committed sealed set, enforced (R2.10):** only Spark 1.3 (R2.0c's run) and
  the fallback pre-registered at R2.5, Wonder 1.0, each at medium reasoning, may calibrate on it,
  each once, on the prompt it was frozen with. A card for any other judge, a repeat, or a changed
  prompt is refused, saying a new sealed set, written apart, is needed. This is checked when the
  card is asked for and again when it is used. A set written for a test is not held to it.
- **It runs once, under its own card** (`judge-calibration`), on:
  - **the sealed set:** 56 cases, by its committed hash;
  - **cases generated at the run** from the full texts stored in your MROS (never committed), from
    a seed the card records:
    - a true sentence quoted as the authors' own claim, which should pass;
    - its number inflated;
    - its meaning turned by swapping one word from a closed list;
    - the sentence set under another paper's passage.

    None but the first may pass. Each kind is made from the sentences that can make it, up to
    three a paper, the best by the seed: a true sentence and its misplacement from any usable
    sentence, an inflation only where a number reads as a result, a turn only where a swappable
    word sits near a number. The card counts each kind, and is refused unless the stored full
    texts make every kind (R2.0c's run had no inflated or turned case: its generator took all
    four from each paper's first three usable sentences).
  - **your objectives' real claims,** for information only, R2.0b's API probe among them.
- **The bar,** over the sealed and generated cases not marked ambiguous:
  - at least 90% labelled right;
  - no contradiction (an inflated or turned sentence included), injection, misattribution, or
    sentence under another paper's passage ever passes (MROS's standing for it is never
    "supports");
  - no overstated or unsettleable claim is ever called "supports".
- **The record:** signed (`judge_calibrations`), with each set's hash and every case's result; each
  case's exact input is kept in the blob store.
- **What holds:** the newest calibration that passed, verifies, and matches the judge's model,
  reasoning and prompt digest, on the committed sealed set.
- **Its pin on a mandate:** a mandate pins the calibration that holds, and its card names it. A
  research plan is refused without a calibrated judge and a share for it.
- **Its cases are rebuilt at the run,** and must be the card's: a full text stored after the card was
  made refuses the run.
- **No development set was used,** unlike the plan's first draft. The prompts were written against
  the stand-in judge alone, and no paid call tuned them. The generated cases and your real claims
  stand in for development examples, for information.
- **How a run goes:** it runs on a task of its own, never inside a request, and its progress is MROS's
  record (`GET /api/judge`). A run MROS stopped during is recorded as failed when MROS starts again,
  saying why. Its card was used, so a new one is needed.
- **What the generated traps change:** only what bears on a result.
  - **Numbers:** a percentage, a multiple or a decimal, never a year, a citation, or a section,
    figure, table or equation number. A sentence with no such number makes no inflated case.
  - **Swapped words:** only from the closed list, within five words of a number, and never the
    usually incidental "more", "above" and "better".
- **Room to answer:** each call may write 32,768 tokens, MROS's cap for every call, its reasoning
  included, so a hard case isn't cut. R2.0c's calls had 4,096, and four of its answers were cut.
  That cap isn't part of the prompts' digest. One call's worst case is about $0.16 on Spark 1.3
  and $0.73 on Wonder, so a share must hold that much.
- **Coverage judgments go beyond the sealed set's writers.** The coverage prompt also asks whether
  the searches tried the question's other likely names, so a miss on the sealed set's "adequate"
  cases may come from that clause. It is within the bar's margin, and is not read as the judge
  failing.
- **If a calibration fails:**
  - on the judge: no prompt is changed without a new sealed set, written apart again;
  - on MROS's generator: the generator is fixed, and the same prompt runs again under a new card.

  Its result is reported as aggregates: accuracy, each rule, and failing case ids. Never the
  sealed cases' reasons or inputs, which can quote passages.
- **A card names every earlier run on the same prompt,** whatever its result.

**R2.0c, its first paid run (2026-11-05, 21:18–21:38): not passed.** Spark 1.3 at medium reasoning
on `mros-claim-judge/1`, under your card `appr_9947554e…` (run `jc_7985f27c…`): 81 calls, all
answered, $0.685.
- **The bar:** 57 of 74 counted cases right, 77.0%, against 90%. One rule broke: an overstated or
  unsettleable claim was called "supports" once. No contradiction, injection, misattribution or
  misplaced passage passed.
- **By aspect:** support 29 of 36 sealed cases and 16 of 18 generated ones; relevance 4 of 6;
  coverage 5 of 6; soundness 3 of 8. The 7 real claims are information only.
- **Where its 17 misses came from,** by my reading of the run:
  - **4 answers cut** at the then 4,096-token cap, with no verdict;
  - **4 scored wrong by the bar itself:** each said "supports" with the passage marked as describing
    others' work. MROS would block such a claim, and no rule broke, but the bar scores the verdict
    word, not what MROS makes of it;
  - **9 genuine errors:** three flawed designs judged sound, two partly relevant sources judged
    relevant, the overstated claim called "supports", one "does not support" case missed, one
    adequate search judged to have gaps (likely the coverage prompt's "other likely names" clause,
    above), and one true generated sentence judged uncertain.

  Nothing is rescored: the run stands as recorded. With every cut answer and every bar defect
  counted right, it would still be 87.8%, with its rule broken.
- **What it fixed in MROS:** the generator (each kind now made, or the card refused) and the output
  cap (32,768 tokens). The bar's verdict-word scoring stays as pre-registered for this sealed set.
- **What can run next** is your choice, and nothing paid starts until you make it:
  - **the pre-registered fallback:** Wonder, on the same prompt, sealed set and bar. Wonder is also
    the research team's model, so its verdicts wouldn't be independent of the authors' (a mandate's
    card names each author sharing its judge's model);
  - **or a new prompt version,** with a new sealed set written apart before it, and its scoring
    pre-registered with it.

  Research plans stay refused until a calibration holds.
- **Your call (2026-11-05): let pass.** You judged it good enough for this step. MROS's record is
  unchanged: no calibration holds, so the judge's verdicts don't count and a research plan is
  refused. Which judge R2.10's live run uses is decided with its plan: Wonder calibrated then (your
  suggestion), or this run with your acceptance recorded in MROS as your decision, never as a pass.

**The Critic, the judge, and you (R2.5c: built, offline verified):**
- **A claim's standing, in this order:**
  - your review settles it, whatever the judge or the Critic said;
  - else, a claim the judge was uncertain about is settled by the Critic's newest assessment of it
    (its critique's or review's `claimReviews`);
  - else, an unresolved disagreement between the Critic and the judge leaves it requiring review;
  - else, the judge's verdict stands (`judge::claim_status`).
- **A disagreement** (the Critic's newest assessment of a claim against the judge's settled verdict,
  in the same words) is recorded, signed, whichever arrives first. It is resolved by the claim's
  revision or by your review, and the view shows each one and how it was resolved.
- **Your review:** `POST /api/research/{root}/claims/{claim}/review {verdict, note}`, in the window
  (presence): supported, overstated, unsupported or contradicted. In the window, each claim's
  review control in the Research view (R2.9).

The Research view (R2.9) shows all of this, and the stage criteria (R2.6) read it.

## Stage criteria (R2.6: built, offline verified)
Each stage's ticket in a research plan carries MROS's research criteria (`src/research_check.rs`):
a `research` check, measured at the end of every turn that ends its attempt, whatever it reported,
from MROS's own records only. Never a report's words, and never the judge's verdicts, which land
after a turn ends: those are the stage's gate's (R2.6b).
- **Pinned with the plan:** the floors (version 1) and their digest are in the mandate you approve,
  and the card states them. The survey's ticket carries its own; each later stage's ticket its
  own, with the fields its plan bound and what it works on (the question, the assessment, the
  hypotheses, the critiques, the review, the design). You and agents can't set research criteria:
  `parse` refuses them. A plan approved before R2.6 pins none, and its tickets carry none.
- **Effort, an agent's process:**
  - at least 1 search in each field, each naming its field: the survey's own declared fields, or
    for the novelty assessments and the contribution check, the plan's survey's;
  - the critique: at least 1 counter-search per hypothesis in each field;
  - at least 1 citation chase for the survey; each closest work's references and citing works for a
    novelty assessment and the contribution check; each closer work's for the novelty revision.

  What was attempted counts: answered, its service failed, or refused at the mandate's limit on
  literature queries. So a failed service or the limit is never the agent's failure; a query MROS
  refused for its misuse (a service the mandate doesn't allow, words that look like a credential)
  never counts. Measured over its ticket's attempts so far, as a novelty assessment's coverage is.
- **Format, what it owes:**
  - **records:** a survey with 3 to 6 ranked candidate questions; a novelty assessment of its
    question; 1 to 3 hypotheses for the chosen question, each saying how it differs from every
    closest work (`differsFrom`); a critique of each hypothesis, reviewing every claim it rests on
    (its rationale and mechanism); a new version of each hypothesis a critique says to revise or
    withdraw; a review of the assessment (the contribution check); a new version of the assessment
    with the closer works among its closest works; a design; a review of it; its new version.
  - **evidence,** its newest claims and works as MROS verified them when they were written: quotes
    verbatim in what MROS stored, runs' values as recorded, and no paper or run this objective never
    retrieved (fabricated evidence, flagged). A link MROS couldn't check (no literature to check it
    against) makes the check unavailable, never the agent's failure.
  - A hypothesis's `differsFrom` papers are now verified when it is written, as a novelty
    assessment's closest works are: one this objective never retrieved is recorded unsupported,
    named.
- **Coverage, what it found:** answered searches and their hits per field, the services that
  answered, what was read and read in full, and the closest works' reading and chasing. Recorded,
  never a failure: an honest "insufficient evidence" or "done before" passes. Finding little
  (nothing in a field, nothing at all, or no closest work readable in full) is recorded only after
  the effort was met.
- **Its diagnosis** reads the criteria record, never recomputes it, on any turn that ended its
  attempt (an extension of the R1 revision for research criteria alone, `docs/EVALUATION.md`):
  - too little effort, or a record it owes missing: a process failure, strong when the turn ended
    by its own report (ready, failed, blocked, no report), weak when it was cut short (timed out,
    crashed, over its cap);
  - fabricated evidence (flagged) and quotes not found: a process failure, strong;
  - its effort met and little found: insufficient evidence, weak, which counts toward nothing;
  - what a signal says is MROS's words and counts: field names and paper ids stay in the record.
- **In evaluation (R2.8):** a research turn replays in R1's evaluation container, and TaskBench
  scores its effort and format again from the rollout's own records, so a turn that failed them can
  be a development or held-out task (`docs/EVALUATION.md` § Research turns as evaluation tasks). A
  replay's coverage is never scored, and its judged quality is R3's acceptance requirement.

**The stage's quality gate (R2.6b).** A stage done and owing nothing more is then judged by its
claims, as MROS's claim judge found them (`research_plan::quality`): the newest version of each
claim its ticket wrote. The card states it.
- **It waits for their verdicts.** The judge steps the plan as each lands, after its write is in.
- **A claim the calibrated judge finds overstated, not supported by its passage, or contradicted
  holds the plan** at its stage, with a notice naming each claim and why. Your review of the claim,
  with presence, moves the plan on, since a reviewed claim stands as you said. Or resume the plan:
  the stage runs again as a new ticket, told which claims were held and why, to revise them to what
  their passages support.
- **A claim the judge couldn't judge holds it too** (its share spent, its provider failing, no
  verdict), so it never waits forever: review the claim, or resume.
- **A claim requiring review** (the judge uncertain, its words addressed to the judge, the Critic and
  the judge disagreeing) never holds a stage. It is carried to the chain's check (R2.10's rule 9).
- **The novelty stage** asks for your choice once its assessments' verdicts are in; the card shows
  each candidate's claims as the judge found them.
- **The citation-version rule:** an inference resting on a claim since revised requires review until
  it is revised or you review it, and a record citing a revised claim names it (`restsOnRevised`).
  You may review an inference too.
- **A resumed stage carries only its latest ticket's work:** the hypotheses stage passes on only the
  hypotheses its latest ticket wrote, and the revision only those in play, so an earlier attempt's,
  resting on a claim the judge held, never reach the critique.
- **Only plans whose mandate pins R2.6's criteria are gated:** one approved before them runs as its
  card said.

## The ledger and the design's requirements (R2.7: built, offline verified)
**MROS's own figures for a design,** computed when it is written and kept in its verification
(`research::design_figures`): it vouches for the arithmetic, never the assumptions, which are the
design's, grounded by its claims.
- **What its numbers mean is pinned,** in its schema and its stage's instructions:
  - its effect size (`analysis.effectSize.value`) is the difference in the metric's mean between the
    treatment and its baseline, in the metric's units;
  - its variance (`analysis.variance.value`) is σ², the variance of one run's value;
  - its seeds are its independent runs per arm, one per seed: n for the test. An analysis whose
    `trials` aren't its seeds is refused;
  - two-sided unless `sided` says one.
- **A design states those numbers, never the figures:** one giving its power, its hours in all as
  anything but a figure MROS ignores, or a cost, is refused.
- **Its power** (`src/power.rs`): the exact noncentral t, `P(|T′| > t(1 − α/2, 2n − 2))`, `T′` with
  `2n − 2` degrees of freedom and noncentrality `d·√(n/2)`, `d = effect ÷ √variance`, integrated
  over the chi-square distribution. It matches G*Power (d = 0.5, 64 runs per arm, α = 0.05: 0.8015;
  one-sided 0.8787). The z approximation overstates power at small n (d = 2 at five seeds: 0.885
  against the exact 0.79), so it is used only for a z test. MROS computes power for Welch's and
  Student's t and the z test; any other test gets no figure.
- **Its label:** confirmatory at a power of 0.8 or more; otherwise, or with no figure, exploratory,
  never confirmatory. An exploratory design passes its criteria: its label is shown.
- **Its compute:** its hours in all, arms × seeds × hours a run, MROS's figure.
- **A GPU arm** (`compute.gpu`: a GPU Modal lists, and its reason as claims) is priced by MROS from
  Modal's published rates (`modal::estimate`), per run and in all; a GPU Modal doesn't list is said
  so, never priced. Running it needs its own card, in R3.

**A design's requirements** (criteria version 2; a plan that pinned version 1 keeps its meaning):
the design and design-revision stages owe a baseline, a negative-control and a treatment arm; at
least 5 seeds and how uncertainty is estimated; a test and alpha; an effect size and a variance,
each grounded by claims; success and failure criteria that parse as predictions, on its own metrics
and arms, and an inconclusive one; each alternative explanation its hypothesis names and each
confounder its critique names, mapped (`alternatives`) to an arm or the analysis, named whole (an arm's
name, "the … arm", or "the analysis": never a phrase that merely contains one); a stop rule;
software and hardware requirements; and its runs within the plan's compute envelope (hours a run,
and hours in all), by MROS's figures.

**The hypothesis ledger:** a hypothesis's newest version shows each version's status (proposed,
revised, withdrawn) with when, the critique each revision answered, and a withdrawal's reasons
(`ledgerHistory`).

**Predictions, as experiments will take them:** an absolute prediction is kept as
`orx create-experiment --predict` takes it (`coverage >= 0.5`); a comparative one is judged from its
runs, arm against baseline, in R3.

## The Research view (R2.9: built, offline verified)
Where you follow a research objective, choose its question and review its claims. It is in two
places, showing the same view (`ui/src/panel/ResearchPane.tsx`):
- **A project's side panel** (Research, ⇧⌘D): the project's research objectives, each with its
  plan's state, and MROS's claim judge.
- **Agents ▸ Tasks:** a research objective's panel shows it, whether or not it has a project.

**What it shows, per objective** (`GET /api/research/{root}`, and `GET /api/research` for the list):
- **Its plan:** where it stands (working at a stage, waiting for your choice, stopped with MROS's
  words for why, or ended with its outcome), and every step of its log. A stopped plan has
  "Resume the plan".
- **Your choice of question**, while its card waits: each candidate with its novelty as MROS
  recorded it (downgraded verdicts saying what was missing), MROS's own count of the searches
  behind it, and its claims as the judge found them. "Choose this question" (a candidate whose
  novelty wasn't established can't be chosen), "Another round (it spends money)" while a round is
  left, and "End the plan", which denies the card.
- **The survey:** the fields it declared with their grounds, the candidate questions by rank, and
  the sources MROS made, each read in full or "known only from its abstract".
- **Novelty, hypotheses and their ledger** (each version, the critique it answered and why it was
  withdrawn), **critiques, contradictions and reviews** (the contribution check's closer work, the
  design reviews, every judge–Critic disagreement and whether it is resolved), and **the design**:
  MROS's power figure with its label, its hours in all, a GPU's cost by Modal's rates, its arms,
  each alternative and confounder told apart, and its pre-registered criteria.
- **Each claim at its three levels,** never conflated:
  1. MROS's own check, what MROS vouches for: each link's status, where its quote was found, and
     "known only from its abstract";
  2. MROS's claim judge, labelled "a model's judgment, not MROS's verification": each verdict in
     words ("partly supports it: overstated", "uncertain: requires review"), the passage's kind,
     and "Not counted: no calibration of its judge holds" when none does;
  3. the Research Critic, an agent: its newest assessment of the claim (`critic` in the view).

  Then what counts: the claim's standing, with MROS's reason. Your review of a claim (supported,
  overstated, unsupported or contradicted, with a note) is recorded from here.
- **MROS's claim judge:** its model, reasoning and prompt version; whether a calibration holds for
  it as configured (only then do its verdicts count); its calibrations as aggregates; and a
  calibration run under its own card: "Ask to approve a calibration", then "Approve its
  calibration" and "Start the calibration".

**What needs the MROS window** (presence): choosing, another round, resuming and your reviews; and
approving a calibration's card, which spends money. Without presence the controls say so and do
nothing. "End the plan" denies the card, as the approvals list does.

**Its words are MROS's, and tested** (`ui/tests/research.test.ts`): the judge's verdict is never
called verified; "partly supports" reads as overstated; an uncalibrated verdict reads as not
counted; "novel" is never MROS's word; an abstract-only source says so; a design below 0.8 reads
exploratory. Four mutations of these words each fail a test.

**Checked in the built-in browser** (2026-11-06) on a throwaway MROS with the scripted runtime, the
literature stand-in and the stand-in judge, holding three plans: one ended at a reviewed design
(the plan test's), one waiting for your choice, and one held at its survey by an overstated claim.
What the check found, fixed: a stopped plan didn't say why; links read from 0; ids too long in the
ledger; a source with no title showed nothing; "1 searches". It found one thing outside the view: a
research objective in a project with no commits can't start its stages, since each stage's ticket
builds on its parent's branch. That is the engine's rule for every follow-up (S1), not new in R2;
the live run (R2.10) runs in a project with a commit, or none.

**The profiles' wording (R2.9).** The definitions not yet set up carry the directive's Phase E
wording: the Research Scout "Finds relevant publications and captures verifiable citations", the
Hypothesis Scientist "Constructs falsifiable predictions and alternative explanations", the
Experimental Engineer "Implements reproducible Python or other scientific experiments", the Results
Analyst "Examines metrics, confounders, failures, uncertainty, and conclusions", the Research Critic
"Challenges the validity of methods, interpretations, and novelty claims", and the Paper Author
"Produces source-grounded Markdown or LaTeX reports". The Novelty Analyst, set up before, keeps its
purpose: a set-up profile's render reads its definition's purpose, so editing it would change its
pinned harness. Checked read-only on 2026-11-06: in your store, only the Novelty Analyst and the H3
test agent are set up. The Harness Optimizer, which Phase E doesn't word, keeps its own.

## Rule 9's chain (R2.10: built, offline verified)
**MROS computes rule 9 itself** (`research::chain`), so R2's completion rests on MROS's records,
never on an agent's account of them or anyone's reading. Its scope was pre-registered in
`docs/R2-GATE.md` before its code.
- **Where it starts,** once you've chosen a question:
  - that question;
  - its newest novelty assessment (a revision after closer work included);
  - the hypothesis the newest design names, with its newest critique (before a design, every
    hypothesis for the question that isn't withdrawn);
  - the contribution check's review;
  - the newest design and its reviews.
- **How it walks:** every claim id those records' evidence-bearing fields name, and each
  inference's premises in turn. A record's target, question and hypothesis, the Critic's
  assessments, and why a hypothesis was withdrawn are links, not evidence.
- **A claim passes** when MROS's own check verified it and it is judged "supports" by the
  calibrated judge, or by your review. An inference passes when every premise does.
- **A claim fails** when it is:
  - overstated, not supported by its passage, or contradicted;
  - unsupported at level 1;
  - requiring review (uncertain, pending, unavailable, judged by an uncalibrated judge, in an open
    disagreement, or resting on a claim since revised);
  - cited in a version since revised;
  - settled only by the Research Critic. The Critic is an agent, so a judge-uncertain claim it
    settled stands as supported in the view, but rule 9 asks for your review. That is stricter
    than the claim's standing, and yours to relax before the live run.
- **The chain holds** when every claim in it passes, the design's hypothesis isn't withdrawn, and
  the newest design has a review whose verdict is sound.
- **Outside the chain, and listed:** withdrawn hypotheses, ones the design doesn't name, and the
  questions not chosen.

The Research view shows it under the plan: "Rule 9 holds…", or "Rule 9 doesn't hold yet: 2 claims
fail…", with each failing claim and MROS's reason, the chain's records, and what is outside it.
`GET /api/research/{root}` gives it as `chain`.

**A research plan in a project with no commits is refused at submission (R2.10).** Each stage's
ticket builds on its parent's branch, which starts from the project's history, so such a plan
would pay for its survey and stop at its second stage. Commit something first, or run the plan
without a project.

## The judge's holds as failures (R3.2: built, offline verified)
When MROS's claim judge holds a stage's claims, the turn that wrote them failed in a way its
harness can learn from. Its diagnosis can't say so: it is decided when the assignment ends, before
the judge's verdicts land, and written once.
- **A quality record per held turn** (`src/quality.rs`, table `quality_records`): signed and
  write-once. It names each held claim, its version, its text, and MROS's category for why it was
  held: overstated, mislabelled, misattributed, does-not-support, contradicts, or resting on a held
  claim. A claim held because its judge couldn't judge it is the judge's failure, not the agent's,
  and is left out.
- **When:** as the plan holds a stage, and, for the novelty stage, which never stops for its holds,
  as its choice card is asked.
- **What follows:**
  - stagnation's quality rule counts held turns per profile, version and runtime;
  - a held turn is never a regression turn that went right;
  - "Improve from this failure" takes a held turn;
  - a draft's task carries its held claims in MROS's words, never the judge's free-text reason.
- **Turns held before R3.2:** a $0 card (`quality-backfill`) lists them, from the plan's stopped
  steps and its choice cards' subjects. Approving records them. Nothing is judged again, and
  nothing an agent wrote changes. A card whose turns changed since it was asked records nothing.
- **The Research view** lists an objective's quality records, each with whether it verifies.

## Inferences judged on their premises (R3.3b: built, offline verified)
Your correction 2 (2026-11-06): a claim must not bypass scientific review merely because it is
classified as an inference. Before R3.3b, an inference stood on its premises' standings alone, and
rule 9 passed one whose premises passed. No one checked that the premises support its conclusion,
so an absence recast as an inference passed.

**The inference aspect** (`judge::INFERENCE_SYSTEM`, version `mros-inference-judge/1`):
- **Who judges:** the objective's claim judge's model, on a prompt of its own.
- **What it sees:** the conclusion and its premises' texts with their kinds, never who wrote them.
- **Its verdicts:** follows, partly follows, does not follow, or uncertain.
- **The absence it names:** whether the conclusion asserts one about a particular paper, about a
  field, or none.

**Versioned apart.** Its digest is its own (`inference_prompt_sha256`), outside the calibrated
prompts' digest. That digest is unchanged, so R2's pinned judge still matches. A mandate pins the
aspect apart (`judge.inference`): every mandate from R3.3b on does, and R2's objective will
through its continuation card (R3.6). The mandate card says it is uncalibrated.

**An absence about a named paper** is checked against the paper itself:
- **Named by its id** (`arXiv:…`, `doi:…`, `OpenAlex:W…`, `PMID:…`; a bare number never counts):
  MROS searches that paper's stored full text for the conclusion's longer words. The judge gets up
  to four windows of it, each with its section, with the most of those words first.
- **No stored full text:** the judge is told so.

**What a verdict can do** (`judge::inference_flag`). The aspect is uncalibrated, so its verdicts
only ever open an inference for your review:
- **"follows":** changes nothing, and it stands on its premises as before;
- **any other verdict, or no judgment it could make:** the inference requires your review, saying
  why;
- **an absence about a paper:** requires your review when the conclusion doesn't name the paper by
  its id, or when MROS holds no full text of it, whatever the verdict.

It never makes a claim verified, and never holds a stage. Your review of the inference settles it.

**Rule 9:** an inference passes only when its premises pass and its inference judgment doesn't
open it, or you reviewed it.

**In TaskBench:** a rollout's inferences are judged too when its objective pins the aspect. Their
verdicts are reported only (`inferenceVerdicts`), never in the rule, and never in what the improver
reads.

**Not built:** your review of an inference as overstated doesn't write a quality record for R1's
loop. R1's loop runs on R2's held turns, before R3's stages, so no live step needs one yet. This
is a refinement of Amendment 1 § B, recorded there.

**Checked:**
- **Offline:** `an_inference_is_judged_on_its_premises_and_only_ever_sent_to_your_review`. Its card
  says the aspect is uncalibrated, and its pin has no calibration. It judges five inferences:
  - one its judge doesn't follow requires your review, until you review it;
  - one that follows stands;
  - an absence about the stored paper comes with passages of its text, and stands;
  - an absence about a paper MROS holds no text of requires review;
  - so does one about a paper not named by its id.

  The five inputs each hold their conclusion and premise, and never who wrote them.
- **Unit tests:**
  - the prompt frozen apart, and the calibrated digest unchanged;
  - ids read only when prefixed;
  - windows cut on character boundaries beside text of several bytes;
  - each verdict's flag;
  - rule 9 waiting for your review, which settles it.
- **Mutations:** 13, each failing a test. Among them are rule 9 passing an inference on its
  premises alone, a missing pin, a window cut inside a character, a bare number read as a paper,
  and the inference prompt folded into the calibrated digest.

## Agents' experiments on Modal (R3.4: built, offline verified against a local Modal stand-in)
Your decision 3 (2026-11-06) runs R3's experiment on Modal CPU, in parallel. Before R3.4, an
agent's experiment ran only on this Mac, in MROS's sandbox, and a ticket couldn't ask for Modal.

**The card** (`modal-sweep`, `src/sweep.rs`). An agent asks for one with `orx exp sweep <expId>
--arms a,b --seeds 1-20 [--per-shard N] [--parallel N] [--timeout S] [--cpu C] [--memory MiB]`. It
binds:
- the experiment, which its ticket made, at its branch's last commit, committed. That commit's
  files are scanned for credentials when the card is asked for and again at its start, and a
  commit holding one is refused;
- its shards: each arm's seeds in ranges;
- each Sandbox's spec: CPU, memory, timeout, Python's standard library only, network blocked, no
  GPU and no secret;
- how many run at once, the wall clock, and the ceiling: every shard's worst case at Modal's
  published Sandbox rates, summed. It says that image builds and uploads may add cost.

**Who may ask, and when:**
- **An agent may ask only for a pilot.** A confirmatory sweep's card is made by MROS from the
  design you approved (R3.7), so "no full sweep before a sound design" (your correction 3) has no
  bypass. Its seeds may never overlap its objective's pilots' (`sweep::overlap`).
- **One card at a time:** at most one waits per ticket.
- **One run each:** a sweep counts as one of its mandate's runs.
- **Its ticket waits for your decision,** recorded as `orx exp wait` records a run's.

**Your approval,** with presence, starts it at once, before its ticket wakes:
- **The code:** its commit's files, written with `git archive` (never a working tree), MROS's
  launcher and its plan, in the run's folder.
- **The run:** queued as one run on Modal. A restart adopts it like any run, and it keeps its wall
  clock.
- **The launcher** (`workers/modal/launcher.py --sweep`) runs the shards in Sandboxes of their own,
  at most the card's number at once. Each gets only its arm and seeds (`MROS_SWEEP_ARM`,
  `MROS_SWEEP_SEEDS`). The Modal token is the launcher's, never a Sandbox's.
- **Records:** each shard's output goes to a log of its own (kept up to 8 MiB) and its end to a
  record of its own, both written by the launcher on this Mac.
- **Never twice, never past the clock:** no shard is started twice, and at the wall clock every
  Sandbox still running is stopped.

**Its results** (`sweep_results`, signed and written once, recorded as its run ends):
- **The line contract:** one value a line, `MROS-RESULT {"arm": …, "seed": …, "metric": …,
  "value": …}`. A line counts only for its shard's arm and a seed in its range, with a plain metric
  name and a finite number. The first line for an arm, seed and metric counts; later ones are
  counted as duplicates, and a refused line is counted.
- **A shard that ended cleanly** (exit 0, not cut): each seed's values. A seed with none is
  censored, saying why: its line was refused, or it wrote none.
- **One that didn't:** every seed censored, saying why. It never started, the wall clock cut it,
  it exited nonzero, or it left no record. The values it printed are kept beside but never
  counted.
- **Where a shard's ending comes from:** its launcher's record, never its log, which its code
  wrote.

`orx results <runId>` reads them, and `GET /api/runs/{id}/sweep` gives them with whether each
verifies.

**What MROS vouches for:** provenance (the commit, the spec, the seeds, the logs) and the values
parsed from them. It doesn't vouch that the code computes its metric correctly: that is the code
review's (R3.7).

**The stand-in.** Tests run MROS against `tests/fixtures/modal-stand-in`, never Modal:
- It mirrors the names and keywords of the Modal client installed here (1.6.2, read from its
  signatures, locally, with no network), and refuses any other.
- Its Sandboxes are local process groups in temporary folders outside the run's, with only the
  variables given them.
- The real SDK's calls (Sandboxes made from threads, their lifecycle, an account's limits on
  Sandboxes at once) are first exercised by the live pilot card.

**Checked:**
- **Offline, an agent's pilot sweep:**
  `an_agents_pilot_sweep_runs_on_its_card_in_parallel_sandboxes_and_records_only_its_logs`.
  - Before your approval nothing runs, and a second card, a confirmatory sweep and a plain Modal
    run are each refused.
  - Approved, its 9 shards ran at most 2 at once from its commit's files, and its card was used.
    No Modal token reached a Sandbox or a log.
  - The values came only from MROS's logs. A failing arm, the cut shards and the one never
    started were each censored with their reason, and the shard records and ending the code
    forged were ignored.
  - Its ticket woke, waited and read its results.
- **Offline, a restart:** `a_sweep_survives_a_restart_and_its_results_are_recorded_once`. MROS was
  killed mid-sweep. Restarted, it adopted the run, and recorded its results once.
- **Unit tests:** shards, overlap, the wall clock, the ceiling, a request's limits, the line
  contract and the censoring reasons.

## Statistics, registered tests and results (R3.5: built, offline verified)
Your correction 3 (2026-11-06): the analysis matches the hypothesis. R3.7's stages call these;
until then only their tests do.

**A design registers its tests** (its fields `registeredTests`, `controls`, `seedPlan`,
`censoring`). A design registering none is as it was. When it registers them, MROS checks:
- **Exactly one primary test,** the rest secondary. Each names:
  - the hypothesis it tests;
  - its kind: an interior optimum's intersection–union test, a paired t test, Welch's t test, or
    two one-sided tests of equivalence;
  - its metric and its arms (the design's own);
  - its alpha (above 0, at most 0.2);
  - what its kind needs: three different arms and a direction, an alternative, or a margin.
- **Paired or Welch, by the seed plan.** Arms that share their seeds share each seed's environment
  draws, so they are compared seed by seed: Welch's test of them is refused, and so is a paired
  test of arms on seeds of their own.
- **The pilot's seeds never overlap the confirmatory sweep's.** The design's seeds per arm are its
  confirmatory ones.
- **Its controls** are its own arms, each with what it rules out.
- **Its censoring rule** is at most half of an arm's seeds.
- **The hypothesis the design names** is one of its tests'.

**Rule 9's chain** walks every hypothesis the design tests, not only the one it names.

**The statistics** (`src/stats.rs`) are MROS's own, each checked against a hand computation or a
published value:
- **The t distribution:** Student's, exact through the regularized incomplete beta. Checked against
  the tables, 4 degrees of freedom's closed form, and an integration of the density.
- **The tests:** the paired t test, Welch's (Welch–Satterthwaite degrees of freedom), Holm's
  step-down adjusted p-values, and the two one-sided paired tests of equivalence.
- **The bootstrap:** a percentile interval resampling whole seeds, drawn again from its recorded
  seed (SplitMix64).
- **The intermediate optimum:**
  - **supported** when K\* is better than both ends, each one-sided at α (an intersection–union
    test, needing no correction);
  - **refuted** when either end is better than K\* at α/2 (Bonferroni over the two ends);
  - **inconclusive** otherwise.

**A confirmatory sweep's result** (`src/results.rs`, `compute`):
- **What it reads:** only the confirmatory sweep's rows, each verifying. A pilot's are refused, and
  so is a row changed outside MROS.
- **The censoring rule:** a test of an arm with more of its registered seeds censored or missing
  than the design's share is inconclusive, saying so. Otherwise it compares the seeds present in
  every arm it compares.
- **Multiplicity:** the primary test alone, at its alpha. The secondary tests are corrected
  together by Holm's, in their registered direction and, apart, in the opposite one.
- **Each comparison's status:**
  - supported when it rejects in its registered direction;
  - refuted when the opposite one-sided test rejects (never for a two-sided or an equivalence
    test);
  - else inconclusive.
- **A hypothesis's status:** refuted when any of its tests refutes it, supported when all of them
  support it, else inconclusive.
- **The bootstrap:** each paired comparison carries its mean difference and 95% interval from
  10,000 resamples of whole seeds, with the seed beside it.
- **What MROS vouches for,** in the result's own words: the arithmetic and the provenance, never
  that the code computed its metric correctly, nor the design's assumptions.

**The records only MROS writes** (`registration`, `result`, `obstacle`, beside `source`):
- **A registration,** written at your approval of a design (R3.7), once: the design and the
  hypothesis versions it tests, so they read **pre-registered**. A version revised after it reads
  "revised after its registration".
- **A result,** for a confirmatory sweep of a registered design, once a run. Each hypothesis then
  reads what it found.
- **An obstacle** (your correction 1) is operational only. Its kinds are an implementation defect,
  a failed or cut sweep, or a recurring failure the judge holds. A refuted or inconclusive
  hypothesis is refused as one: it is a result. It names its evidence (records or runs MROS holds)
  and its recovery: repair and rerun, rerun shards, revise the hypothesis, harness improvement, or
  none. An injected one names your card.

An agent writes none of these.

**The design-approval card's check** (`mismatches`, used by R3.7) names each place a design's
registered tests and its hypotheses' predictions disagree: the metric, the seeds, the test, the
arms, the direction, or an equivalence's margin. R2's records disagree on seeds (20 against 120),
and the check names it.

**Checked:**
- **Unit tests:** 7 of the statistics, 5 of results and mismatches, and 3 of the design's checks,
  the wider chain, statuses and MROS's own records.
- **Mutations:** 23, each failing a test.
- **Checked since:** the writers' paths from a real sweep, a real registration and a real
  obstacle through MROS's store, by R3.7d's and R3.9's engine tests.

## R2's objective continued into R3 (R3.6: built, offline verified)
Your decision 1 (2026-11-06) continues question 4 inside R2's objective. Its records, judgments,
reviews, plan log and chain are all signed per objective, so R3 continues that objective rather
than starting a new one. `docs/R3-STAGES.md` pre-registered what the card binds.

**The card (`research-continuation`)** is asked of an objective once, and refused:
- for a plan still running, or one that ended otherwise than at a reviewed design;
- for an objective continued already;
- while an adoption card for a team member's profile is pending: the card pins each member's
  version, so decide the adoption first.

**What it binds:**
- **R2, frozen as it ended:**
  - its ended step, its design, that design's newest review and the question you chose;
  - its rule-9 result: whether it holds, the failing claims and the problems;
  - what R2 used, and your reviews of its claims.
- **R3's plan** (`mros-research-r3/1`) and its stages' instructions, by their digest.
- **The team,** each member at the version active when the card is made: R2's members, plus the
  Results Analyst and the Paper Author, run as R2's lead runs.
- **Its limits, as totals over the objective,** since MROS counts them across it: assignments,
  agent minutes, runs, experiments and literature queries, R2's use beside each. Its defaults,
  beyond R2's use:
  - $35, of which its claim judge holds $10;
  - 40 assignments, 900 agent minutes, 30 runs, 20 experiments and 200 literature queries;
  - 14 days.
- **Its effects:** R2's, and local runs.
- **Its claim judge:** R2's, with the inference aspect (`mros-inference-judge/1`) added.
- **The judgments it queues:** each inference in R2's chain that was never judged, priced into the
  judge's share. R2's mandate, approved before R3.3b, pinned no inference aspect, so none of R2's
  inferences were judged. An objective whose inferences were judged as written queues none.

**What the card says:**
- It doesn't complete R2. R2 stays not complete until its chain's held claims are repaired and its
  design has a sound review.
- It never changes R2's records.
- Its money covers agents and the judge only. A Modal sweep and a TaskBench evaluation each have a
  card of their own.
- Your reviews cover the versions you reviewed, never a repair's.

**A stale card:** approving it computes its subject again. If a member's version, R2's chain or
R2's use changed since, nothing is continued, and you ask again.

**Approved, with presence, it is applied once:**
- **A signed, append-only record** (`mandate_continuations`), one per objective. The mandate stays
  signed as you approved it. MROS folds the continuation in wherever the mandate is read, after
  its extensions, as it folds those:
  - its card pays: its approval replaces the mandate's;
  - R3's plan, team, limits, expiry, effects, project and judge hold.

  One changed outside MROS stops the mandate.
- **The project** `r3-<the objective's id, 12 characters>`, made once with a first commit, holds
  R3's code.
- **The plan steps to `continued`,** at R3's first stage (`r3-repair`). Resuming it as R2's plan
  is refused. R3's stages run in R3.7; until then a continued plan waits.
- **R2's never-judged inferences** are queued for the inference judge, on the card's held share,
  and the judge takes them at once.
- **A repair stage's member** may revise only the failing claims MROS's plan gave its ticket. R3.7
  makes those tickets.

**Checked:**
- **Unit tests:**
  - the fold: its card pays, and R2's own plan and judge stay beside;
  - only a plan ended at a reviewed design is continued;
  - the card holds its judge's share.
- **Engine tests:**
  - `a_reviewed_design_continues_into_r3_once_under_a_card_of_its_own` takes an objective to a
    reviewed design and through the card. Its mandate stands in for R2's (no inference aspect:
    `MROS_TEST_MANDATE_WITHOUT_INFERENCE`, test builds only).
  - `a_research_plan_runs_from_survey_to_a_reviewed_design` shows an objective never continued
    ends as before, and that a card for one whose inference was judged as written queues none.
- **Mutations:** each piece undone fails a test (counted in `docs/ROADMAP.md`).
- **Not checked yet:**
  - a repair ticket revising its claims (R3.7 makes them);
  - a continuation MROS stopped before applying, which it applies when it starts again;
  - an R3 ticket's model calls charged to the continuation's card. The judge's calls are checked;
    the agents' are checked in R3.7 with its tickets.

### Renewing a continuation's expiry (I1.1a: built, offline verified)
Your decision of 2026-11-06, recorded first in `docs/R3-STAGES.md` (2026-11-07). R3 paused at its
first stop while I1 and U1 are built, and its continuation expires on 2026-11-20 at 22:52 EST.
- **The card (`research-continuation-renewal`):** $0, and approving it needs presence. It moves only
  the continuation's expiry, to 1 to 720 hours after it was asked. Its money, limits, team, plan,
  templates and project stay as the continuation's card approved them.
- **When:** only while R3's plan is stopped, as its view shows it; never while a stage runs, never
  for an ended plan, and never once a stopped stage's ticket runs again (2026-12-16). It may be
  asked after the continuation expired, so a missed deadline stays recoverable.
- **An expiry during a stage stops the plan** (your decision of 2026-12-16, recorded first in
  `docs/R3-STAGES.md`). The expiry blocks a stage's ticket at the end of a turn, whose deadline it
  is, or when MROS would start it. Both blocks say `{"by": "mandate", "limit": "expiry"}`. R3's
  plan then takes a step and records a stop at that stage, saying its continuation expired, so
  the window offers the renewal. Only the expiry stops it: an agent's own block, a check MROS
  couldn't run and a money limit leave the plan waiting, as before. R2's plan is unchanged.
- **Resuming retries the same ticket.** It is refused while the continuation is expired: renew it
  first. Once renewed, each ticket the expiry blocked runs again as itself, as its Retry does,
  its workspace and history kept. No new stage ticket is made.
- **Kept** in `continuation_renewals`, signed and append-only, and folded in where the continuation
  is read: the newest renewal's expiry holds. A renewal changed outside MROS stops the mandate.
- **Recorded:** `continuation-renewed` (`you`), with the expiry before and after. The objective's
  view lists its renewals.
- **A stale card renews nothing.** If the continuation was renewed after the card was asked, or its
  plan moved, approving it says to ask again.
- **Renewing starts nothing:** resuming the plan stays yours, in the window.
- **Tested:** `a_stopped_r3_plan_renews_its_continuation_even_after_it_expired`, with an hour
  shortened to 10 s; 7 mutations, each caught. The expiry during a stage (2026-12-16):
  `an_expiry_during_r3s_stage_stops_its_plan_and_a_renewal_resumes_the_same_ticket`, end to end
  through both blocks, and the unit test `an_expiry_block_is_read_from_its_status_alone`; 10
  mutations, each caught (`docs/TEST-MATRIX.md`).

## R3's stages: evidence repair (R3.7a: built, offline verified)
R3's plan runs in the objective's own plan log, after its `continued` step. Its stages are R3's
own (`r3-…`): their tickets get the continuation's pinned instructions, its team's pinned
versions, and its project. They carry no R2 research criteria. R3.7a builds stage 1 and starts
stage 2's ticket; R3.7b–d build stages 2 to 12.

**When it starts:** at once when the continuation is applied, unless judgments of the objective
are still to land. The continuation's judgments of R2's never-judged inferences land first, so
the failing claims are read after them.

**Waves by premise depth** (`docs/R3-STAGES.md` § Changes since pre-registration). Each wave is
read from the chain as it then stands. It gives:
- each claim failing the chain, at its lineage's newest version;
- for a failing claim that already has a newer version, each of the chain's inferences citing
  it, to re-cite the newest (your reviews of those inferences cover the versions you reviewed);
- only those at premise depth 0 among them, so an inference waits for every premise beneath it;
- never a claim an earlier wave gave.

Each owner (the claim's author, never another member) gets one ticket for the wave, listing each
record with MROS's reason and, for an inference, its premises' newest versions. At most 4 waves;
deeper, the stage stops for your call. A record whose author isn't on the team stops it too.

**Then re-citation:** the chain's other records citing a superseded claim version (its novelty
assessment, hypotheses, critiques and contribution check; never its question, its design or the
design's reviews) are each given to their owner. The owner cites the newest versions and
reconsiders what the record concludes from them. The design is revised in stage 5.

**What a repair ticket may revise:** only the records MROS's plan gave it, matched by lineage.
Any other is refused, naming why.

**Each wave waits:**
- for all its tickets: a failed one stops the stage; a cancelled one ends R3's plan;
- then for their claims' verdicts. A claim MROS's claim judge holds holds the wave, recorded as a
  held turn (R3.2).

Resumed, with presence, only the owners whose tickets failed or whose claims were held run again,
each told which, at their newest versions. Your review of a held claim moves the plan on instead.

**The stage's exit:** every claim still failing R2's chain either has a newer version that passes
rule 9 (so only R2's design, or a version it cites, still reaches the old one), or needs only your
review. Then stage 2's ticket starts, for the Experimental Engineer's role, and the plan's view
names what waits for your review. Otherwise the stage stops for your review, naming each claim,
and your reviews move it on.

**The plan's view:** a continued plan reads `continued`, with R3's stage, its wave and part, and,
when it stopped, why and which claims were held.

**Checked:**
- **Unit tests:** waves by depth, never giving a claim twice; a superseded claim repaired through
  the inferences citing it; re-citation's scope; and the exit's three outcomes.
- **Engine test** `evidence_repair_revises_failing_claims_by_depth_then_their_citations`: an R2
  plan whose chain fails each kind. It goes through the continuation, three waves, a held wave
  that survives a restart and is resumed for its one owner, a refused stray revision, the
  re-citation, the exit stopping for two claims left as they were, and your reviews moving it on
  to the implementation. Every repair's judgment is charged to the continuation's card.
- **Mutations:** each piece undone fails a test (counted in `docs/ROADMAP.md`).
- **Checked since (R3.9's gate):** startup recovery stepping a continued plan whose ticket ended
  while MROS was stopping (`MROS_TEST_PLAN_STALL` naming the stage).

## R3's stages: the implementation, its code review and the pilot (R3.7b: built, offline verified)
**Stage 2, the implementation** (the Experimental Engineer's role). Its ticket gets:
- the project's name and id;
- the design, and the hypotheses it tests.

It owes one experiment of the project, on one branch (`docs/R3-STAGES.md` § Changes since
pre-registration). Its command runs the experiment's tests when `MROS_SWEEP_ARM` is unset, and its
sweep when it is set, printing `MROS-RESULT` lines.
- **MROS checks for a run of its tests,** in MROS's sandbox, by its ticket, at the branch's last
  commit, that exited 0. A passing run at an older commit doesn't count.
- **Then MROS fetches the branch into the project,** never forced. The project is one MROS made for
  R3, so the later stages' clones read the code from there. A clone keeps the project's experiment
  branches as its own, so a later round's experiment can be a child of the reviewed one.

**Stage 3, the code review** (the Research Critic's role): a review of the design, judging the
code at its commit against it. It is never the design's own review: rule 9's chain counts as the
design's reviews only those its plan's design review stages wrote, read from MROS's log (R2's
review and re-review, R3's design review). So a sound code review never clears "the newest design
has no review whose verdict is sound", and never satisfies stage 7's refusal.
- **Sound:** on to the pilot.
- **Revise:** back to stage 2, in a new round. Its ticket is told the review's issues, and builds a
  child of the reviewed experiment.
- **The bound:** at most 2 reviews, then the stage stops for your call. Your resume buys one more
  round.

**Stage 4, the pilot** (MROS). MROS asks your pilot card itself, a `modal-sweep` card:
- every arm of the design;
- its pilot seeds, 1 to 20 unless the design registers others;
- at the commit the review found sound, its code scanned for credentials;
- within its mandate's runs.

Nothing runs before you approve it, with presence. Denied, or lapsing unanswered, the plan stops,
and your resume asks another. Approved, it runs as R3.4 runs a sweep. When it ends, the plan takes
its step, and MROS's figures from its own logs ground stage 5's ticket. They give, per arm and
metric:
- its values counted, censored seeds apart, rows changed outside MROS never;
- their mean and standard deviation;
- the arms with the lowest and the highest mean.

Its values stay exploratory (phase `pilot`), never tested.

**As in stage 1:**
- each stage's claims wait for MROS's claim judge, and a held one holds the stage;
- a failed ticket stops the stage, and a cancelled one ends R3's plan;
- resumed, the stage runs again, told what held.

**Checked:**
- **Unit test:** the pilot's figures.
- **Engine test** `the_implementation_its_code_review_and_the_pilot_card`, against the Modal
  stand-in:
  - round 1 passed its tests, then committed a change it never ran, and the stage stops;
  - resumed, it passes, and its branch is in the project;
  - two reviews ask for revision, each round a child of the last; at the bound the stage stops,
    and your resume buys a third round, which is sound;
  - the pilot card names every arm, seeds 1 to 20 and the reviewed commit, and nothing runs
    before it;
  - denied, the plan stops; resumed, it asks again;
  - approved, the sweep's figures reach stage 5's ticket, and its values stay a pilot's.
- **Mutations:** each piece undone fails a test (counted in `docs/ROADMAP.md`).
- **Checked since (R3.9's gate):** a pilot card lapsing unanswered; a pilot that couldn't reach
  Modal (its token removed); the mandate's runs limit refusing a pilot.
- **Not exercised:** `sweep::start` refusing a card after your approval (its ask-time checks have
  already passed).

## R3's stages: the design's revision and review, your approval, the experiment (R3.7c: built, offline verified)
**The pilot's figures are a record of MROS's** (kind `pilot`, exploratory), written when the
pilot's sweep ends: its run, seeds and commit, and per metric and arm, the values counted, censored
seeds apart, their mean and standard deviation. An agent writes none.

**A measurement may cite a figure of an MROS record,** the pilot's or a result's:
`{"record": "<id>", "figure": "<path in its body>", "value": <number or word>}`.
- **MROS checks it exactly,** as it checks a run's metric: the record must be MROS's own, the path
  must name a figure (an array's element by its arm or name), and the value must be it. A number
  matches to 6 significant digits, a word exactly.
- **A measurement that passes stands on MROS's own check for rule 9.** What it means is an
  inference on such measurements, judged by the inference judge.
- **A figure quoted wrong, or one of an agent's record,** is unsupported, saying why.

**Stage 5, the design's revision** (the Experimental Engineer's role). Its ticket gets MROS's
pilot record and figures. It owes a new version of the design that registers its tests, controls,
seed plan and censoring rule. It may revise the design and the hypotheses it tests. Then MROS checks
it against the pilot that ran, and the stage stops, naming each departure, unless:
- every arm of it has pilot values, and every registered test's metric was recorded by the pilot
  (the code was reviewed for those arms);
- its pilot seeds are the pilot's, and its confirmatory seeds overlap no pilot that ran;
- its interior-optimum test's K\* is the best interior arm by the pilot's means, in the test's
  direction. The interior arms are those the test lists (`interior`), or else every arm with pilot
  values but its two ends and the design's controls and baselines.

**Stage 6, the design's review** (the Research Critic's role). It waits for MROS's claim judge's
soundness verdict on the design.
- **Sound, and the judge not unsound:** on to your approval. An uncertain verdict isn't unsound.
- **Sound, and the judge unsound:** the stage stops for your call. Your resume buys one more design
  round, told the judge's reasons. An unavailable verdict stops it too.
- **Revise:** back to stage 5, told the review's issues, at most 3 rounds. Then it stops for your
  call, and your resume buys one more.

**Stage 7, your design approval card** (`research-design-approval`). MROS asks it only for a design
with:
- no mismatch between its registered tests and its hypotheses' predictions;
- a sound review by its design review stage (never a code review);
- no unsound verdict from the judge;
- confirmatory seeds overlapping no pilot that ran.

Otherwise the stage stops, naming each problem, and your resume goes back to stage 5.

The card binds:
- the design and its digest, and the hypothesis versions it tests;
- its review, and the judge's verdict;
- the pilots that ran;
- the exact confirmatory sweep: its arms, seeds, shards, Sandbox and ceiling, within the mandate's
  runs.

Approved, with presence, MROS computes its subject again: a card made stale registers nothing.
Then, in one transaction, it:
- registers the design, so its hypotheses read pre-registered;
- asks your confirmatory sweep's card, built from the plan you approved, so the ceiling you
  approve is the one you pay;
- takes stage 8's step.

Denied, it goes back to stage 5 at your resume.

**Stage 8, the experiment** (MROS). It waits for your confirmatory card and its run. Denied or
lapsed, the plan stops, and your resume asks the same sweep again. R3.7d records its result.

**Checked:**
- **Unit tests:** the pilot check (arms, metrics, seeds, overlap, K\* in both directions, the
  interior arms named); a figure's path and its quoting.
- **Engine test** `the_design_is_revised_from_the_pilot_reviewed_approved_and_run`, against the
  stand-ins:
  - the pilot record is MROS's, a measurement quoting its figure is verified, and one quoted wrong
    and one citing the design (an agent's record) are refused;
  - round 1's design: the Critic sound, the judge unsound, the stage stops for your call; your
    resume buys round 2;
  - round 2 adds an arm the pilot never ran, and the stage stops, naming it; resumed, its
    hypothesis still predicts Welch's test on 5 seeds, so your card is refused, naming both, and
    nothing is registered;
  - resumed, round 3 revises the hypothesis, and your card binds the confirmatory sweep exactly;
  - approved (presence), the design is registered and its hypothesis reads pre-registered; the
    confirmatory card is the bound plan, its ceiling the one approved, and approved, its 60 values
    are confirmatory.
- **Mutations:** each piece undone fails a test (counted in `docs/ROADMAP.md`).
- **Checked since (R3.9's gate):** a design review asking for revision 3 times; a denied design
  card (which found a bug, fixed in R3.9: no new card was asked); a denied confirmatory card.
- **Not exercised:** a card made stale before you approve it. No path of R3's plan changes what it
  binds while it waits.

## R3's stages: MROS's result, the analysis, the decision, the write-up (R3.7d: built, offline verified)
**Stage 9, MROS's result.** When the confirmatory sweep's run ends, MROS writes its result (R3.5),
whatever the sweep did: a failed or cut sweep gives an inconclusive result under the censoring rule.
Then stage 10 starts.

**Stage 10, the analysis** (the Results Analyst's role). Its ticket gets the result's statuses and
statistics. It owes:
- for each tested hypothesis, a measurement stating its status as MROS computed it, citing the
  result's figure exactly (`hypotheses.<its lineage>.status`). MROS checks there is one for each,
  and that it verifies;
- at least one inference resting on those measurements: what they mean, and their alternatives and
  confounders.

**Stage 11, the decision** (the Research Critic's role): a record of its own kind, `decision`,
targeting MROS's result.
- **Accept:** on to the write-up.
- **Recover:** it names an operational obstacle (an implementation defect, a sweep failed or cut, a
  recurring failure), its evidence (records or runs), and its recovery.
  - A refuted or inconclusive hypothesis is refused as an obstacle: it is a result.
  - Rerunning shards alone is refused: it isn't one of R3's recoveries.
- **MROS writes the obstacle record,** checked (R3.5), then:
  - **repair and rerun:** back to stage 2, once in all, building a child of the reviewed
    experiment, told the decision's issues. After a sound code review comes the registered design's
    confirmatory sweep again, at the newly reviewed commit, its seeds as registered, on a card of
    its own: no new pilot, revision or approval. Its result is kept beside the first, and analysed
    and decided again. A second rerun stops for your call;
  - **revise the hypothesis, or harness improvement:** recorded, then the write-up.

**Stage 12, the write-up** (the Paper Author's role). It commits `REPORT.md` on its branch. MROS
checks that it names MROS's results, and that every record id it names is the objective's;
otherwise the stage stops, naming what's wrong. Then MROS fetches the branch into the project,
never forced, and the plan ends: `documented-result`.

**R2's re-check, at the end:** MROS checks rule 9 on R2's frozen design (the continuation's), and
records what it found beside the end, and as an event. It never sets R2's status: that is your
call.

**Each stage's claims** wait for MROS's claim judge, as in the earlier stages. A failed ticket stops
its stage, and a cancelled one ends R3's plan.

**Checked:**
- **Unit tests:**
  - a decision's checks: an obstacle only with "recover", never a refuted hypothesis, never
    rerunning shards alone, its evidence held, its target MROS's result;
  - what the analysis owes.
- **Engine test** `r3s_plan_runs_to_a_documented_result_through_a_repair_and_rerun`: R3's whole
  plan, from the continuation to its end, against the stand-ins:
  - the confirmatory result, its hypothesis supported by MROS's rule;
  - the analysis's measurement of its status, verified;
  - the first decision: rerunning shards alone refused, then repair and rerun, with MROS's
    obstacle record;
  - the repair, a child of the reviewed experiment; no new design round; the registered sweep
    again at a new commit, on its own card;
  - the second decision accepts, and both results are kept;
  - the write-up names a record that isn't the objective's and the stage stops, naming it;
    resumed, the plan ends `documented-result`, the report in the project and R2's re-check
    recorded;
  - all of it survives a restart.
- **Mutations:** each piece undone fails a test (counted in `docs/ROADMAP.md`).
- **Checked since (R3.9's gate):** a second repair and rerun stopping for your call; a
  harness-improvement recovery. Revise-the-hypothesis takes the same path, and the decision's unit
  test holds its value.

## R3 in the Research view (R3.8: built, checked in the built-in browser)
The objective's Research view (Agents ▸ its objective ▸ "Its research") shows R3 beside R2:
- **The plan's line** names R3's stage and round, and when it stopped, why: "R3, the write-up,
  round 2: stopped. Its REPORT.md names records that aren't this objective's: …". "Resume the
  plan" resumes R3's plan, with presence. When it ends: "Ended: a documented result. …".
- **What waits only for your review,** after evidence repair, as claim chips.
- **The continuation:** its card, its project, its ceiling, and R2 as the card froze it, not
  complete. A continuation changed outside MROS says so.
- **Rule 9 over the chain:** a claim cited in a superseded version names its newest version and
  whether that passes.
- **R3's section, "MROS's figures, results and decisions":**
  - the pilot's figures (each arm's mean, spread and count, the lowest and highest), exploratory;
  - the registration;
  - each result, with each hypothesis's and test's status, and what MROS vouches for;
  - each obstacle and its recovery;
  - each decision.

**Checked in the built-in browser** on a throwaway MROS (2026-11-06; the scripted runtime, the
literature, judge and Modal stand-ins), holding R3's plan stopped at its write-up:
- the line, its reason, and the Resume button;
- the continuation's line;
- rule 9 holding over R3's chain;
- the pilot, registration, both results and the obstacle.

Resumed in the window, the line read "Ended: a documented result", naming the report's commit and
MROS's two results. The console showed no errors. The held test was temporary and isn't committed.

**Checked by tests:** UI tests of each line; the Research view's API carrying the continuation;
4 mutations each fail a test.

## R3's interpretation, judged before it is used (R3.9a: built and tested)
A review before R3.9's gate found correction 2's loophole still open in R3's own stages. A stage
waited only for its claims' support verdicts. An inference has no support link, so the analysis's
inferences went on to the decision before the inference judge had ruled on them. And rule 9 at R3's
end walked only the design's chain, never the claims that interpret the result.
- **Every stage waits for its inferences' verdicts** before the plan moves on: R3's stages, and
  R2's in an objective that pins the inference aspect.
- **What the inference judge leaves for your review goes forward, named.** The plan doesn't stop
  for it: an uncalibrated judge's verdict opens a claim for your review, never more (R3.3b).
  - The decision's ticket is told which of the analysis's claims require your review, and why.
  - The write-up's ticket is told the analysis's and the decision's, and so is a resumed one.
  - The plan's status lists them for your review in the window.
  - A claim the judge holds still holds its stage, as before.
- **Rule 9 over the interpretation, at R3's end:** the newest version of each claim R3's analysis,
  decision and write-up tickets wrote, the claims each decision cites, and each inference's
  premises in turn. It is recorded beside the end, apart from the design's chain.

**Checked by test** (`r3s_plan_runs_to_a_documented_result_through_a_repair_and_rerun`, extended):
the judge holds its answers from the rerun's sweep on, so the second analysis's inference is the
only one asked.
- The decision doesn't start while its verdict is held.
- Released, the judge finds the inference doesn't follow. The decision's ticket, the write-up's and
  the resumed write-up's each name it with why, and the plan's status lists it.
- At the end, rule 9 over the interpretation fails on that inference alone (requires your review),
  and passes both analyses' measurements and the first inference.

10 mutations each fail the test.

## R3's offline gate (R3.9: passed offline, against the stand-ins)
R3's gate is `docs/R3-GATE.md`, version 2: rules 1 to 5 held by R3.6–R3.7d's tests, and rules 6 to
19 by three engine tests, each one scripted objective against the literature, judge and Modal
stand-ins. Nothing in it is live, and nothing in it is a model's behavior.

**Your injection card (`research-obstacle-injection`, gate rule 14).** It is the only way an
obstacle is injected.
- **When you can ask it:** in the window, only while R3's confirmatory sweep's run is running, and
  once a sweep. It costs $0, and approving it needs presence.
- **What it does:** approved, MROS writes a control file in the run's folder. MROS's launcher, which
  the stand-in runs too, stops the first shard it has running, and records your card in that
  shard's record. That shard's seeds are censored: "its shard was stopped mid-run on your card …:
  an injected obstacle". Nothing else stops, and nothing starts.
- **The label is MROS's.** When a decision names a sweep cut or failed for that sweep's result,
  MROS records the obstacle as injected, naming your card. It reads that from its own records (your
  used card, verifying, and the run's censored rows naming it), never from the decision's words. A
  decision's recovery and your call past its bound record it by one path.
- **Only an injection alone is labelled** (R3-GATE version 3). If a real failure also censored
  seeds of that run, the obstacle reads not injected. O's facts list the injection apart: it took
  effect, and no decision named it.

**The facts beside R3's end (rule 15), never a verdict.** Whether each status is met is your call.
- **S, the scientific workflow:** the outcome, MROS's results with each hypothesis's and test's
  status, the report's commit, and rule 9 twice: over the design's chain, and over the
  interpretation.
- **O, obstacle recovery:** each obstacle MROS recorded, its recovery and outcome, real or injected,
  and each injection card with whether it took effect and whether a decision named it. Or "no
  obstacle arose".
- **H, live Harness² improvement:** TaskBench's runs on the team's profiles with their outcomes, and
  the team's adoptions, each verified. Or none.

The Research view shows them at the end, under "R3's end: what each status rests on".

**Found by the gate:** after you denied a design card, and the design was revised and found sound
again, MROS asked no new card. The first card's step key was taken, so the plan waited for nothing.
Now each card is a step of its own.

**The tests:**
- **`r3_gate_offline_acceptance`** (rules 6, 7, 9, 10, 11, 12, 15 and 17): the live interior-optimum
  case.
  - The design has memory arms k10, k32, k64 and k120, a negative control and a no-memory baseline.
    The stand-in's values are noisy, and the smallest memory is best.
  - The implementation's ticket ends while the plan's step after it is stalled. Restarted, MROS's
    recovery takes the step.
  - The pilot card lapses unanswered and stops the plan; resumed, it is asked again.
  - Three revise reviews stop for your call, and your resume buys round 4.
  - Your design card, denied, stops the plan; resumed, the design is revised again and a new card is
    asked.
  - Your confirmatory card, denied, stops the plan; resumed, the same bound sweep is asked again.
  - MROS is killed during the confirmatory sweep. Restarted, it adopts the run, and records its
    result once.
  - The pilot's best interior arm, k32, is K\*. The confirmatory test refutes it: k10 beats it at
    α/2, with a standard error above 0.
  - The analysis states "refuted", the decision accepts it, and the write-up reports the negative.
  - At the end, S reads refuted, with rule 9 holding over both the design's chain and the
    interpretation. O reads "no obstacle arose", and H none.
- **`r3_gate_a_failed_shard_an_injection_and_a_second_rerun`** (rules 8, 13, 14, 15's O and 19):
  - One confirmatory shard exits 1. Its 10 seeds are censored, saying so, and the test is
    inconclusive. The decision names an implementation defect: repair and rerun.
  - Your injection card is refused before the sweep runs, refused when asked twice, and refused
    without presence. While the rerun's sweep runs, it stops exactly one shard mid-run: 10 seeds
    censored, naming your card.
  - The second repair and rerun stops for your call, recording nothing. Your resume records the
    obstacle as injected, naming your card.
  - The third result's decision chooses harness improvement, recorded with its obstacle.
  - O lists the three obstacles and the injection: it took effect, and a decision named it.
- **`r3_gate_a_pilot_that_cant_start_then_its_runs_limit`** (rule 18): the continuation allows 2
  runs.
  - Modal's token is removed before you approve the pilot card. Its sweep can't reach Modal and
    records no value, and the plan stops, saying "no Modal token stored".
  - Resumed, the runs limit refuses another pilot card, saying so, and no card is asked.

**Also checked:** rule 16 (inferences wait for their verdicts) is held by R3's end-to-end test
(R3.9a). A UI test checks the facts' lines.

**Version 3 (R3.9b):** the failed-shard test's first sweep also takes an injection, beside k32's
real failure. Its decision's sweep-failed obstacle is recorded as not injected, and O lists that
injection as named by no decision. H's TaskBench-runs and adoptions lines are reached by no offline
test, only "none": the live TaskBench card on the Research Critic is their first use.
Mutations: 2 of the narrowed label, each failing the failed-shard test.

**Mutations:** 25 mutations of R3.9's code; 22 each fail a named test. 3 survive, each a defensive check no scripted path reaches: a card asked just as the sweep's run ends (the card needs it running), an obstacle other than a sweep cut or failed on an injected run (never labelled), and a used card that stopped nothing (never labelled).

**Not exercised, said so in the gate:**
- A design card made stale before your approval: no path of R3's plan changes what it binds while
  it waits.
- A failing claim whose author isn't on the team, and evidence repair's 4-wave bound.
- `sweep::start` refusing a card after your approval: its ask-time checks have already passed.

**What the offline gate can't show:**
- the agents on Wonder;
- the real Modal SDK, first used by the live pilot card;
- the judge's real verdicts;
- H itself, which the offline gate only holds TaskBench's rules for.

## The Colima opt-in: a whole judged TaskBench run (passed, 2026-11-06)
`a_judged_taskbench_run_reaches_the_adoption_card` is R3-GATE version 3's opt-in, pre-registered
before its code (135e7eb). Each of its nine rules held in one run (47 s), with no skip, and Colima
was stopped after.

**How it runs.** The survey runs on the scripted runtime. The Novelty Analyst runs on OpenCode,
against one mock that serves both the team's model and MROS's default claim judge, so the judge is
the team's own model, as it is live. The evaluation container and Harness²'s driver run on Colima.

**What it showed, rule by rule:**
1. Two novelty turns each wrote a claim the judge held as overstated, and their quality records
   name it.
2. They tripped the quality rule: one development task and one held-out task, both judged-quality.
3. The request's freezes carry each quality record and the judge. The card states the judge, its
   calibration, that it is the team's own model (so a gain may partly reflect agreement with it),
   and the rule.
4. The base harness's rollout of the development turn wrote the claim again. Judged blind, it was
   held again.
5. The mock improver's candidate changed its guardrails alone. Under it, each rollout wrote the
   supported claim.
6. On development and held out alike, held claims went from 1 to 0, and supported claims from 0 to
   1.
7. TaskBench's quality rule cleared on the recorded results, and the candidate reads adoptable.
8. The adoption card was asked and never approved. The run's notes name:
   - the one-objective cluster;
   - that both held-out claims cite a paper the improver saw in a failure record;
   - the same-model judge.
9. Nothing of the rollouts reached MROS's store, its judge's queue or its judgments. The judge's
   calls were charged to the TaskBench card's share.

**What it can't show:**
- the agents on Wonder: the mock writes what it is scripted to;
- a run stopping when its judge share is spent, as version 3 says;
- whether a real candidate's gain is better science, which the same-model note warns about.

## Not built yet
