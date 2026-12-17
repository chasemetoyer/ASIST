// U1.7 (docs/U1-7-PERFORMANCE.md §3.1): what loads on use (the explorers, the pages, the experiments tree and
// the markdown renderer), and the warm-up that fetches it in the background once the first view is drawn.
// Each part is a component that loads its code the first time it's drawn, behind a loading step. Once the
// warm-up (or an earlier use) has its code, it draws at once, with no loading step: a plain React.lazy
// would still suspend for a tick on its first draw, even with its code fetched.
import { createElement, lazy, type ComponentType } from "react";

type Part<P> = ComponentType<P> & { fetch: () => Promise<ComponentType<P>> };

function onUse<P extends object>(load: () => Promise<ComponentType<P>>): Part<P> {
  let ready: ComponentType<P> | null = null;
  let loading: Promise<ComponentType<P>> | null = null;
  const fetch = () => (loading ??= load().then((component) => (ready = component)));
  // `ready` is set before React.lazy's own promise resolves (it waits on `fetch`), so a part drawn through
  // Lazy is never kept with `ready` unset: drawing the component itself from then on never remounts it.
  const Lazy = lazy(() => fetch().then((component) => ({ default: component }))) as unknown as ComponentType<P>;
  function Drawn(props: P) {
    return createElement(ready ?? Lazy, props);
  }
  return Object.assign(Drawn, { fetch });
}

export const ActivityTimeline = onUse(() => import("./views/ActivityTimeline").then((m) => m.default));
export const TaskExplorer = onUse(() => import("./views/TaskExplorer").then((m) => m.default));
export const ExperimentExplorer = onUse(() => import("./views/ExperimentExplorer").then((m) => m.default));
export const ResearchMemory = onUse(() => import("./views/ResearchMemory").then((m) => m.default));
export const ComputePage = onUse(() => import("./pages/ComputePage").then((m) => m.ComputePage));
export const EnvironmentPage = onUse(() => import("./pages/EnvironmentPage").then((m) => m.EnvironmentPage));
export const SettingsPage = onUse(() => import("./pages/SettingsPage").then((m) => m.SettingsPage));
export const SkillsPage = onUse(() => import("./pages/SkillsPage").then((m) => m.SkillsPage));
export const AgentsPage = onUse(() => import("./pages/AgentsPage").then((m) => m.AgentsPage));
export const HarnessPage = onUse(() => import("./pages/HarnessPage").then((m) => m.HarnessPage));
export const InstancesPage = onUse(() => import("./pages/InstancesPage").then((m) => m.InstancesPage));
export const ProvidersPage = onUse(() => import("./pages/ProvidersPage").then((m) => m.ProvidersPage));
// U2.1: the Overview, the start page.
export const OverviewPage = onUse(() => import("./pages/OverviewPage").then((m) => m.OverviewPage));
export const ExperimentTree = onUse(() => import("./panel/ExperimentTree").then((m) => m.default));
export const Markdown = onUse(() => import("./chat/Markdown").then((m) => m.default));

const PARTS: Part<never>[] = [OverviewPage, ActivityTimeline, TaskExplorer, ExperimentExplorer, ResearchMemory, AgentsPage, HarnessPage, ProvidersPage, SettingsPage, ComputePage, EnvironmentPage, InstancesPage, SkillsPage, ExperimentTree, Markdown] as Part<never>[];

type Idle = Window & { requestIdleCallback?: (run: () => void, options?: { timeout: number }) => number; cancelIdleCallback?: (id: number) => void };

/** Fetches every part's code, and the terminal's, when the window is next idle (or after a second where it
 *  can't say: WebKit). Returns a cancel. */
export function warmUp(): () => void {
  const fetchAll = () => void Promise.allSettled([...PARTS.map((part) => part.fetch()), import("@xterm/xterm"), import("@xterm/addon-fit")]);
  const w = window as Idle;
  if (w.requestIdleCallback) {
    const id = w.requestIdleCallback(fetchAll, { timeout: 3000 });
    return () => w.cancelIdleCallback?.(id);
  }
  const id = setTimeout(fetchAll, 1000);
  return () => clearTimeout(id);
}
