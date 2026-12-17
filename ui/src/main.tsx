import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import "./styles/theme.css";
import "@xterm/xterm/css/xterm.css";
import "@xyflow/react/dist/style.css";
import { App } from "./App";
import { connectEvents } from "./events";
import { api } from "./api";
import { applyTheme, postToWindow, readTheme, syncTheme } from "./desktop";
import { syncAppearance } from "./appearanceDom";

const client = new QueryClient({
  defaultOptions: { queries: { staleTime: 5_000, refetchOnWindowFocus: false, retry: 1 } },
});
connectEvents(client);
// The copy paints first; the server's setting then wins, and refreshes the copy (U1.1).
applyTheme(readTheme());
// Only a fetch's success: an invalidation still holds the old value, and syncing on it would flash
// the old theme back after a change in Settings. U1.6's appearance preferences follow the same rule.
client.getQueryCache().subscribe((e) => {
  if (e.query.queryKey[0] === "settings" && e.type === "updated" && e.action.type === "success") {
    const data = e.query.state.data as { theme?: unknown } | undefined;
    syncTheme(data?.theme);
    syncAppearance(data);
  }
});
void client.fetchQuery({ queryKey: ["settings"], queryFn: api.settings }).catch(() => undefined);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
);
requestAnimationFrame(() => postToWindow("page:ready"));
