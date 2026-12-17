"""U1-N3: the identifiers U1 must not change, read from a git revision of the UI (I1's gate as run).

Run from the repository's root: python3 -I ui/scripts/identifiers-baseline.py a6622f1 ui/tests/identifiers-baseline.json

It reads the revision's files through `git show`, never the working tree, so a list taken after
U1's changes can't check itself. The server's own identifiers (its routes, event kinds, data paths)
are covered by U1's empty backend diff instead; this list is the page's side of them.
"""
import json, re, subprocess, sys

rev, out = sys.argv[1], sys.argv[2]

def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout

files = [f for f in git("ls-tree", "-r", "--name-only", rev, "ui/src").split() if re.search(r"\.(ts|tsx)$", f)]
texts = {f: git("show", f"{rev}:{f}") for f in files}
every = "\n".join(texts.values())
index_html = git("show", f"{rev}:ui/index.html")

def normalize_api(path):
    path = re.sub(r"\$\{[^}]*\}", "{}", path)
    path = path.split("?")[0].split("#")[0]
    return path.rstrip("/") or path

# Every API path the page calls: string and template literals that start with /api/.
api = sorted({normalize_api(m) for m in re.findall(r"[\"'`](/api/[^\"'`]*)", every)})

routes_ts = texts["ui/src/routes.ts"]
pages = re.findall(r"\"([a-z]+)\"", re.search(r"const PAGES = \[(.*?)\] as const", routes_ts).group(1))
panes = re.findall(r"\"([a-z]+)\"", re.search(r"PANE_VIEWS: PaneView\[\] = \[(.*?)\]", routes_ts).group(1))

storage = sorted(set(re.findall(r"mros:[a-z-]+", every + index_html)))
ui_state = sorted(set(re.findall(r"(?:saveUi|saveUiState)\(\{ ?([a-zA-Z]+)", every))
                  | set(re.findall(r"(\w+)\??:", re.search(r"interface UiState \{(.*?)\}", texts["ui/src/api.ts"]).group(1))))
desktop = texts["ui/src/desktop.ts"]
union = re.search(r"postToWindow\(message: (.*?)\)", desktop).group(1)
messages = sorted(set(re.findall(r"\"((?:page|titlebar):[a-z]+)\"", union))
                  | {f"appearance:{v}" for v in re.findall(r"\"(system|light|dark)\"", union.split("appearance:")[1])})
globals_ = sorted(set(re.findall(r"__MROS_[A-Z_]+__", every + index_html)))

baseline = {
    "revision": rev,
    "note": "Read from the revision's files by ui/scripts/identifiers-baseline.py. U1 changes none of these (U1-N3).",
    "api": api,
    "routes": {"pages": pages, "shapes": ["/projects/{project}/chats/{chat}", "/projects/{project}"]},
    "paneViews": panes,
    "paneQuery": "?pane={\"kind\":\"home\",\"view\":<view>}",
    "storageKeys": storage,
    "uiStateKeys": ui_state,
    "windowMessages": messages,
    "windowGlobals": globals_,
    "tokenLink": "#token=",
}
assert "#token=" in every, "the mros up link's token fragment"
with open(out, "w") as f:
    json.dump(baseline, f, indent=2)
    f.write("\n")
print(f"{len(api)} API paths, {len(pages)} pages, {len(panes)} panes, {len(storage)} storage keys, {len(ui_state)} ui_state keys, {len(messages)} messages, {len(globals_)} globals")
