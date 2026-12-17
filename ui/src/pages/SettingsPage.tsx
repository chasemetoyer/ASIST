import { Wordmark } from "../components/Identity";
import { useUrlParams } from "../shell/openParam";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Monitor, Moon, RefreshCw, Sun } from "lucide-react";
import { api, presence } from "../api";
import type { Thresholds } from "../stagnation";
import { applyTheme, isThemePreference, readTheme, type ThemePreference } from "../desktop";
import { Button, cx, PageHeader } from "../ui";
import { useEffect, useState } from "react";
import { TEXT_SCALES, type Appearance } from "../appearance";
import { applyAppearance, useAppearance, whileSaving } from "../appearanceDom";
import { JudgeCard } from "../panel/ResearchPane";
import { useUiState } from "../shell/uiState";
import { GROUPS, PAGE_LABEL, type PageId } from "../shell/nav";
import { isPinned, moveGroup, orderedGroups, readInspectorPosition, readRailOrder, readRailPinned, togglePin, type Pin } from "../shell/layoutPrefs";
import { SELECT } from "../components/formClasses";
import { InlineError } from "../components/InlineError";
import { Marked } from "../components/Mark";
import { usePresenceWhy } from "../components/PresenceWhy";
import { Explained } from "../components/Explained";
import { StateLine } from "../components/StateLine";
import { SETTINGS_SECTIONS, settingsStateLine } from "../views/settings";

function Card({ children }: { children: React.ReactNode }) {
  return <div className="rounded-xl border border-border-variant px-5">{children}</div>;
}

function Row({ title, description, control }: { title: string; description?: string; control: React.ReactNode }) {
  return (
    <div className="flex items-center gap-6 border-b border-border-variant py-5 last:border-b-0">
      <div className="min-w-0 flex-1">
        <div className="text-base">{title}</div>
        {description && <p className="mt-1 mb-0 text-sm leading-relaxed text-subtext">{description}</p>}
      </div>
      {control}
    </div>
  );
}

/** R1.3's thresholds: when a profile's harness version is proposed for an improvement attempt. */
function StagnationThresholds() {
  const client = useQueryClient();
  const current = useQuery({ queryKey: ["stagnation-settings"], queryFn: api.stagnationSettings });
  const [edit, setEdit] = useState<Partial<Thresholds>>({});
  const [error, setError] = useState<string | null>(null);
  // ST-9 (U1.4): why Save is off without you at the window.
  const why = usePresenceWhy();
  const t = current.data?.thresholds;
  if (!t) return null;
  const value = (k: keyof Thresholds) => edit[k] ?? t[k];
  const field = (k: keyof Thresholds, label: string, step: number) => (
    <label className="flex items-center gap-2 text-sm">
      {label}
      <input type="number" step={step} value={value(k)} onChange={(e) => setEdit({ ...edit, [k]: Number(e.target.value) })} className="w-20 rounded border border-border bg-transparent px-2 py-1 font-mono text-text" />
    </label>
  );
  const save = async () => {
    setError(null);
    try {
      await api.setStagnationSettings(edit);
      setEdit({});
      await client.invalidateQueries({ queryKey: ["stagnation-settings"] });
    } catch (e) {
      setError((e as Error).message);
    }
  };
  return (
    <Card>
      <div className="py-5">
        {/* U2.6: its first sentence in view, the rest one step away. */}
        <Explained about="recurring difficulties" className="mt-0 mb-3 text-sm leading-relaxed text-subtext" text="MROS proposes an improvement attempt for a profile's harness version, on one runtime, when failures that count recur on different tickets within the window, when one ticket's consecutive attempts fail the same criterion (demonstrated stagnation, weaker evidence), or when its cost per completed ticket is far above its earlier versions'. A negative result or an environmental limit never counts, and no turn counts toward two proposals. A proposal changes nothing: you decide." />
        <div className="flex flex-wrap items-center gap-4">
          {field("windowDays", "Window, days", 1)}
          {field("minTickets", "Tickets", 1)}
          {field("costRatio", "Cost ratio", 0.1)}
          {field("minCompleted", "Completed tickets each side", 1)}
          {field("stagnationAttempts", "Attempts of one ticket", 1)}
          <Button disabled={!presence || Object.keys(edit).length === 0} onClick={() => void save()} describedBy={why.describedBy}>Save</Button>
        </div>
        {why.note}
        <InlineError error={error} className="mt-2" />
      </div>
    </Card>
  );
}

