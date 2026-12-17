# U1.1's color-difference test (U1-K4), pre-registered

**Pre-registered on 2026-11-07, before its code was written and before any value was scored.** It
decides two things:
- whether each of Design A's semantic colors may ship;
- which human accent ships, rose or leaf green. You chose "the test decides" (2026-11-07).

The thresholds are yours, approved as proposed on 2026-11-07. Nothing below is changed after a
score has been seen. If something must change, the change is dated here, with its reason, and you
are told.

## 1. Methods
- **Color space:** sRGB (IEC 61966-2-1), linearized, then XYZ, then CIELAB, with the D65 white
  (X 0.95047, Y 1, Z 1.08883).
- **Difference:** CIEDE2000, as Sharma, Wu and Dalal (2005) give it, with kL = kC = kH = 1. The
  implementation is checked against their published test pairs.
- **Color-vision deficiency:** simulated with Machado, Oliveira and Fernandes (2009) at severity
  1.0, for protanopia, deuteranopia and tritanopia. The matrices are applied to linear sRGB, and the
  results clipped to [0, 1].
- **Contrast:** WCAG 2.x relative luminance and ratio.
- **The values:** read from `ui/src/styles/theme.css` by the test itself, per theme. A value is
  never copied into the test.

## 2. What is tested
**The semantic set** (§5 of `docs/ASIST-DESIGN-SYSTEM.md`), in each theme:
- **Operational state:** working (cobalt), waiting (slate), blocked (amber), failed (vermilion),
  done (ink), cancelled (muted), queued (ink).
- **Scientific outcome:** supported (teal), refuted (violet), inconclusive (warm grey),
  exploratory (sand), pre-registered (ink).
- **The human accent.**

Done, queued and pre-registered share ink by the design system's own assignment. They count as
one member: their glyph or tag and their word tell them apart (§2.4), and no color can. That leaves
**11 members**: cobalt, slate, amber, vermilion, ink, muted, teal, violet, warm grey, sand, and the
accent.

**The data palette:** Okabe–Ito's colors, in this order:
1. orange `#E69F00`;
2. sky blue `#56B4E9`;
3. bluish green `#009E73`;
4. yellow `#F0E442`;
5. blue `#0072B2`;
6. vermillion `#D55E00`;
7. reddish purple `#CC79A7`.

Black is left out: it is the text color's role.

Data colors are tested only among themselves. The design system allows them only in figures that
hold no state chip and no outcome tag (§5).

**The pairs:** every pair within the semantic set, and every pair within the data palette, in both
themes.

## 3. The thresholds
Each pair must meet all three:
- **Normal vision:** a CIEDE2000 difference of at least 20.
- **Simulated color-vision deficiency:** at least 10 under each of protanopia, deuteranopia and
  tritanopia.
- **Against the background:** each member reaches at least 3:1 against every background it sits
  on.
  - The semantic set sits on the base and the panel.
  - Data sits on the canvas.

Text use is checked apart: ink and muted are text tiers, held to 4.5:1 by the contrast test
(U1-K1).

## 4. Procedure, in this order
1. **The semantic set without the accent.**
   - Its values may be changed until all of its pairs pass. Each change is logged in §6 with its
     reason.
   - The accent candidates take no part in this step: no score involving them is computed.
   - The values are committed before step 3.
2. **The data palette,** per theme. Okabe–Ito is taken in the order above. A color is kept if it
   reaches 3:1 against the canvas and passes against every color kept before it; otherwise it is
   dropped. Past the kept colors, series are labelled directly (§5).
3. **The accent.**
   - Each candidate below is scored against the committed values of step 1.
   - **Its score** is its smallest normalized margin over all of its checks: the minimum, over both
     themes, every other member, and the four vision modes, of (difference ÷ threshold). The
     contrast against the base and the panel, ÷ 3, counts as a check too.
   - **Passing:** a score of at least 1.
   - **The decision:**
     - the higher score ships;
     - if both fail, you are asked;
     - if both pass and their scores are equal to two decimals, you are asked.

## 5. The candidates, fixed now
They have the same OKLCH lightness and chroma in each theme and differ only in hue, so neither
starts ahead.

| Candidate | Hue | Dark: OKLCH 0.76, 0.11 | Light: OKLCH 0.52, 0.12 |
| --- | --- | --- | --- |
| Rose | 10° | `#ed93a1` | `#a14759` |
| Leaf green | 140° | `#8bc27f` | `#3f7932` |

All four values are inside the sRGB gamut. They are not changed after scoring.

**What can't happen:** no member, pair, threshold, method or candidate is removed or changed to
make a score pass. If a pair of the semantic set can't pass with any values tried, it is reported
to you with the closest values found. The pair stays in the test.

