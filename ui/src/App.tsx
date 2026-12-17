import { Suspense, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, type UiState } from "./api";
import { navigate, useLocation, withPane, type PaneView } from "./router";
import { PAGE_LABEL, type PageId } from "./shell/nav";
import { Sidebar } from "./shell/Sidebar";
import { ChatView } from "./chat/ChatView";
import { SidePanel } from "./panel/SidePanel";
import { staleLabel, useStaleSince } from "./data/stale";
import { runCommand, useCommand } from "./shell/commands";
import { Palette, type PaletteAction } from "./shell/Palette";
import { applyTheme, type ThemePreference } from "./desktop";
import { Dock } from "./shell/Dock";
import { openTerminal, persistDock, restoreDockTab, toggleTerminal } from "./shell/dockState";
import { useShortcuts } from "./shell/keyboard";
import { useNewChat } from "./shell/newChat";
import { Notice } from "./shell/Notice";
import { Breadcrumbs } from "./shell/Breadcrumbs";
import { titlebarHandlers } from "./desktop";
import { cx } from "./cx";
// U1.7: the explorers and the pages load on use, and are warmed once the first view is drawn (lazyParts.ts).
import { ActivityTimeline, AgentsPage, OverviewPage, ComputePage, EnvironmentPage, ExperimentExplorer, HarnessPage, InstancesPage, ProvidersPage, ResearchMemory, SettingsPage, SkillsPage, TaskExplorer, warmUp } from "./lazyParts";

// I1's new views: full width (your decision), each loaded when first opened.
const WIDE: Record<string, React.ComponentType> = { activity: ActivityTimeline, tasks: TaskExplorer, experiments: ExperimentExplorer, memory: ResearchMemory };

// Layout constants, re-implemented from OpenResearch (MIT): docs/reuse-ledger.md, "Layout constants".
export const RAIL_DEFAULT = 300, RAIL_MIN = 220, RAIL_MAX = 480, CHAT_MIN = 380, PANEL_MIN = 360;
export const defaultPanelWidth = (w: number) => Math.max(PANEL_MIN, Math.min(480, Math.round(w * 0.25)));

function useWindowWidth() {
  const [width, setWidth] = useState(window.innerWidth);
  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  return width;
}

