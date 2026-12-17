// Pure route and pane parsing, shared by the router and the tests.

export type PaneView = "files" | "artifacts" | "experiments" | "research" | "terminal";
export const PANE_VIEWS: PaneView[] = ["files", "artifacts", "experiments", "research", "terminal"];

export type Route =
  | { kind: "chat"; projectId: string; chatId: string }
  | { kind: "project"; projectId: string }
  | { kind: "page"; page: "overview" | "compute" | "environment" | "settings" | "customize" | "agents" | "harness" | "instances" | "providers" | "activity" | "tasks" | "experiments" | "memory" }
  | { kind: "home" };

const PAGES = ["overview", "compute", "environment", "settings", "customize", "agents", "harness", "instances", "providers", "activity", "tasks", "experiments", "memory"] as const;

export function parseRoute(pathname: string): Route {
  const parts = pathname.split("/").filter(Boolean).map(decodeURIComponent);
  if (parts[0] === "projects" && parts[1] && parts[2] === "chats" && parts[3]) return { kind: "chat", projectId: parts[1], chatId: parts[3] };
  if (parts[0] === "projects" && parts[1]) return { kind: "project", projectId: parts[1] };
  const page = PAGES.find((p) => p === parts[0]);
  if (page) return { kind: "page", page };
  return { kind: "home" };
}

/** `?pane={"kind":"home","view":"experiments"}`, the reference app's URL shape. */
export function parsePane(search: string): PaneView | null {
  const raw = new URLSearchParams(search).get("pane");
  if (!raw) return null;
  try {
    const view = (JSON.parse(raw) as { view?: string }).view;
    return PANE_VIEWS.find((v) => v === view) ?? null;
  } catch {
    return null;
  }
}

export function chatPath(projectId: string, chatId: string) {
  return `/projects/${encodeURIComponent(projectId)}/chats/${encodeURIComponent(chatId)}`;
}

export function withPane(path: string, pane: PaneView | null) {
  return pane ? `${path}?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view: pane }))}` : path;
}
