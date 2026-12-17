"""U1.1: writes ui/src/styles/theme.css from the frozen values (no hex typed by hand).
python3 -I scripts/theme-write.py scripts/theme-values.json src/styles/theme.css
VALUES.json: {"light": {...}, "dark": {...}}, each with the eleven hues, the derived neutrals, the
text versions and the data palette."""
import json
import sys

v = json.load(open(sys.argv[1]))
TABLE = {
    "light": {"canvas": "#ffffff", "base": "#f7f5f0", "panel": "#ffffff", "hairline": "#e2ded6", "ink": "#1b1a17", "subtext": "#4a4741", "muted": "#6b675f"},
    "dark": {"canvas": "#0b0b0b", "base": "#111110", "panel": "#1a1917", "hairline": "#2e2c29", "ink": "#ece8e0", "subtext": "#b9b3a8", "muted": "#8f8a80"},
}
HUES = [("cobalt", "working"), ("slate", "waiting"), ("amber", "blocked"), ("vermilion", "failed"), ("teal", "supported"), ("violet", "refuted"), ("warm-grey", "inconclusive"), ("sand", "exploratory"), ("accent", "accent")]


def primitives(theme):
    t, x = TABLE[theme], v[theme]
    lines = [
        f"  /* Design A's neutrals ({'paper' if theme == 'light' else 'graphite'}), from the design system's table. */",
        f"  --p-canvas: {t['canvas']};", f"  --p-base: {t['base']};", f"  --p-panel: {t['panel']};", f"  --p-hairline: {t['hairline']};",
        f"  --p-ink: {t['ink']};", f"  --p-subtext: {t['subtext']};", f"  --p-muted: {t['muted']};",
        "  /* Derived from the table (ui/scripts/color-derive.ts): a quiet fill, the hover, the control border (3:1). */",
        f"  --p-fill: {x['fill']};", f"  --p-hover: {x['hover']};", f"  --p-line-strong: {x['lineStrong']};", f"  --p-control: {x['control']};", f"  --p-selection: {x['selection']};",
        "  /* The semantic hues: step 1's frozen values (docs/U1-1-COLOR-TEST.md §6). Marks, not words. */",
    ]
    for name, member in HUES:
        lines.append(f"  --p-{name}: {x['hues'][member]};")
    lines.append("  /* Their text versions, at 4.5:1 on every surface, for words until U1.4 (your decision). */")
    for name, member in HUES:
        lines.append(f"  --p-{name}-text: {x['text'][member]};")
    lines.append(f"  /* The data palette: Okabe–Ito, as step 2 kept it for this theme (figures only, never beside a")
    lines.append(f"     state chip or an outcome tag inside a plot). Past these, series are labelled directly. */")
    for i, (nm, hx) in enumerate(x["data"], 1):
        lines.append(f"  --data-{i}: {hx}; /* {nm} */")
    return "\n".join(lines)


