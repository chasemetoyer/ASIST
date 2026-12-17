import { Drawing } from "../components/Drawings";
import { TabList, TabPanel, useTabIds } from "../components/Tabs";
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Box, ChevronDown, ChevronRight, File, FileCode, FileJson, FileText, FlaskConical, FolderOpen, GitBranch, Image, Maximize2, Microscope, Minimize2, RefreshCw, X } from "lucide-react";
import { api, presence, type FileNode } from "../api";
import { InlineError } from "../components/InlineError";
import { isLong, LongText } from "../components/LongText";
import { usePresenceWhy } from "../components/PresenceWhy";
import { navigate, withPane, type PaneView } from "../router";
import { titlebarHandlers } from "../desktop";
import { Button, cx, IconButton, Segmented } from "../ui";
import { parsePatterns, patternsText } from "../privateFiles";
import { ExperimentsPane } from "./ExperimentsPane";
import { useCommand } from "../shell/commands";
import { Resizer } from "../shell/Resizer";
import { PANEL_MIN } from "../App";
import { ResearchPane } from "./ResearchPane";

// U1.3: the terminal moved to the dock; a "terminal" pane in a link or a saved tab list opens it there.
const META: Partial<Record<PaneView, { label: string; icon: React.ReactNode }>> = {
  files: { label: "Files", icon: <FolderOpen size={15} /> },
  artifacts: { label: "Artifacts", icon: <Box size={15} /> },
  experiments: { label: "Experiments", icon: <FlaskConical size={15} /> },
  research: { label: "Research", icon: <Microscope size={15} /> },
};

