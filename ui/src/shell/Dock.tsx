// U1.3: the bottom dock (docs/U1-3-SHELL.md §7): below the main area and the side panel, resized by its
// top edge (pointer or keyboard), its height saved as `dockHeight` on release. Its tabs: a project's
// terminal, named for its project, and an experiment's run log. Every tab stays mounted while the
// dock is open, so switching tabs never ends a terminal's session; closing a tab does. ⌘W closes
// the open tab while the focus is in the dock (but not in the terminal, whose keys are the shell's).
import { configSeed, IdentityGlyph } from "../components/Identity";
import { useQueries, useQuery } from "@tanstack/react-query";
import { api, type Experiment } from "../api";
import { TabList, TabPanel, useTabIds } from "../components/Tabs";
import { cx } from "../cx";
import { RunLogs } from "../panel/ExperimentsPane";
import { TerminalView } from "../panel/Terminal";
import { useCommand } from "./commands";
import { activateDockTab, closeDockTab, useDock, type DockTab } from "./dockState";
import { Resizer } from "./Resizer";
import { useUiState } from "./uiState";

export const DOCK_MIN = 120;
export const DOCK_DEFAULT = 280;

export function Dock() {
  const { tabs, active } = useDock();
  const { ui, follow, save } = useUiState();
  const ids = useTabIds("dock");
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects, enabled: tabs.length > 0 });
  // The log tabs' projects' experiments, for their titles.
  const logProjects = [...new Set(tabs.flatMap((t) => (t.kind === "log" ? [t.projectId] : [])))];
  const lists = useQueries({ queries: logProjects.map((p) => ({ queryKey: ["experiments", p], queryFn: () => api.experiments(p) })) });
  useCommand("close-tab:dock", () => closeDockTab(active), tabs.length > 0);
  if (tabs.length === 0) return null;

  const projectName = (id: string) => projects.data?.find((p) => p.id === id)?.name ?? "a project";
  const experimentOf = (t: DockTab & { kind: "log" }): Experiment | null => lists[logProjects.indexOf(t.projectId)]?.data?.find((e) => e.id === t.experimentId) ?? null;
  const label = (t: DockTab) => (t.kind === "terminal" ? `Terminal · ${projectName(t.projectId)}` : `Log · ${experimentOf(t)?.title ?? t.experimentId}`);
  const max = Math.max(DOCK_MIN, Math.round(window.innerHeight * 0.7));
  const height = Math.min(max, Math.max(DOCK_MIN, ui?.dockHeight ?? DOCK_DEFAULT));
  return (
    <section aria-label="Dock" data-dock className="relative flex shrink-0 flex-col border-t border-border bg-background" style={{ height }}>
      <Resizer label="Resize the dock" edge="top" value={height} min={DOCK_MIN} max={max} onResize={(h) => follow({ dockHeight: h })} onResizeEnd={(h) => save({ dockHeight: h })} />
      <div className="flex h-9 shrink-0 items-end border-b border-border ps-2 pe-1">
        <TabList
          label="Dock"
          tabs={tabs.map((t) => {
            // U1.5: a log's tab carries its experiment's identity glyph.
            const e = t.kind === "log" ? experimentOf(t) : null;
            return { id: t.key, label: label(t), icon: e ? <IdentityGlyph seed={configSeed(e.command, e.config)} size={12} /> : undefined };
          })}
          value={active}
          ids={ids}
          onSelect={activateDockTab}
          onClose={closeDockTab}
          closeLabel={() => "Close tab (⌘ W)"}
          className="flex min-w-0 flex-1 items-end gap-0.5 overflow-x-auto"
          tabClassName={(selected) => cx("mb-[-1px] h-8 gap-1.5 rounded-t-md border px-2.5 text-sm", selected ? "border-border border-b-background bg-background text-text" : "border-transparent text-subtext hover:text-text")}
        />
      </div>
      {tabs.map((t) => (
        <TabPanel key={t.key} id={t.key} ids={ids} className={cx("min-h-0 flex-1 flex-col", t.key === active ? "flex" : "hidden")}>
          {t.kind === "terminal" ? (
            <TerminalView projectId={t.projectId} label={`Terminal · ${projectName(t.projectId)}`} />
          ) : experimentOf(t) ? (
            <RunLogs experiment={experimentOf(t)!} />
          ) : (
            <p className="m-0 p-3 text-sm text-subtext">{lists[logProjects.indexOf(t.projectId)]?.isLoading ? "Loading…" : "This experiment isn't in its project any more."}</p>
          )}
        </TabPanel>
      ))}
    </section>
  );
}
