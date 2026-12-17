// U1.3: the rail's groups, in ⌘1–5 order, as decided on 2026-11-07 (design system §6; docs/U1-3-SHELL.md
// §2). Shared by the rail, the breadcrumbs, the palette and the navigation test. Routes don't change:
// Skills is still /customize (U1-N3).
export type PageId = "overview" | "memory" | "experiments" | "agents" | "tasks" | "harness" | "activity" | "compute" | "instances" | "environment" | "providers" | "settings" | "customize";

export type RailGroup = { n: 1 | 2 | 3 | 4 | 5; id: string; label: string; pages: PageId[] };

export const GROUPS: RailGroup[] = [
  { n: 1, id: "research", label: "Research", pages: ["memory", "experiments"] },
  { n: 2, id: "agents", label: "Agents", pages: ["agents", "tasks", "harness"] },
  { n: 3, id: "record", label: "Record", pages: ["activity"] },
  // New Chat, and the projects with their chats.
  { n: 4, id: "workspace", label: "Workspace", pages: [] },
  { n: 5, id: "system", label: "System", pages: ["compute", "environment", "providers", "settings", "customize"] },
];

export const PAGE_LABEL: Record<PageId, string> = {
  overview: "Overview",
  memory: "Research Memory",
  experiments: "Experiments",
  agents: "Agent Control Center",
  tasks: "Tasks",
  harness: "Harness Evolution",
  activity: "Activity",
  compute: "Compute",
  instances: "Instances",
  environment: "Environment",
  providers: "Providers & Spending",
  settings: "Settings",
  customize: "Skills",
};

/** The page whose rail entry a page lights: Instances lives inside Compute. */
export const railEntryOf = (page: PageId): PageId => (page === "instances" ? "compute" : page);

/** U2.1: the Overview is the start page, an entry of its own above the groups, in none of them. */
export const TOP_PAGES: PageId[] = ["overview"];

/** The group a page's rail entry is in; none for the Overview, which stands above the groups. */
export function groupOf(page: PageId): RailGroup | undefined {
  const entry = railEntryOf(page);
  return GROUPS.find((g) => g.pages.includes(entry));
}
