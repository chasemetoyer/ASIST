// U1.3: the shell's stories, for its baselines (docs/U1-3-SHELL.md, tests): each with its data seeded
// in the page and no server. The dock's run log is answered here, its second read empty as the
// server's would be; the terminal behind its tab tries to connect and fails, unseen.
import { useState, type ReactNode } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { Chat, Experiment, Project, Run, Runtime, UiState } from "../src/api";
import { Sidebar } from "../src/shell/Sidebar";
import { Palette, type PaletteAction } from "../src/shell/Palette";
import { Dock } from "../src/shell/Dock";
import { openLog, openTerminal } from "../src/shell/dockState";

const HOUR = 3_600_000;
const noop = () => undefined;

function Seeded({ fill, children }: { fill: (client: QueryClient, now: number) => void; children: ReactNode }) {
  const [client] = useState(() => {
    const c = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity, retry: false, refetchOnWindowFocus: false } } });
    fill(c, Date.now());
    return c;
  });
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

const projects = (now: number): Project[] => [
  { id: "proj_a", name: "Maze exploration", path: "~/research/maze", createdAt: now - 72 * HOUR, updatedAt: now - 2 * HOUR },
  { id: "proj_b", name: "Memory sweep", path: "~/research/memory", createdAt: now - 48 * HOUR, updatedAt: now - 5 * HOUR },
];
const chats = (now: number): Chat[] => [
  { id: "chat_a1", projectId: "proj_a", title: "Count bonus results", harness: "claude-code", model: null, unread: false, createdAt: now - 70 * HOUR, updatedAt: now - 2 * HOUR },
  { id: "chat_a2", projectId: "proj_a", title: "Novelty review", harness: "codex", model: null, unread: true, createdAt: now - 30 * HOUR, updatedAt: now - 3 * HOUR },
  { id: "chat_b1", projectId: "proj_b", title: "Pilot design", harness: "claude-code", model: null, unread: false, createdAt: now - 40 * HOUR, updatedAt: now - 5 * HOUR },
];
const RUNTIME: Runtime = { name: "mros", version: "0.2.0", dataDir: "~/Library/Application Support/MROS", port: 0, desktop: false };
const workspace = (c: QueryClient, now: number) => {
  c.setQueryData(["projects"], projects(now));
  c.setQueryData(["chats"], chats(now));
  c.setQueryData(["runtime"], RUNTIME);
};

const ACTIONS: PaletteAction[] = [
  { key: "action:new-chat", label: "New chat", hint: "⌘N", run: noop },
  { key: "action:new-project", label: "New project", hint: "Workspace", run: noop },
  { key: "action:rail", label: "Hide the sidebar", hint: "⌘B", run: noop },
  { key: "action:theme-system", label: "Theme: follow the system", hint: "Settings", run: noop },
  { key: "action:theme-light", label: "Theme: light", hint: "Settings", run: noop },
  { key: "action:theme-dark", label: "Theme: dark", hint: "Settings", run: noop },
];

const LOG = "step 0  loss 0.912\nstep 1  loss 0.704\nstep 2  loss 0.561\nstep 3  loss 0.473\nsaved metrics to results.json\ndone in 41.2 s\n";

function DockStory() {
  // Once, before the first paint: the log's reads answered here, then the dock's two tabs, the log's open.
  useState(() => {
    const real = window.fetch.bind(window);
    window.fetch = async (input, init) => {
      const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.origin);
      if (/^\/api\/runs\/[^/]+\/log$/.test(url.pathname)) {
        const w = window as unknown as { __logReads?: number };
        w.__logReads = (w.__logReads ?? 0) + 1;
        const offset = Number(url.searchParams.get("offset") ?? 0);
        return new Response(JSON.stringify({ text: LOG.slice(offset), offset: LOG.length, done: true }), { status: 200, headers: { "content-type": "application/json" } });
      }
      return real(input, init);
    };
    openTerminal("proj_a");
    openLog("proj_b", "exp_b1");
    return null;
  });
  return <Dock />;
}

export const SHELL_STORIES: Record<string, () => ReactNode> = {
  "shell-rail": () => (
    <Seeded fill={workspace}>
      {/* The app's window at its default size: 820 px tall. */}
      <div className="flex h-[820px]">
        <Sidebar width={300} onResize={noop} onResizeEnd={noop} onToggle={noop} onNewChat={noop} route={{ kind: "page", page: "memory" }} />
      </div>
    </Seeded>
  ),
  "shell-palette": () => (
    <Seeded fill={workspace}>
      {/* A containing block for the dialog's fixed position, so the story's bounds hold it. */}
      <div className="relative h-[700px] w-[720px] [transform:translateZ(0)]">
        <Palette onClose={noop} actions={ACTIONS} />
      </div>
    </Seeded>
  ),
  "shell-dock": () => (
    <Seeded
      fill={(c, now) => {
        workspace(c, now);
        c.setQueryData<UiState>(["ui-state"], { sidebarOpen: true, railWidth: 300, panelWidth: null, lastLocation: null, dockHeight: 260 });
        c.setQueryData<Experiment[]>(["experiments", "proj_b"], [{ id: "exp_b1", projectId: "proj_b", parentId: null, slug: "memory-16", title: "Memory 16, longer horizon", kind: "experiment", hypothesis: "", command: "python3 run.py", config: {}, seed: 0, backend: "local", interpretation: "", createdAt: now - 6 * HOUR, updatedAt: now - HOUR, status: "done", runCount: 1, lastRunAt: now - HOUR } as unknown as Experiment]);
        c.setQueryData<Run[]>(["runs", "exp_b1"], [{ id: "run_b1", experimentId: "exp_b1", status: "done", exitCode: 0, sourceRev: null, backend: "local", command: "python3 run.py", logPath: "", metrics: { loss: 0.473 }, failure: null, startedAt: now - HOUR, finishedAt: now - HOUR + 41_200, queuedAt: null, pid: null, runDir: null, manifest: {}, logSha256: null, cancelRequested: false } as unknown as Run]);
        c.setQueryData(["tools"], { trackio: { installed: false, reason: "not installed" } });
      }}
    >
      <div className="flex h-[300px] w-[900px] flex-col justify-end">
        <DockStory />
      </div>
    </Seeded>
  ),
};