css = f"""@import "tailwindcss";
@import "./fonts.css";

/* The macOS app, where the page runs under the titlebar's traffic lights. */
@custom-variant mac-titlebar (&:where(.mac-titlebar, .mac-titlebar *));
@custom-variant dark (&:where([data-theme="dark"], [data-theme="dark"] *));
/* U1.6: text larger than 100%. Not :where(), so it outranks the default it changes whatever the order. */
@custom-variant larger-text (html[data-text-scale="110"] &, html[data-text-scale="120"] &, html[data-text-scale="130"] &);

/* A.S.I.S.T.'s tokens, Design A (docs/ASIST-DESIGN-SYSTEM.md; U1.1). Three layers: primitives per
   theme, then semantic tokens, then component tokens and today's names as aliases. Every color
   lives here: tests/noLiteralColors.test.ts fails on a literal anywhere else. The values are checked
   by tests/contrast.test.ts (U1-K1) and tests/color.test.ts (U1-K4). */

/* ── 1. Primitives ── */
:root {{
{primitives("light")}
  color-scheme: light;
}}

:root[data-theme="dark"] {{
{primitives("dark")}
  color-scheme: dark;
}}

/* ── 2. Semantic tokens ── */
:root {{
  --surface-canvas: var(--p-canvas);
  --surface-base: var(--p-base);
  --surface-panel: var(--p-panel);
  --surface-fill: var(--p-fill);
  --surface-hover: var(--p-hover);
  --line: var(--p-hairline);
  --line-strong: var(--p-line-strong);
  --text-1: var(--p-ink);
  --text-2: var(--p-subtext);
  --text-3: var(--p-muted);

  /* Operational state (§5): a hue and a chip glyph. Done and queued are ink; cancelled is muted. */
  --status-queued: var(--p-ink);
  --status-working: var(--p-cobalt);
  --status-waiting: var(--p-slate);
  --status-blocked: var(--p-amber);
  --status-failed: var(--p-vermilion);
  --status-done: var(--p-ink);
  --status-cancelled: var(--p-muted);
  --status-working-text: var(--p-cobalt-text);
  --status-waiting-text: var(--p-slate-text);
  --status-blocked-text: var(--p-amber-text);
  --status-failed-text: var(--p-vermilion-text);

  /* Scientific outcome (§5): a hue and a tag; never red and green. Pre-registered is ink. */
  --outcome-pre-registered: var(--p-ink);
  --outcome-supported: var(--p-teal);
  --outcome-refuted: var(--p-violet);
  --outcome-inconclusive: var(--p-warm-grey);
  --outcome-exploratory: var(--p-sand);
  --outcome-supported-text: var(--p-teal-text);
  --outcome-refuted-text: var(--p-violet-text);
  --outcome-inconclusive-text: var(--p-warm-grey-text);
  --outcome-exploratory-text: var(--p-sand-text);
  /* A tag's tinted ground (U1.2): its outcome's hue, faint, under a word in the text color. */
  --outcome-pre-registered-tint: color-mix(in oklab, var(--p-ink) 8%, transparent);
  --outcome-supported-tint: color-mix(in oklab, var(--p-teal) 16%, transparent);
  --outcome-refuted-tint: color-mix(in oklab, var(--p-violet) 16%, transparent);
  --outcome-inconclusive-tint: color-mix(in oklab, var(--p-warm-grey) 16%, transparent);
  --outcome-exploratory-tint: color-mix(in oklab, var(--p-sand) 16%, transparent);

  /* A statement's facts take no hue (§2.4): marks and words in the text colors. */
  --facts: var(--p-subtext);

  /* The human accent: only on approvals, reviews and your notes. */
  --human-action: var(--p-accent);
  --human-action-text: var(--p-accent-text);
  /* Words set on the accent (an approval's button). */
  --human-action-fg: var(--p-base);

}}

/* ── 3. Component tokens ── */
:root {{
  --control-border: var(--p-control);
  --focus-ring: var(--p-ink);
  --primary: var(--p-ink);
  --primary-fg: var(--p-base);
  --tooltip-bg: var(--p-ink);
  --tooltip-fg: var(--p-base);
  --selection: var(--p-selection);
  /* The sweep grid (U1.2): values on one neutral ramp, drawn with an opacity; censored cells hatched. */
  --sweep-ramp: var(--p-subtext);
  --hatch: repeating-linear-gradient(45deg, var(--p-hairline) 0 2px, transparent 2px 6px);
  /* The logo keeps its colors until U1.5 draws A.S.I.S.T.'s wordmark. */
  --logo-ground: #2f4f9e;
  --logo-mark: #ffffff;

  /* Today's names, as aliases of Design A's values (U1.4 moves the views to the tokens above). */
  --base: var(--surface-base);
  --canvas: var(--surface-canvas);
  --panel: var(--surface-fill);
  --surface: var(--surface-fill);
  --surface-bright: var(--surface-panel);
  --highlight: var(--surface-hover);
  --text: var(--text-1);
  --subtext: var(--text-2);
  --muted: var(--text-3);
  --border: var(--line-strong);
  --border-variant: var(--line);
  --border-strong: var(--control-border);
  /* Today's colored words: each name now means its Design A state, in its text version. Green
     meant done or passed, which Design A writes in ink. */
  --accent-red: var(--status-failed-text);
  --accent-amber: var(--status-blocked-text);
  --accent-blue: var(--status-working-text);
  --accent-green: var(--status-done);
  --accent-teal: var(--outcome-supported-text);
  --accent-purple: var(--outcome-refuted-text);
  --dots: var(--line);
  --rail: var(--surface-base);
  --sans: "Inter", -apple-system, BlinkMacSystemFont, system-ui, sans-serif;
  --serif: "Source Serif 4", ui-serif, Georgia, serif;
  --mono: "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace;
  --titlebar: 2.75rem;
  --titlebar-lights: 5.125rem;
}}

/* In the desktop app the sidebar is left transparent over the window's material. */
.mac-titlebar {{
  --rail: transparent;
}}

@theme inline {{
  --color-background: var(--base);
  --color-canvas: var(--canvas);
  --color-panel: var(--panel);
  --color-surface: var(--surface);
  --color-surface-bright: var(--surface-bright);
  --color-highlight: var(--highlight);
  --color-text: var(--text);
  --color-subtext: var(--subtext);
  --color-muted: var(--muted);
  --color-primary: var(--primary);
  --color-primary-fg: var(--primary-fg);
  --color-border: var(--border);
  --color-border-variant: var(--border-variant);
  --color-border-strong: var(--border-strong);
  --color-red: var(--accent-red);
  --color-green: var(--accent-green);
  --color-blue: var(--accent-blue);
  --color-amber: var(--accent-amber);
  --color-teal: var(--accent-teal);
  --color-purple: var(--accent-purple);
  --color-rail: var(--rail);
  --color-line: var(--line);
  --color-control-border: var(--control-border);
  --color-status-working: var(--status-working);
  --color-status-waiting: var(--status-waiting);
  --color-status-blocked: var(--status-blocked);
  --color-status-failed: var(--status-failed);
  --color-status-done: var(--status-done);
  --color-status-cancelled: var(--status-cancelled);
  --color-outcome-pre-registered: var(--outcome-pre-registered);
  --color-outcome-supported: var(--outcome-supported);
  --color-outcome-refuted: var(--outcome-refuted);
  --color-outcome-inconclusive: var(--outcome-inconclusive);
  --color-outcome-exploratory: var(--outcome-exploratory);
  --color-outcome-supported-text: var(--outcome-supported-text);
  --color-outcome-refuted-text: var(--outcome-refuted-text);
  --color-outcome-inconclusive-text: var(--outcome-inconclusive-text);
  --color-outcome-exploratory-text: var(--outcome-exploratory-text);
  --color-human-action: var(--human-action);
  --color-human-action-text: var(--human-action-text);
  --color-human-action-fg: var(--human-action-fg);
  --color-logo-ground: var(--logo-ground);
  --color-logo-mark: var(--logo-mark);
  --font-sans: var(--sans);
  --font-serif: var(--serif);
  --font-mono: var(--mono);
  /* U1.4: the scale is 12, 13, 14, 16, 20, 24 and 32 px (design system §4); Tailwind lacks 13 and 32. */
  --text-dense: 0.8125rem;
  --text-dense--line-height: 1.45;
  --text-display: 2rem;
  --text-display--line-height: 1.2;
  --radius-sm: 6px;
  --radius-md: 8px;
  --radius-2xl: 1rem;
  --spacing-titlebar: var(--titlebar);
  --spacing-titlebar-lights: var(--titlebar-lights);
}}

html, body, #root {{ height: 100%; }}
body {{
  margin: 0;
  font-family: var(--sans);
  color: var(--text);
  -webkit-font-smoothing: antialiased;
  overflow: hidden;
}}
::selection {{ background: var(--selection); }}
/* Inputs, selects and textareas: their boundary reaches 3:1 (WCAG 2.2, 1.4.11; U1.2). Only where they
   use today's border-border, so no error border is hidden; unlayered, so it outranks the utility. */
input.border-border, select.border-border, textarea.border-border {{ border-color: var(--control-border); }}
button {{ cursor: default; }}
* {{ scrollbar-width: thin; scrollbar-color: var(--border) transparent; }}
:focus-visible {{ outline: 2px solid var(--focus-ring); outline-offset: 2px; }}

/* data-tip tooltips, rendered below the element. */
[data-tip] {{ position: relative; }}
[data-tip]::after {{
  content: attr(data-tip);
  position: absolute; top: calc(100% + 6px); left: 50%; transform: translateX(-50%);
  width: max-content; background: var(--tooltip-bg); color: var(--tooltip-fg);
  font-size: .75rem; font-weight: 500; line-height: 1; padding: 5px 8px; border-radius: 6px;
  white-space: nowrap; opacity: 0; visibility: hidden; pointer-events: none; z-index: 9999;
}}
[data-tip]:is(:hover, :focus-visible)::after {{ opacity: 1; visibility: visible; transition: opacity .12s .35s; }}
[data-tip-align="end"]::after {{ left: auto; right: 0; transform: none; }}

.md :where(p) {{ margin: 0 0 .75em; line-height: 1.6; }}
.md :where(ul, ol) {{ margin: 0 0 .75em; padding-left: 1.4em; }}
.md :where(code) {{ font-family: var(--mono); font-size: .9em; background: var(--surface); padding: .1em .3em; border-radius: 4px; }}
.md :where(pre) {{ background: var(--canvas); border: 1px solid var(--border-variant); border-radius: 8px; padding: .75em 1em; overflow-x: auto; }}
.md :where(pre code) {{ background: none; padding: 0; }}
/* Links are words: the text color, underlined. A hue would borrow a state's channel (§2.4). */
.md :where(a) {{ color: var(--text); text-decoration: underline; text-underline-offset: 2px; }}
.md :where(blockquote) {{ margin: 0 0 .75em; padding-left: .9em; border-left: 3px solid var(--border-variant); color: var(--subtext); }}
.md :where(table) {{ border-collapse: collapse; margin-bottom: .75em; }}
.md :where(th, td) {{ border: 1px solid var(--border-variant); padding: .3em .6em; }}

/* U1.4: reading text (design system §4): claims, reports, agent narratives and chat messages, in the
   serif at 16 px, a 1.6 line height and a 66-character measure. In the components layer, so a utility
   can still set what one view needs. */
@layer components {{
  .reading {{ font-family: var(--serif); font-size: 1rem; line-height: 1.6; max-width: 66ch; }}
}}

/* React Flow draws its own light defaults unless told otherwise: every color it uses, from tokens. */
.react-flow {{
  --xy-background-color: transparent;
  --xy-background-pattern-color: var(--line-strong);
  --xy-edge-stroke: var(--text-3);
  --xy-edge-stroke-selected: var(--text-2);
  --xy-connectionline-stroke: var(--text-3);
  --xy-edge-label-background-color: var(--surface-panel);
  --xy-edge-label-color: var(--text-1);
  --xy-handle-background-color: var(--text-3);
  --xy-handle-border-color: var(--surface-panel);
  --xy-node-color: var(--text-1);
  --xy-node-background-color: var(--surface-panel);
  --xy-node-border: 1px solid var(--line-strong);
  --xy-node-group-background-color: var(--surface-fill);
  --xy-node-boxshadow-hover: 0 1px 4px 1px var(--line);
  --xy-node-boxshadow-selected: 0 0 0 1px var(--focus-ring);
  --xy-selection-background-color: var(--selection);
  --xy-selection-border: 1px dotted var(--text-3);
  --xy-controls-button-background-color: var(--surface-panel);
  --xy-controls-button-background-color-hover: var(--surface-hover);
  --xy-controls-button-color: var(--text-1);
  --xy-controls-button-color-hover: var(--text-1);
  --xy-controls-button-border-color: var(--line);
  --xy-minimap-background-color: var(--surface-panel);
}}
.react-flow__attribution {{ display: none; }}

/* U1.6 (docs/U1-6-CUSTOMIZATION.md §4): text size is the page's root font size, so every size set in
   rem scales with it. 100% sets nothing, so the default is U1.5's look exactly. */
html[data-text-scale="90"] {{ font-size: 90%; }}
html[data-text-scale="110"] {{ font-size: 110%; }}
html[data-text-scale="120"] {{ font-size: 120%; }}
html[data-text-scale="130"] {{ font-size: 130%; }}

/* U1.6: reduced motion, by your switch or your Mac's own setting. Every transition and animation is
   off: the spinners stand still beside their words, and the tooltip appears without its fade. */
html[data-reduce-motion="on"] *, html[data-reduce-motion="on"] *::before, html[data-reduce-motion="on"] *::after {{
  animation: none !important; transition: none !important;
}}
@media (prefers-reduced-motion: reduce) {{
  *, *::before, *::after {{ animation: none !important; transition: none !important; }}
}}
"""
open(sys.argv[2], "w").write(css)
print("ok", sys.argv[2])