## 6. Clarifications and log
### 2026-11-07, before step 1 and before any score
Recorded before any value was scored, after an independent review of this plan.

1. **Reference data, from published sources.**
   - **CIEDE2000:** Sharma, Wu and Dalal's 34 test pairs, from scikit-image's copy of their table
     (`tests/skimage/color/ciede2000_test_data.txt`, citing the paper's implementation notes). The
     test must match every pair's ΔE00 to four decimals.
   - **The simulation:** Machado et al.'s three severity-1.0 matrices, from colorspacious's copy of
     the paper's supplementary data (`colorspacious/cvd.py`).
   - Both are written into the test file with their sources.
2. **Ink and muted are not free.** They are the design table's text tiers and stay at its values:
   - ink: `#ece8e0` dark, `#1b1a17` light;
   - muted: `#8f8a80` dark, `#6b675f` light.
3. **Every semantic hue is held to 4.5:1 against the base and the panel, not only 3:1.** Today's
   views use them as text (`text-red`, `text-amber`, `text-green`…), and the contrast test (U1-K1)
   holds text to 4.5:1. A value that passed step 1 at 3:1 could otherwise fail U1-K1 after the
   accent was scored.

   In step 1 this is a hard constraint. In step 3's score, the candidates' contrast counts as
   (ratio ÷ 3), as §4 says; 4.5:1 is checked apart, and a candidate below it fails.
4. **Step 1 runs as a search.**
   - **The free variables:** each of the eight hues' OKLCH lightness, chroma and hue, per theme,
     within its name's range below. The lightness is bounded only by the 4.5:1 constraint.
   - **Its objective:** maximize the smallest normalized margin (§4's metric) over every pair of
     the 10 non-accent members, in the four vision modes.
   - **Mechanics:** a fixed seed. The themes are searched separately, since no pair crosses
     themes.
   - **If the best is below 1:** I stop and ask you before step 3, with the binding pairs, their
     best margins and the options.
   - **The ranges hold the names to their meaning,** so slate and warm grey stay greys. Widening
     one is a design change, and yours.

   | Member | Name | OKLCH hue | OKLCH chroma |
   | --- | --- | --- | --- |
   | working | cobalt | 245–270° | 0.08–0.20 |
   | waiting | slate | 220–270° | 0.01–0.05 |
   | blocked | amber | 60–85° | 0.08–0.19 |
   | failed | vermilion | 25–45° | 0.10–0.22 |
   | supported | teal | 175–205° | 0.06–0.15 |
   | refuted | violet | 285–320° | 0.08–0.20 |
   | inconclusive | warm grey | 50–100° | 0.005–0.035 |
   | exploratory | sand | 70–100° | 0.04–0.10 |

### 2026-11-07, step 1's result: below 1, so you are asked
**The math, checked first.** `ui/tests/colorMath.ts` matches all 34 of Sharma et al.'s pairs to
four decimals (`colorMath.test.ts`). Each of four planted errors makes that test fail.

**The search, as registered** (`ui/scripts/color-search.ts`): seed 20261107, 24 restarts × 6,000
steps; confirmed with seeds 20261107 and 7 at 64 × 20,000.
- **Best:** 0.787 dark, 0.814–0.815 light. **The test can't pass as registered.**
- **What binds:** inconclusive against muted, and against ink, in normal vision.
- **Why, a geometric limit:** ink and muted are fixed, and warm grey's chroma is at most 0.035.
  So inconclusive can be at most about 15.7 (dark) or 16.3 (light) from both of them, where the
  bar is 20.
- No other pair is the obstacle.

**Measured for your decision, not part of the registered test** (seed 20261107; the pairs
unnamed below keep 20):

| Variant | Best, dark / light |
| --- | --- |
| A 3:1 floor instead of 4.5:1 | 0.86 / 0.89: still fails, so the 4.5:1 floor added on 2026-11-07 isn't the obstacle |
| Inconclusive given a hue of its own (any hue, chroma 0.04–0.14) | 1.06 / 1.05. Unconstrained, it landed on a green (151°) in dark and a teal-blue (214°) in light, beside supported's teal and the leaf-green candidate |
| The two pairs left out | 1.07 / 1.07. Nothing then keeps inconclusive apart from ink or muted: it landed on ink's lightness in dark and muted's in light |
| The two pairs kept, at a lower bar: 15 | 0.97 / 0.96 |
| The same, at 14 | 0.99 / 0.97 |
| The same, at 13 | 1.02 / 1.0007 |
| The same, at 12 | 1.03 / 1.004 |

**Nothing is frozen and no accent is scored.** Step 3 waits on your answer.

### 2026-11-07, your decision: a bar of 12 for those two pairs
**Your answer:** "A bar of 12 for those two".
- **Inconclusive against muted and against ink** need a CIEDE2000 difference of at least 12 in
  normal vision, instead of 20. They keep 10 under each simulated deficiency.
- **Every other pair** keeps the thresholds above. Inconclusive stays a warm grey, within its
  §6 range.
- **Step 1 runs again** with this as its only change: `--relax=muted:inconclusive=12,ink:inconclusive=12`.

You also approved the four downloads: `@fontsource-variable/source-serif-4@5.3.1`,
`@fontsource-variable/inter@5.3.0`, `@fontsource-variable/jetbrains-mono@5.3.0` and
`katex@0.19.1`.

### 2026-11-07, step 1 done: the values are frozen, before either accent is scored
**The search with your bar of 12**, at 64 restarts × 20,000 steps:

| Seed | Dark | Light |
| --- | --- | --- |
| 20261107 | 1.0325 | 1.0041 |
| 7 | 1.0325 | 1.0059 |

**Which result was taken:**
- The best in each theme: the light values are seed 7's.
- In dark the two seeds tie, so the registered default seed (20261107) is taken.
- Every pair passes. The closest pairs are within 3% (dark) and 0.6% (light) of their bars.

| Member | Name | Dark | Light |
| --- | --- | --- | --- |
| working | cobalt | `#6d80be` (OKLCH 0.611, 0.097, 270.3°) | `#0b1155` (OKLCH 0.235, 0.12, 269.4°) |
| waiting | slate | `#93bcce` (OKLCH 0.772, 0.051, 226.6°) | `#254b5a` (OKLCH 0.391, 0.05, 226°) |
| blocked | amber | `#a87a00` (OKLCH 0.609, 0.126, 82.1°) | `#aa5d00` (OKLCH 0.557, 0.131, 59.4°) |
| failed | vermilion | `#de765e` (OKLCH 0.679, 0.135, 34.1°) | `#5a0e00` (OKLCH 0.305, 0.111, 33.6°) |
| supported | teal | `#009394` (OKLCH 0.601, 0.102, 195.6°) | `#007d7d` (OKLCH 0.534, 0.091, 194.8°) |
| refuted | violet | `#df8df8` (OKLCH 0.766, 0.17, 318°) | `#834bbb` (OKLCH 0.532, 0.172, 304.2°) |
| inconclusive | warm grey | `#b8ada8` (OKLCH 0.755, 0.015, 46.2°) | `#453c38` (OKLCH 0.364, 0.014, 45.5°) |
| exploratory | sand | `#d5bf72` (OKLCH 0.807, 0.1, 93.9°) | `#5e4a00` (OKLCH 0.418, 0.085, 90.9°) |
| ink | ink (fixed) | `#ece8e0` (OKLCH 0.932, 0.012, 84.6°) | `#1b1a17` (OKLCH 0.218, 0.006, 91.6°) |
| muted | muted (fixed) | `#8f8a80` (OKLCH 0.635, 0.016, 84.6°) | `#6b675f` (OKLCH 0.515, 0.013, 84.6°) |

**On these values:**
- **Rounding:** slate's dark value rounds to chroma 0.051 in 8-bit hex. The search held it at 0.05.
- **Dark light-theme hues:** several light-theme hues come out dark (working `#0b1155`, failed
  `#5a0e00`). The objective separates ten colors that all must reach 4.5:1 on paper, and that
  leaves little room.
- **Your approval:** you approve each view in context in U1.4.

These values are now fixed for step 3.

### 2026-11-07, steps 2 and 3 (`ui/scripts/color-decide.ts`)
**Step 2, the data palette.**
- **Dark:** keeps all seven Okabe–Ito colors.
- **Light:** keeps four: bluish green, blue, vermillion and reddish purple. Orange (2.25:1), sky
  blue (2.31:1) and yellow (1.32:1) fall below 3:1 on the white canvas.

**Step 3: neither candidate passes, so you are asked.**
- **Rose: 0.438.** Its worst pair is dark, against inconclusive, under protanopia.
- **Leaf green: 0.386.** Its worst pair is dark, against exploratory, under protanopia.

**Measured for your decision, not part of the registered test:**
- **The best possible accent against the frozen ten,** any hue, 4.5:1: 1.13 dark, 0.96 light. **No
  accent of any hue fits in the light theme at 4.5:1.**
- **All eleven searched together at 4.5:1:**
  - rose: 1.02 / 0.99;
  - leaf green: 1.03 / 0.97.

  Both fall short in light.
- **All eleven together at your approved 3:1 bar,** instead of the 4.5:1 added on 2026-11-07:
  - rose: 1.20 / 1.16;
  - leaf green: 1.17 / 1.11.

  Both pass, and rose scores higher.

### 2026-11-07, your decision: hues as marks, at 3:1
**Your answer:** "Hues as marks, at 3:1".
- **The 4.5:1 floor added on 2026-11-07 (clarification 3) is withdrawn.** The semantic hues and the
  accent are held to your approved 3:1 against the base and the panel, the test's own bar.
- **Hues color marks, not words:** glyphs, tags, bars and borders. Words stay in the text colors.
- **Today's colored words** (`text-red`, `text-amber`…) get darker or lighter text versions of
  their hues, at 4.5:1, until U1.4 restyles them. Those versions are text, checked by the contrast
  test (U1-K1).
- **Step 1 runs again, now with the accent.** All eleven members are searched together, with your
  bar of 12 for the two inconclusive pairs. The accent is searched in each family:
  - rose: hues 345°–25°;
  - leaf green: hues 115°–155°.

  Both families run at the same effort (64 restarts × 20,000 steps, seeds 20261107 and 7). **The
  family with the higher best margin ships,** and its values are frozen. Step 1's earlier freeze
  (43fdd14) is superseded.

### 2026-11-07, step 1 again, with the accent: rose ships, and the values are frozen
**The joint search** ran at your 3:1 bar with the bar of 12 for the two inconclusive pairs: 64
restarts × 20,000 steps, seeds 20261107 and 7, for each accent family. A family's score is its
weaker theme's best.

| Family | Best dark | Best light | Score |
| --- | --- | --- | --- |
| Rose (345°–25°) | 1.1984 (seed 7) | 1.1639 (seed 20261107) | **1.1639** |
| Leaf green (115°–155°) | 1.2117 (both seeds) | 1.1349 (seed 20261107) | 1.1349 |

**Rose ships:** 1.16 against 1.13, not a tie to two decimals. The values frozen are the best in
each theme, as the table shows. They supersede the freeze of 43fdd14.

| Member | Name | Dark | Light |
| --- | --- | --- | --- |
| working | cobalt | `#7ca0ff` (OKLCH 0.72, 0.144, 267.1°) | `#00437c` (OKLCH 0.381, 0.113, 251.8°) |
| waiting | slate | `#4f6781` (OKLCH 0.505, 0.051, 250.9°) | `#818eae` (OKLCH 0.648, 0.05, 267.7°) |
| blocked | amber | `#fdc33c` (OKLCH 0.848, 0.156, 83.9°) | `#a45a00` (OKLCH 0.543, 0.128, 59.8°) |
| failed | vermilion | `#f86820` (OKLCH 0.689, 0.192, 42.6°) | `#900005` (OKLCH 0.411, 0.168, 28.3°) |
| supported | teal | `#7cf2fb` (OKLCH 0.896, 0.107, 202°) | `#008182` (OKLCH 0.547, 0.093, 195.7°) |
| refuted | violet | `#b14cc7` (OKLCH 0.596, 0.2, 320.1°) | `#9045c7` (OKLCH 0.547, 0.197, 307.6°) |
| inconclusive | warm grey | `#c4b0a4` (OKLCH 0.771, 0.029, 53.1°) | `#4c4034` (OKLCH 0.38, 0.026, 66.9°) |
| exploratory | sand | `#875d14` (OKLCH 0.511, 0.1, 75.5°) | `#9c8f43` (OKLCH 0.645, 0.098, 99.7°) |
| accent | the human accent: rose | `#ff8dc3` (OKLCH 0.782, 0.15, 351.3°) | `#651e46` (OKLCH 0.361, 0.111, 349.3°) |
| ink | ink (fixed) | `#ece8e0` (OKLCH 0.932, 0.012, 84.6°) | `#1b1a17` (OKLCH 0.218, 0.006, 91.6°) |
| muted | muted (fixed) | `#8f8a80` (OKLCH 0.635, 0.016, 84.6°) | `#6b675f` (OKLCH 0.515, 0.013, 84.6°) |

**On these values:**
- **The tightest marks:** a few reach just over 3:1 on the base or the panel: slate, and dark
  sand. That is your bar for marks.
- **Words:** each hue's words use its text version, at 4.5:1 (§6, "hues as marks").
- **The pre-registered candidates:** their exact values (§5) both failed step 3 against the 4.5:1
  set and were not used. The family decided, as your choice ("the test decides") intended.

### Log of value changes (step 1)
None after this freeze.