export function SidePanel({ projectId, pane, width, pathname, onResize, onResizeEnd }: { projectId: string; pane: PaneView; width: number; pathname: string; onResize: (w: number) => void; onResizeEnd: (w: number) => void }) {
  const client = useQueryClient();
  const saved = useQuery({ queryKey: ["project-ui", projectId], queryFn: () => api.projectUiState(projectId) });
  const [expanded, setExpanded] = useState(false);
  const tabIds = useTabIds("side-panel");
  const tabs = (saved.data?.tabs ?? []).filter((t): t is PaneView => t in META);
  const openTabs = tabs.includes(pane) ? tabs : [...tabs, pane];

  // Open tabs are remembered per project; the visible one comes from the URL.
  useEffect(() => {
    if (saved.data && !tabs.includes(pane)) {
      const next = { ...saved.data, tabs: openTabs };
      client.setQueryData(["project-ui", projectId], next);
      void api.saveProjectUiState(projectId, next);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pane, saved.data]);

  const closeTab = (view: PaneView) => {
    const remaining = openTabs.filter((t) => t !== view);
    const next = { ...saved.data, tabs: remaining };
    client.setQueryData(["project-ui", projectId], next);
    void api.saveProjectUiState(projectId, next);
    navigate(withPane(pathname, view === pane ? remaining.at(-1) ?? null : pane));
  };

  // ⌘W, as its close buttons have always said (U1.3; inventory SP-6).
  useCommand("close-tab:panel", () => closeTab(pane));

  const maxWidth = Math.max(PANEL_MIN, Math.round(window.innerWidth * 0.6));

  return (
    <aside aria-label="Side panel" className={cx("relative flex min-h-0 shrink-0 flex-col border-s border-border bg-background", expanded && "absolute inset-y-0 right-0 left-[20%] z-40 shadow-2xl")} style={expanded ? undefined : { width }}>
      {!expanded && <Resizer label="Resize the side panel" edge="start" value={Math.min(width, maxWidth)} min={PANEL_MIN} max={maxWidth} onResize={onResize} onResizeEnd={onResizeEnd} />}
      <div {...titlebarHandlers()} className="flex h-12 shrink-0 items-end gap-0.5 border-b border-border ps-2 pe-1 mac-titlebar:h-titlebar">
        {/* The shared tabs (U1.2): one tab stop; arrows move, Enter opens, Delete closes. */}
        <TabList
          label="Panes"
          tabs={openTabs.filter((view) => META[view]).map((view) => ({ id: view, label: META[view]!.label, icon: META[view]!.icon }))}
          value={pane}
          ids={tabIds}
          onSelect={(view) => navigate(withPane(pathname, view as PaneView))}
          onClose={(view) => closeTab(view as PaneView)}
          closeLabel={() => "Close tab (⌘ W)"}
          className="flex min-w-0 flex-1 items-end gap-0.5 overflow-x-auto"
          tabClassName={(selected) => cx("mb-[-1px] h-9 gap-1.5 rounded-t-md border px-2.5 text-sm", selected ? "border-border border-b-background bg-background text-text" : "border-transparent text-subtext hover:text-text")}
          {...titlebarHandlers()}
        />
        <IconButton label={expanded ? "Restore panel" : "Expand panel"} onClick={() => setExpanded((e) => !e)} className="mb-1.5">{expanded ? <Minimize2 size={16} /> : <Maximize2 size={16} />}</IconButton>
        <IconButton label="Close panel" tipAlign="end" onClick={() => navigate(withPane(pathname, null))} className="mb-1.5"><X size={17} /></IconButton>
      </div>
      <TabPanel id={pane ?? "none"} ids={tabIds} className="flex min-h-0 flex-1 flex-col">
        {pane === "files" && <FilesPane projectId={projectId} />}
        {pane === "artifacts" && <TreePane projectId={projectId} artifact />}
        {pane === "experiments" && <ExperimentsPane projectId={projectId} onBrowseCode={() => navigate(withPane(pathname, "files"))} />}
        {pane === "research" && <ResearchPane projectId={projectId} />}
      </TabPanel>
    </aside>
  );
}

function FilesPane({ projectId }: { projectId: string }) {
  const [mode, setMode] = useState<"files" | "changes" | "private">("files");
  const git = useQuery({ queryKey: ["git", projectId], queryFn: () => api.git(projectId) });
  const client = useQueryClient();
  return (
    <>
      {/* U1.6: above 100% text, the branch goes to a line of its own rather than being squeezed. */}
      <div className="flex shrink-0 items-center gap-2 px-3 py-2.5 larger-text:flex-wrap">
        <Segmented label="File view" value={mode} onChange={setMode} options={[{ id: "files", label: "Files" }, { id: "changes", label: "Changes" }, { id: "private", label: "Private" }]} />
        <span className="inline-flex min-w-0 items-center gap-1.5 truncate rounded-md bg-surface px-2.5 py-1 text-sm text-subtext">
          <GitBranch size={14} /> {git.data?.branch ?? "no commits"}{git.data?.head && <> · <span className="font-mono">{git.data.head}</span></>}
        </span>
        <div className="flex-1" />
        <IconButton label="Refresh" tipAlign="end" onClick={() => void client.invalidateQueries({ queryKey: ["files", projectId] }).then(() => client.invalidateQueries({ queryKey: ["git", projectId] }))}><RefreshCw size={15} /></IconButton>
      </div>
      {mode === "files" ? (
        <TreePane projectId={projectId} />
      ) : mode === "private" ? (
        <PrivateFiles projectId={projectId} />
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-3 font-mono text-sm">
          {git.data?.changes.length ? git.data.changes.map((line) => <div key={line} className="py-0.5 text-subtext">{line}</div>) : <p className="px-1 text-subtext">No uncommitted changes.</p>}
        </div>
      )}
    </>
  );
}

/** R1.0b: the project's files you mark private. Only you set them, from the MROS window. */
function PrivateFiles({ projectId }: { projectId: string }) {
  const client = useQueryClient();
  const saved = useQuery({ queryKey: ["private-files", projectId], queryFn: () => api.privateFiles(projectId) });
  const [draft, setDraft] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: (patterns: string[]) => api.setPrivateFiles(projectId, patterns),
    onSuccess: (patterns) => {
      client.setQueryData(["private-files", projectId], patterns);
      setDraft(null);
    },
  });
  const text = draft ?? patternsText(saved.data ?? []);
  // SP-15 (U1.4, your "Gate it"): saving needs you at the window, as the server says; without you, Save is
  // off and points to why. The box stays editable.
  const why = usePresenceWhy();
  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-3 text-sm">
      <p className="mb-2 text-subtext">
        A turn whose workspace or run outputs hold one of these files is marked sensitive, and MROS never uses it to evaluate an agent's method. One pattern a line, as in
        <code className="mx-1">.gitignore</code>: <code>data/patients/</code>, <code>*.key</code>, <code>/notes.txt</code>.
      </p>
      <textarea
        aria-label="Private file patterns"
        rows={6}
        spellCheck={false}
        value={text}
        onChange={(e) => setDraft(e.target.value)}
        className="w-full rounded border border-border bg-transparent px-2 py-1.5 font-mono text-sm text-text"
      />
      <div className="mt-2 flex items-center gap-2">
        <Button variant="primary" disabled={draft === null || save.isPending || !presence} onClick={() => save.mutate(parsePatterns(text))} describedBy={why.describedBy}>
          Save
        </Button>
        <InlineError error={save.error} />
        {saved.data && draft === null && <span className="text-subtext">{saved.data.length === 0 ? "None marked." : <><span className="font-mono">{saved.data.length}</span> marked.</>}</span>}
      </div>
      {why.note}
    </div>
  );
}

