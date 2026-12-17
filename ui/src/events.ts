// One server-sent event stream; entity events update or invalidate the matching queries.
// I1.3b: it is also a doorbell. The event log is the record: on each ring (`events`), and on the
// stream's hello after a reconnect, the page reads the events after its newest `seq` and
// invalidates what they change (data/catchup.ts). While the stream is down the page is stale.
import type { QueryClient } from "@tanstack/react-query";
import { api, apiToken, type Message } from "./api";
import { CATCH_UP_PAGE, keysForMessage, planCatchUp, type Key } from "./data/catchup";
import { markFresh, markStale } from "./data/stale";
import { flushQueue } from "./data/flush";

type ServerEvent = { type: string; data?: unknown };
type Listener = (line: string) => void;
const runLogListeners = new Map<string, Set<Listener>>();

export function onRunLog(runId: string, listener: Listener) {
  const set = runLogListeners.get(runId) ?? new Set();
  set.add(listener);
  runLogListeners.set(runId, set);
  return () => set.delete(listener);
}

/** The doorbell's catch-up: one at a time; a ring during one runs it again after. U1.7: what it finds goes
 *  through the shared queue, with the messages for the same change, so each query is fetched once. */
function catchUpper(queue: ReturnType<typeof flushQueue>) {
  let last: number | null = null;
  let running = false;
  let again = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  const newest = async () => (await api.newestEvent()).events[0]?.seq ?? 0;
  const run = async () => {
    if (running) {
      again = true;
      return;
    }
    running = true;
    queue.begin();
    const found: Key[] = [];
    try {
      do {
        again = false;
        if (last === null) {
          last = await newest();
          continue;
        }
        const { events } = await api.eventsAfter(last, CATCH_UP_PAGE);
        const plan = planCatchUp(last, events);
        if (plan.resync) {
          last = await newest();
          // Everything: the empty key prefixes every query.
          found.push([]);
        } else {
          last = plan.newest;
          found.push(...plan.keys);
        }
      } while (again);
      markFresh();
    } catch {
      // Still stale: the next ring or reconnect tries again.
    } finally {
      running = false;
      queue.end(found);
    }
  };
  return {
    /** A ring: catch up shortly, once for a burst of rings. */
    ring: () => {
      if (timer) return;
      timer = setTimeout(() => {
        timer = null;
        void run();
      }, 150);
    },
    now: () => void run(),
  };
}

export function connectEvents(client: QueryClient) {
  let source: EventSource | null = null;
  let retry = 500;
  // U1.7: each flush invalidates its keys once each (docs/U1-7-PERFORMANCE.md §3.3).
  const queue = flushQueue((keys) => {
    for (const key of keys) void client.invalidateQueries({ queryKey: [...key] });
  });
  const catchUp = catchUpper(queue);
  const open = () => {
    // EventSource cannot send headers; the token goes in the query (see server::has_token).
    source = new EventSource(`/api/events?token=${encodeURIComponent(apiToken)}`);
    source.onopen = () => (retry = 500);
    source.onmessage = (raw) => {
      const event = JSON.parse(raw.data) as ServerEvent;
      switch (event.type) {
        case "hello":
          // Connected, or reconnected: read what was missed while it was closed.
          catchUp.now();
          break;
        case "events":
          catchUp.ring();
          break;
        case "message": {
          const message = event.data as Message;
          client.setQueryData<Message[]>(["messages", message.chatId], (old) => {
            if (!old) return old;
            const i = old.findIndex((m) => m.id === message.id);
            if (i === -1) return [...old, message];
            if (old[i].updatedAt > message.updatedAt) return old;
            const next = old.slice();
            next[i] = message;
            return next;
          });
          break;
        }
        case "run-log": {
          const { runId, line } = event.data as { runId: string; line: string };
          runLogListeners.get(runId)?.forEach((l) => l(line));
          break;
        }
        case "resync":
          void client.invalidateQueries();
          catchUp.now();
          break;
        default:
          // Each message invalidates its entity's queries, as narrowly as it names it (I1-D1). U1.7: through the
          // shared queue, so the catch-up for the same change doesn't fetch them again.
          queue.add(keysForMessage(event.type, event.data as Record<string, unknown> | null));
      }
    };
    source.onerror = () => {
      source?.close();
      markStale();
      setTimeout(open, (retry = Math.min(retry * 2, 8000)));
    };
  };
  open();
  return () => source?.close();
}