export function App() {
  const { route, pane, pathname, href } = useLocation();
  const client = useQueryClient();
  const ui = useQuery({ queryKey: ["ui-state"], queryFn: api.uiState });
  // U1.6: your settings are read wherever you are, so a change made in another window applies here too: its
  // event invalidates them, and only a read in use is read again. The theme follows the same way.
  useQuery({ queryKey: ["settings"], queryFn: api.settings });
  // U1.7: once the first view is drawn, the rest of the app's code loads in the background (warm.ts).
  useEffect(() => warmUp(), []);
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const width = useWindowWidth();

  // A handle moving: the layout follows; its release saves once (U1.3).
  const followUi = (patch: Partial<UiState>) => client.setQueryData<UiState>(["ui-state"], (old) => (old ? { ...old, ...patch } : old));
  const saveUi = (patch: Partial<UiState>) => {
    followUi(patch);
    void api.saveUiState(patch);
  };
  const railSize = (w: number) => Math.round(Math.min(Math.max(w, RAIL_MIN), RAIL_MAX));

  // U2.1 (your decision, docs/U2-PLAN.md): the app opens to the Overview; U1.3's resume of your last location
  // is now the Overview's "Back to …" link, and the Overview is never saved as a last location.
  useLayoutEffect(() => {
    if (route.kind === "home") navigate("/overview", true);
  }, [route.kind]);

  // Record every location, including one opened directly by URL before the UI state loaded.
  const uiLoaded = ui.data !== undefined;
  useEffect(() => {
    if (route.kind !== "home" && !(route.kind === "page" && route.page === "overview") && uiLoaded && client.getQueryData<UiState>(["ui-state"])?.lastLocation !== href) saveUi({ lastLocation: href });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [href, uiLoaded]);

  const railWidth = Math.min(Math.max(ui.data?.railWidth ?? RAIL_DEFAULT, RAIL_MIN), RAIL_MAX);
  const panelWidth = ui.data?.panelWidth ?? defaultPanelWidth(width);
  const panelOpen = pane !== null && (route.kind === "chat" || route.kind === "project");
  // The rail fits beside a panel only when the chat keeps its minimum width.
  const railFits = !panelOpen || width >= railWidth + CHAT_MIN + PANEL_MIN;
  const savedOpen = ui.data?.sidebarOpen ?? true;
  const sidebarOpen = savedOpen && railFits;
  // U1.3 (SH-20, CH-3): while the rail is auto-hidden, asking for it shows it over the page until ⌘B,
  // Esc or a navigation. It used to save "open", which was already saved, and so did nothing.
  const [railOver, setRailOver] = useState(false);
  useEffect(() => setRailOver(false), [href]);
  const toggleSidebar = () => {
    if (savedOpen && !railFits) setRailOver((v) => !v);
    else {
      setRailOver(false);
      saveUi({ sidebarOpen: !sidebarOpen });
    }
  };
  const [notice, setNotice] = useState<string | null>(null);
  const clearNotice = useCallback(() => setNotice(null), []);
  const newChat = useNewChat(route, setNotice);
  const chatRoute = route.kind === "chat" || route.kind === "project";
  const togglePane = (view: PaneView) => navigate(withPane(pathname, pane === view ? null : view));

  // U1.3: every shortcut goes through the shell's one listener (docs/U1-3-SHELL.md §1).
  useShortcuts();
  useCommand("toggle-rail", toggleSidebar);
  useCommand("close-overlay-rail", () => setRailOver(false), railOver);
  useCommand("new-chat", () => newChat());
  useCommand("toggle-pane:files", () => togglePane("files"), chatRoute);
  useCommand("toggle-pane:artifacts", () => togglePane("artifacts"), chatRoute);
  useCommand("toggle-pane:experiments", () => togglePane("experiments"), chatRoute);
  useCommand("toggle-pane:research", () => togglePane("research"), chatRoute);
  // The dock (U1.3): the open chat's project's terminal, and the run logs. It saves its open tab, and a
  // saved one reopens at start; a ?pane=terminal link (a saved last location may carry one) opens it.
  const chatProject = route.kind === "chat" || route.kind === "project" ? route.projectId : null;
  useCommand("toggle-terminal", () => chatProject && toggleTerminal(chatProject), chatRoute);
  useEffect(() => persistDock((s) => saveUi({ dockOpen: s.tabs.length > 0, dockTab: s.active ?? "" })), []);
  const dockRestored = useRef(false);
  useEffect(() => {
    if (dockRestored.current || !ui.data) return;
    dockRestored.current = true;
    if (ui.data.dockOpen && ui.data.dockTab) restoreDockTab(ui.data.dockTab);
  }, [ui.data]);
  useEffect(() => {
    if (pane !== "terminal" || !chatProject) return;
    openTerminal(chatProject);
    navigate(withPane(pathname, null), true);
  }, [pane, chatProject, pathname]);
  // ⌘1–5: the focus to a rail group, the rail shown over the page if it's hidden. Nothing is opened.
  const focusGroup = (n: number) => {
    if (!sidebarOpen) setRailOver(true);
    requestAnimationFrame(() => requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-rail-group="${n}"] button`)?.focus()));
  };
  useCommand("focus-group:1", () => focusGroup(1));
  useCommand("focus-group:2", () => focusGroup(2));
  useCommand("focus-group:3", () => focusGroup(3));
  useCommand("focus-group:4", () => focusGroup(4));
  useCommand("focus-group:5", () => focusGroup(5));

  // ⌘K: the palette. It only navigates; its actions approve, deny, spend and start nothing.
  const [paletteOpen, setPaletteOpen] = useState(false);
  useCommand("open-palette", () => setPaletteOpen(true));
  const openNewProject = () => {
    if (!sidebarOpen) setRailOver(true);
    requestAnimationFrame(() => requestAnimationFrame(() => runCommand("new-project")));
  };
  const chooseTheme = (t: ThemePreference) => {
    applyTheme(t);
    void api.saveSettings({ theme: t }).then(() => client.invalidateQueries({ queryKey: ["settings"] }));
  };
  const PANE_NAMES: [PaneView, string][] = [["files", "Files"], ["artifacts", "Artifacts"], ["experiments", "Experiments"], ["research", "Research"]];
  const paletteActions: PaletteAction[] = [
    { key: "action:new-chat", label: "New chat", hint: "⌘N", run: () => newChat() },
    { key: "action:new-project", label: "New project", hint: "Workspace", run: openNewProject },
    { key: "action:rail", label: sidebarOpen ? "Hide the sidebar" : "Show the sidebar", hint: "⌘B", run: toggleSidebar },
    { key: "action:theme-system", label: "Theme: follow the system", hint: "Settings", run: () => chooseTheme("system") },
    { key: "action:theme-light", label: "Theme: light", hint: "Settings", run: () => chooseTheme("light") },
    { key: "action:theme-dark", label: "Theme: dark", hint: "Settings", run: () => chooseTheme("dark") },
    ...(chatRoute ? PANE_NAMES.map(([view, name]) => ({ key: `action:pane-${view}`, label: `Open ${name}`, hint: "This chat's panel", run: () => navigate(withPane(pathname, view)) })) : []),
    ...(chatProject ? [{ key: "action:terminal", label: "Open the terminal", hint: "This chat's project, in the dock", run: () => openTerminal(chatProject) }] : []),
  ];

  const activeProjectId = route.kind === "chat" || route.kind === "project" ? route.projectId : projects.data?.[0]?.id ?? null;

  let main: React.ReactNode;
  if (route.kind === "chat") main = <ChatView projectId={route.projectId} chatId={route.chatId} pane={pane} sidebarOpen={sidebarOpen} onToggleSidebar={toggleSidebar} pathname={pathname} />;
  else if (route.kind === "project") main = <ChatView projectId={route.projectId} chatId={null} pane={pane} sidebarOpen={sidebarOpen} onToggleSidebar={toggleSidebar} pathname={pathname} />;
  else if (route.kind === "page" && WIDE[route.page]) {
    const View = WIDE[route.page];
    main = (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
        <PageBar route={route} sidebarOpen={sidebarOpen} onToggleSidebar={toggleSidebar} />
        <Suspense fallback={<p data-code-loading className="p-6 text-sm text-subtext">Loading…</p>}>
          <View />
        </Suspense>
      </div>
    );
  } else if (route.kind === "page") {
    // Skills keeps Customize's route (U1-N3).
    const pages = { overview: OverviewPage, compute: ComputePage, environment: EnvironmentPage, settings: SettingsPage, customize: SkillsPage, agents: AgentsPage, harness: HarnessPage, instances: InstancesPage, providers: ProvidersPage };
    const Page = pages[route.page as keyof typeof pages];
    main = (
      <div className="flex min-w-0 flex-1 flex-col bg-background">
        <PageBar route={route} sidebarOpen={sidebarOpen} onToggleSidebar={toggleSidebar} />
        {/* A page that scrolls with nothing in it that takes the focus (Environment at 130%, without you) couldn't
            be scrolled from the keyboard, so the page's body takes the focus itself (U1's gate, U1-A1). */}
        <div role="region" aria-label={PAGE_LABEL[route.page as PageId] ?? "Page"} tabIndex={0} data-scroll-region className="min-h-0 flex-1 overflow-y-auto">
          {/* U2.1: the Overview's grid takes up to 1,120 px; the other pages keep 880. */}
          <div className={route.page === "overview" ? "mx-auto w-full max-w-[1120px] px-8 pt-4 pb-16" : "mx-auto w-full max-w-[880px] px-10 pt-4 pb-16"}>
            <Suspense fallback={<p data-code-loading className="m-0 text-sm text-subtext">Loading…</p>}>
              <Page />
            </Suspense>
          </div>
        </div>
      </div>
    );
  } else main = <div className="flex-1 bg-background" />;

  // U1.6: the page itself never scrolls; the app scrolls inside its own panes. Paint containment makes this
  // box hold every absolutely placed element, so none can make the page taller than the window, and a jump
  // (to About, say) can never scroll the whole app. It fills the window and doesn't scroll, so a fixed
  // element keeps its place.
  return (
    <div className="relative flex h-full min-h-0 [contain:paint]">
      <SkipLinks onNavigation={() => focusGroup(1)} />
      <StaleBanner />
      {sidebarOpen && (
        <Sidebar
          width={railWidth}
          onResize={(w) => followUi({ railWidth: railSize(w) })}
          onResizeEnd={(w) => saveUi({ railWidth: railSize(w) })}
          onToggle={toggleSidebar}
          onNewChat={newChat}
          route={route}
        />
      )}
      {railOver && !sidebarOpen && (
        <>
          <div aria-hidden="true" className="absolute inset-0 z-30" onClick={() => setRailOver(false)} />
          <div data-rail-over className="absolute inset-y-0 start-0 z-40 flex bg-background shadow-2xl">
            <Sidebar width={railWidth} onResize={(w) => followUi({ railWidth: railSize(w) })} onResizeEnd={(w) => saveUi({ railWidth: railSize(w) })} onToggle={toggleSidebar} onNewChat={newChat} route={route} />
          </div>
        </>
      )}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div className="flex min-h-0 min-w-0 flex-1">
          {/* U1.3: the one main landmark; the skip link's target. */}
          <main id="main" tabIndex={-1} className="flex min-h-0 min-w-0 flex-1">
            {main}
          </main>
          {panelOpen && activeProjectId && pane && pane !== "terminal" && (
            <SidePanel projectId={activeProjectId} pane={pane} width={panelWidth} pathname={pathname} onResize={(w) => followUi({ panelWidth: w })} onResizeEnd={(w) => saveUi({ panelWidth: w })} />
          )}
        </div>
        <Dock />
      </div>
      {paletteOpen && <Palette onClose={() => setPaletteOpen(false)} actions={paletteActions} />}
      <Notice text={notice} onDismiss={clearNotice} />
    </div>
  );
}

/** U1.3: the first two stops of the tab order, shown only when focused (at the top's middle, clear of
 * the traffic lights). They move the focus without changing the address. */
function SkipLinks({ onNavigation }: { onNavigation: () => void }) {
  const look = "sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-1/2 focus:z-[60] focus:-translate-x-1/2 focus:rounded-md focus:border focus:border-border focus:bg-panel focus:px-3 focus:py-1.5 focus:text-sm focus:text-text focus:shadow-lg";
  return (
    <>
      <a href="#main" data-skip="content" className={look} onClick={(e) => { e.preventDefault(); document.getElementById("main")?.focus(); }}>Skip to the content</a>
      <a href="#rail" data-skip="navigation" className={look} onClick={(e) => { e.preventDefault(); onNavigation(); }}>Skip to the navigation</a>
    </>
  );
}

/** I1.3b: "stale since", on every view while MROS's updates aren't reaching the page. */
function StaleBanner() {
  const since = useStaleSince();
  const [, tick] = useState(0);
  useEffect(() => {
    if (since === null) return;
    const t = setInterval(() => tick((n) => n + 1), 5_000);
    return () => clearInterval(t);
  }, [since]);
  if (since === null) return null;
  return (
    <div role="status" aria-live="polite" data-testid="stale-marker" className="absolute inset-x-0 top-0 z-50 border-b-2 border-status-blocked bg-surface px-3 py-1 text-xs text-text">
      {staleLabel(since)}
    </div>
  );
}

/** U1.3: a page's top strip: Show sidebar while the rail is hidden (past the traffic lights' inset in
 * the window), then the breadcrumbs. Its empty part drags the window, as the titlebar would. */
function PageBar({ route, sidebarOpen, onToggleSidebar }: { route: ReturnType<typeof useLocation>["route"]; sidebarOpen: boolean; onToggleSidebar: () => void }) {
  if (route.kind !== "page") return null;
  return (
    <div {...titlebarHandlers()} className={cx("flex h-11 shrink-0 items-center gap-2 px-6 mac-titlebar:h-titlebar", !sidebarOpen && "ps-3 mac-titlebar:ps-titlebar-lights")}>
      {!sidebarOpen && (
        <button type="button" aria-label="Show sidebar" data-tip="Show sidebar (⌘ B)" onClick={onToggleSidebar} className="inline-flex size-8 shrink-0 items-center justify-center rounded-md text-subtext hover:bg-surface">
          <SidebarIcon />
        </button>
      )}
      <Breadcrumbs route={route} />
    </div>
  );
}

export function SidebarIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true">
      <rect x="3" y="4" width="18" height="16" rx="2.5" />
      <path d="M9 4v16" />
    </svg>
  );
}