/** A choice of one, as the theme's control has been since U1.1: a radio group of buttons. */
function Choice<T extends string | number>({ label, options, value, onChange }: { label: string; options: { id: T; label: string; icon?: React.ReactNode }[]; value: T; onChange: (value: T) => void }) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex shrink-0 rounded-md bg-surface p-0.5">
      {options.map((o) => (
        <button key={String(o.id)} type="button" role="radio" aria-checked={value === o.id} onClick={() => onChange(o.id)} className={cx("inline-flex items-center gap-1.5 rounded-[5px] px-3 py-1.5 text-base", value === o.id ? "bg-background text-text" : "text-subtext hover:text-text")}>
          {o.icon}{o.icon ? " " : null}{o.label}
        </button>
      ))}
    </div>
  );
}

/** An on/off switch, named by its row's title. */
function Switch({ label, on, onChange }: { label: string; on: boolean; onChange: (on: boolean) => void }) {
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={label} onClick={() => onChange(!on)} className={cx("inline-flex h-6 w-11 shrink-0 items-center rounded-full border px-0.5", on ? "justify-end border-text bg-text" : "justify-start border-control-border bg-surface")}>
      <span aria-hidden="true" className={cx("size-4 rounded-full", on ? "bg-background" : "bg-subtext")} />
    </button>
  );
}