function fileIcon(name: string) {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (["py", "ts", "tsx", "js", "rs", "sh", "c", "cpp", "go"].includes(ext)) return <FileCode size={15} className="text-subtext" />;
  if (["json", "toml", "yaml", "yml"].includes(ext)) return <FileJson size={15} className="text-subtext" />;
  if (["png", "jpg", "jpeg", "gif", "svg", "webp"].includes(ext)) return <Image size={15} className="text-subtext" />;
  if (["md", "txt", "log", "csv", "tex"].includes(ext)) return <FileText size={15} className="text-subtext" />;
  return <File size={15} className="text-subtext" />;
}

function TreePane({ projectId, artifact = false }: { projectId: string; artifact?: boolean }) {
  const tree = useQuery({ queryKey: [artifact ? "artifacts" : "files", projectId], queryFn: () => (artifact ? api.artifacts(projectId) : api.files(projectId)) });
  const [open, setOpen] = useState<string | null>(null);
  if (open) return <FilePreview projectId={projectId} path={open} artifact={artifact} onBack={() => setOpen(null)} />;
  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-3">
      {tree.data?.tree.length === 0 && (artifact ? <p className="px-2 text-sm text-subtext">No artifacts yet. Runs can write to $MROS_ARTIFACTS_DIR.</p> : (
        // U1.5: an empty project's Files, its drawing above its sentence.
        <div className="flex flex-col items-center gap-2 px-2 pt-6 text-sm text-subtext" data-state-kind="empty">
          <Drawing name="files" />
          <p className="m-0">This project is empty.</p>
        </div>
      ))}
      {tree.data?.tree.map((node) => <TreeNode key={node.path} node={node} depth={0} onOpen={setOpen} />)}
    </div>
  );
}

function TreeNode({ node, depth, onOpen }: { node: FileNode; depth: number; onOpen: (path: string) => void }) {
  const [expanded, setExpanded] = useState(depth < 1);
  const pad = { paddingInlineStart: 8 + depth * 14 };
  if (node.kind === "dir") {
    return (
      <div>
        <button type="button" aria-expanded={expanded} onClick={() => setExpanded((e) => !e)} style={pad} className="flex w-full items-center gap-1.5 rounded-md py-1 pe-2 text-start text-sm hover:bg-surface">
          {expanded ? <ChevronDown size={14} className="text-subtext" /> : <ChevronRight size={14} className="text-subtext" />}
          <span className="truncate">{node.name}</span>
        </button>
        {expanded && node.children?.map((child) => <TreeNode key={child.path} node={child} depth={depth + 1} onOpen={onOpen} />)}
      </div>
    );
  }
  return (
    <button type="button" onClick={() => onOpen(node.path)} style={{ paddingInlineStart: 22 + depth * 14 }} className="flex w-full items-center gap-2 rounded-md py-1 pe-2 text-start text-sm hover:bg-surface">
      {fileIcon(node.name)}
      <span className="truncate">{node.name}</span>
    </button>
  );
}

function FilePreview({ projectId, path, artifact, onBack }: { projectId: string; path: string; artifact: boolean; onBack: () => void }) {
  const file = useQuery({ queryKey: ["file", projectId, path, artifact], queryFn: () => api.file(projectId, path, artifact) });
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b border-border-variant px-2 py-1.5">
        <IconButton label="Back to files" onClick={onBack}><ArrowLeft size={15} /></IconButton>
        <span className="truncate font-mono text-sm">{path}</span>
      </div>
      {/* U1.7: a long file, line by line (docs/U1-7-PERFORMANCE.md §3.4). */}
      {file.data && !file.data.binary && file.data.text && isLong(file.data.text) ? (
        <LongText text={file.data.truncated ? `${file.data.text}\n… truncated at 512 KiB` : file.data.text} label={path} />
      ) : (
        // Scrolled from the keyboard too, as a long file is (U1's gate, U1-A1).
        <pre role="region" tabIndex={0} aria-label={path} data-scroll-region className="m-0 min-h-0 flex-1 overflow-auto bg-canvas p-3 font-mono text-xs leading-relaxed whitespace-pre">
          {file.data?.binary ? `Binary file (${file.data.bytes} bytes)` : file.data?.text}
          {file.data?.truncated && "\n… truncated at 512 KiB"}
        </pre>
      )}
    </div>
  );
}
