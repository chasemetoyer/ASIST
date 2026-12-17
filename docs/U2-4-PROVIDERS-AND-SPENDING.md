# U2.4: Providers & Spending, its rules

Written before its code, under `docs/U2-PLAN.md` (79eaa65): presentation only, no server change, no new
package, nothing removed. It goes ahead on its own, as you asked (2026-11-09), and its review page comes when
it's done. Your app isn't rebuilt while you're away.

## 1. What your store holds (read 2026-11-09, read-only, counts only)
- **62 approval cards:** 53 used, 7 denied, 2 expired, none waiting. Today every used card is drawn in full.
- **3 providers set up** (Meta, Baseten, Modal), each with a connection check on record; 3,264 model calls on 4
  models in the ledger.

Today the page runs 4.8 screens and 1,148 words on test data, and far longer on yours: its approvals alone draw
all 53 used cards.

## 2. The page, in order
1. **The title and one line of state:** how many cards wait for your decision; how many providers have their
   keys stored, and how their last checks went; the ledger's estimated total, labelled "estimated".
2. **Approvals:**
   - the cards waiting for your decision, and the approved ones not yet used, in view, as today;
   - the used ones under "Used: N cards", and the denied or expired under "Denied or expired: N", each a
     disclosure (with its cap's note, as today).
3. **Spending, the usage ledger, moved up:** its totals by model in view; the 25 newest calls under "The 25
   newest calls", a disclosure (its columns as you chose them, as today).
4. **Model APIs, Compute, Literature:** each provider a card whose first line says its state in words (its keys
   stored or missing; its last check's outcome and when; how many models) beside "Check connection".
   - Its keys, endpoint, check results, models, credits and notes are behind a disclosure under that line.
   - **A card that needs you opens by itself:** a key missing, or its last check failed.
5. **The footnote:** where secrets are kept and the jobs' gateway, as today.

## 3. Checks
- **The first screen at your volume** (62 cards, 53 used; the reads answered in flight: a mock, labelled), at
  1280 × 800 at 100% and 1000 × 800 at 90%: the title, the line of state, the approvals' heading and its counts,
  with no scroll.
- **A card that needs you opens by itself;** a ready one is closed, its first line saying why.
- **Nothing lost:** the page's text, read with every disclosure open, holds every line it held (a reference state
  with them all open).
- **The tests** that read the page open what they read, none weakened; axe and the focus walk with the
  disclosures open; mutants, one per rule; a review page.

## 4. As built
- **As the rules say,** with one exception: **Literature** keeps its card as it was. It is one short card (the
  OpenAlex allowance and its key), not one of the provider cards the rest of the page shares.
- **The recent calls' summary line** says how many it shows ("Recent calls · the 25 newest", or fewer).
- **The tests** that read the recent calls' grid open its disclosure first (a helper, `openRecentCalls`), the
  column chooser's checks unchanged; the focus walk opens the page's new disclosures.
- **The test of the page's order** reads the whole order (the approvals, the ledger, the providers). The first
  mutant run showed it read only that the ledger sits above the providers: a mutant putting the ledger above the
  approvals survived. With the test fixed, that mutant and a second (the ledger back below the providers, as
  before) were run again.