/** U1.6 (batch 2): the rail's groups in your order, and your pins, kept in the layout state. */
function RailSettings() {
  const { ui, save } = useUiState();
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const order = readRailOrder(ui?.railOrder);
  const pins = readRailPinned(ui?.railPinned);
  const [choice, setChoice] = useState("");
  const nameOf = (p: Pin) => (p.kind === "page" ? PAGE_LABEL[p.id] : projects.data?.find((x) => x.id === p.id)?.name);
  const shown = pins.filter((p) => nameOf(p));
  const pages = GROUPS.flatMap((g) => g.pages).filter((id) => !isPinned(pins, { kind: "page", id }));
  const open = (projects.data ?? []).filter((x) => !isPinned(pins, { kind: "project", id: x.id }));
  const pin = () => {
    const [kind, id] = choice.split(":");
    if (kind === "page" || kind === "project") save({ railPinned: togglePin(pins, kind === "page" ? { kind, id: id as PageId } : { kind, id }) });
    setChoice("");
  };
  return (
    <Card>
      <div className="border-b border-border-variant py-5">
        <div className="text-base">The groups' order</div>
        <p className="mt-1 mb-3 text-sm leading-relaxed text-subtext">⌘1–5 follow the order shown. Workspace keeps the rail's remaining height wherever it sits.</p>
        <ol aria-label="The rail's groups, in order" className="m-0 flex list-none flex-col gap-1.5 p-0">
          {orderedGroups(order).map((g, i) => (
            <li key={g.id} className="flex items-center gap-2 text-sm">
              <span className="w-6 font-mono text-subtext">⌘{g.n}</span>
              <span className="min-w-0 flex-1">{g.label}</span>
              <Button disabled={i === 0} onClick={() => save({ railOrder: moveGroup(order, g.id, -1) })}><span className="sr-only">Move {g.label} up</span><span aria-hidden="true">Up</span></Button>
              <Button disabled={i === order.length - 1} onClick={() => save({ railOrder: moveGroup(order, g.id, 1) })}><span className="sr-only">Move {g.label} down</span><span aria-hidden="true">Down</span></Button>
            </li>
          ))}
        </ol>
      </div>
      <div className="py-5">
        <div className="text-base">Pinned</div>
        <Explained about="pinned pages" className="mt-1 mb-3 text-sm leading-relaxed text-subtext" text="Pinned pages and projects sit at the top of the rail. A pinned page stays in its group too; a pinned project moves up with its chats. Each rail entry and project has a pin button as well, shown on hover and on keyboard focus." />
        {shown.length ? (
          <ul aria-label="Pinned to the top" className="m-0 mb-3 flex list-none flex-col gap-1.5 p-0">
            {shown.map((p) => (
              <li key={`${p.kind}:${p.id}`} className="flex items-center gap-2 text-sm">
                <span className="min-w-0 flex-1 truncate">{nameOf(p)} <span className="text-subtext">({p.kind === "page" ? "page" : "project"})</span></span>
                <Button onClick={() => save({ railPinned: togglePin(pins, p) })}><span className="sr-only">Unpin {nameOf(p)}</span><span aria-hidden="true">Unpin</span></Button>
              </li>
            ))}
          </ul>
        ) : (
          <p className="mt-0 mb-3 text-sm text-subtext">Nothing pinned.</p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <select aria-label="Pin a page or a project" value={choice} onChange={(e) => setChoice(e.target.value)} className={cx(SELECT, "min-w-0")}>
            <option value="">Choose a page or a project…</option>
            {pages.map((id) => <option key={id} value={`page:${id}`}>{PAGE_LABEL[id]} (page)</option>)}
            {open.map((x) => <option key={x.id} value={`project:${x.id}`}>{x.name} (project)</option>)}
          </select>
          <Button disabled={!choice} onClick={pin}>Pin</Button>
        </div>
      </div>
    </Card>
  );
}

// U2.7: the heading scale every page has: sections at 20 px, sub-sections at 16 px.
const H2 = "mt-10 mb-3 text-xl font-semibold";
const H3 = "mb-3 text-base font-semibold";

export function SettingsPage() {
  const client = useQueryClient();
  const settings = useQuery({ queryKey: ["settings"], queryFn: api.settings });
  const harnesses = useQuery({ queryKey: ["harnesses"], queryFn: api.harnesses });
  // U2.6: the claim judge's calibration, for the line of state (the judge's card reads it too).
  const judge = useQuery({ queryKey: ["judge"], queryFn: api.judge });
  const runtime = useQuery({ queryKey: ["runtime"], queryFn: api.runtime });
  // U1.5: the rail's footer opens About (?section=about), read once and dropped from the address; a count,
  // so a second click scrolls again. U1.6: while the jump is pending, any change in the page's height
  // brings About back into view, so a section whose data arrives later (the claim judge's, the
  // thresholds') can't push it off the screen. Pending until you scroll, click or press a key, or 5 s.
  const [toAbout, setToAbout] = useState(0);
  useUrlParams({ section: (v) => { if (v === "about") setToAbout((n) => n + 1); } });
  useEffect(() => {
    if (!toAbout) return;
    const bring = () => document.getElementById("about")?.scrollIntoView({ block: "start" });
    const frame = requestAnimationFrame(bring);
    const watch = new ResizeObserver(() => bring());
    const page = document.getElementById("about")?.parentElement;
    if (page) watch.observe(page);
    const yours = ["wheel", "pointerdown", "keydown", "touchstart"] as const;
    const stop = () => {
      cancelAnimationFrame(frame);
      watch.disconnect();
      clearTimeout(timer);
      for (const e of yours) window.removeEventListener(e, stop, true);
    };
    for (const e of yours) window.addEventListener(e, stop, true);
    const timer = setTimeout(stop, 5000);
    return stop;
  }, [toAbout]);
  const [chosen, setTheme] = useState<ThemePreference | null>(null);
  const [themeError, setThemeError] = useState<unknown>(null);
  // The server's setting is the source (U1.1); until it loads, the page's own copy.
  const theme: ThemePreference = chosen ?? (isThemePreference(settings.data?.theme) ? settings.data.theme : readTheme());
  const save = async (patch: Parameters<typeof api.saveSettings>[0]) => {
    await api.saveSettings(patch);
    await client.invalidateQueries({ queryKey: ["settings"] });
  };
  // ST-2 (U1.4): a theme that fails to save says so.
  const chooseTheme = (value: ThemePreference) => {
    setTheme(value);
    applyTheme(value);
    setThemeError(null);
    save({ theme: value }).catch(setThemeError);
  };
  // U1.6: density, text size and motion apply at once, and are saved to your settings; one that fails
  // to save says so, under the card, as the theme does.
  const appearance = useAppearance();
  const { ui, save: saveUi } = useUiState();
  const [appearanceError, setAppearanceError] = useState<unknown>(null);
  const choose = (patch: Partial<Appearance>) => {
    applyAppearance({ ...appearance, ...patch });
    setAppearanceError(null);
    whileSaving(save(patch)).catch(setAppearanceError);
  };
  const themes: { id: ThemePreference; label: string; icon: React.ReactNode }[] = [
    { id: "system", label: "System", icon: <Monitor size={15} /> },
    { id: "light", label: "Light", icon: <Sun size={15} /> },
    { id: "dark", label: "Dark", icon: <Moon size={15} /> },
  ];
  return (
    <>
      <PageHeader title="Settings" />
      {/* U2.6 (docs/U2-6-RESEARCH-EXPERIMENTS-SETTINGS.md §4): the line of state, then the page's sections. */}
      <StateLine className="mt-0 mb-2">
        {settingsStateLine({
          theme, density: appearance.density, textScale: appearance.textScale, reduceMotion: appearance.reduceMotion,
          harnesses: harnesses.data ? { available: harnesses.data.filter((h) => h.installed).length, all: harnesses.data.length } : null,
          judge: judge.data ? !!judge.data.vouching : null,
        })}
      </StateLine>
      <nav aria-label="Settings' sections" className="mt-0 mb-8 flex flex-wrap gap-x-4 gap-y-1 text-sm" data-section-links>
        {SETTINGS_SECTIONS.map((x) => (
          <button key={x.id} type="button" className="text-subtext underline hover:text-text" onClick={() => document.getElementById(x.id)?.scrollIntoView({ block: "start" })}>{x.label}</button>
        ))}
      </nav>
      <h2 id="settings-appearance" className="mt-0 mb-3 text-xl font-semibold">Appearance</h2>
      <Card>
        <Row title="Theme" control={<Choice label="Theme" options={themes} value={theme} onChange={chooseTheme} />} />
        <Row
          title="Density"
          description="For lists and tables: compact rows, or comfortable ones with more room. Reading text keeps its spacing in both."
          control={<Choice label="Density" options={[{ id: "compact", label: "Compact" }, { id: "comfortable", label: "Comfortable" }]} value={appearance.density} onChange={(density) => choose({ density })} />}
        />
        <Row
          title="Text size"
          description="All text, and the spacing set with it, from 90% to 130%."
          control={<Choice label="Text size" options={TEXT_SCALES.map((s) => ({ id: s, label: `${s}%` }))} value={appearance.textScale} onChange={(textScale) => choose({ textScale })} />}
        />
        <Row
          title="Reduce motion"
          description="Turns off every transition and animation. Your system's own reduced-motion setting does the same."
          control={<Switch label="Reduce motion" on={appearance.reduceMotion} onChange={(reduceMotion) => choose({ reduceMotion })} />}
        />
        <Row
          title="Inspector"
          description="Where an opened task, event or record shows in Tasks, Activity and Research Memory: beside the list, or under it."
          control={<Choice label="Inspector" options={[{ id: "right", label: "Right" }, { id: "bottom", label: "Bottom" }]} value={readInspectorPosition(ui?.inspectorPosition)} onChange={(inspectorPosition) => saveUi({ inspectorPosition })} />}
        />
        {/* R4 and R5 (approved 2026-11-07): the Colored markdown switch, which nothing read, and the fixed
            "Language: English" are gone; their stored setting is untouched. */}
      </Card>
      <InlineError error={themeError ?? appearanceError} className="mt-2" />
      <h3 id="settings-rail" className={cx(H3, "mt-8")}>Rail</h3>
      <RailSettings />
      {/* R3 (approved 2026-11-07): the GitHub publishing switch, always off, is gone. */}

      {/* U1.6: the harnesses and the recurring-difficulty thresholds, under Agents. */}
      <h2 id="settings-agents" className={H2}>Agents</h2>
      <h3 className={H3}>Harnesses</h3>
      <div className="mb-3 flex gap-2">
        <Button onClick={() => void client.invalidateQueries({ queryKey: ["harnesses"] })}><RefreshCw size={14} /> Refresh</Button>
      </div>
      <div className="flex flex-col gap-3">
        {harnesses.data?.map((h) => (
          <div key={h.id} className="flex items-center gap-4 rounded-xl border border-border-variant px-5 py-4">
            <div className="min-w-0 flex-1">
              <div className="text-base">{h.name}</div>
              {/* A path that may be under your home folder: masked in U1's reference images. */}
              <div className="mt-0.5 font-mono text-xs text-subtext" data-private-path>{h.installed ? `${h.version ?? "installed"}${h.binPath ? ` · ${h.binPath}` : ""}` : "Not installed"}</div>
              <div className="mt-1 text-sm text-subtext">{h.note}</div>
            </div>
            {h.installed ? <Marked tone="ok" className="text-sm">Available</Marked> : <Marked tone="warn" className="text-sm">Install needed</Marked>}
          </div>
        ))}
      </div>

      <h3 className={cx(H3, "mt-8")}>Recurring difficulties</h3>
      <StagnationThresholds />

      {/* U1.6 (your answer): MROS's claim judge, which sets the judge for later mandates in every project.
          It also stays in each project's Research pane. */}
      <h2 id="settings-research" className={H2}>Research</h2>
      <JudgeCard />

      <h2 id="settings-storage" className={H2}>Storage</h2>
      <Card>
        <Row title="Data directory" description="The local database, run logs and artifacts. Override with MROS_DATA_DIR." control={<code className="max-w-[55%] truncate font-mono text-sm text-subtext" data-private-path>{runtime.data?.dataDir}</code>} />
      </Card>
      {/* U1.5 (docs/U1-5-IDENTITY.md §2.2): About, the only place the long form appears, and always with its
          clarifying line. The version moved here from Storage. */}
      <h2 id="about" className={H2}>About</h2>
      <Card>
        <div className="border-b border-border-variant py-5" data-about>
          <Wordmark className="text-display text-text" />
          <p className="mt-1 mb-0 text-base text-text">Autonomous Synthesis and Iterative Self-Training Lab</p>
          <p className="mt-2 mb-0 text-sm leading-relaxed text-subtext" data-clarifying-line>In A.S.I.S.T., self-training means the lab revises its agents' working methods: their prompts, guardrails, skills and tool guidance. It never trains a model's weights.</p>
        </div>
        <Row title="Version" control={<span className="font-mono text-base">{runtime.data?.version}</span>} />
        <Row title="Its engine" description="MROS is the internal name of A.S.I.S.T.'s engine, its files and its API, so that's the name its own words use: “MROS's own check” is the engine's own check." control={null} />
      </Card>
    </>
  );
}
