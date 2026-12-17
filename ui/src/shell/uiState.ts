// U1.3: the saved layout. The server merges top-level keys only (`merged` in src/api.rs), so every size
// is a key of its own: a nested object would replace its siblings. `follow` moves the layout without
// saving (while a handle moves); `save` writes once (on release).
// U1.6: `ready` once the first read has settled, answered or failed, and from then on. What waits for your
// layout (an inspector's place) waits for this, and if the read fails it goes ahead with the defaults rather
// than waiting forever. Not "has data or an error": with no data, each new read of a failed query puts it
// back to pending, and an inspector that mounted on the failure would read again, unmount, and loop.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, type UiState } from "../api";

export function useUiState() {
  const client = useQueryClient();
  const ui = useQuery({ queryKey: ["ui-state"], queryFn: api.uiState });
  const follow = (patch: Partial<UiState>) => client.setQueryData<UiState>(["ui-state"], (old) => (old ? { ...old, ...patch } : old));
  // A save made before the first read has answered can't follow here: that read brings it (api.ts overlays
  // each read with the saves it may have missed).
  const save = (patch: Partial<UiState>) => {
    follow(patch);
    void api.saveUiState(patch);
  };
  return { ui: ui.data, ready: ui.isFetched, follow, save };
}
