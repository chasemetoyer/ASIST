// U1.7 (docs/U1-7-PERFORMANCE.md §3.3): one fetch per query for one change. The stream names a change's queries
// at once, and the catch-up that follows the same change names them again from the event log. Both go through
// this one queue, flushed once: when that catch-up ends, or, for a message no catch-up follows, after a short
// wait. The catch-up never drops a key because a message named it: a change that reaches only the log still
// refreshes what it names. Pure apart from its timer, so `node --test` checks it.
import type { Key } from "./catchup.ts";

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
/** Whether refreshing `a` refreshes `b`: a key refreshes every query it prefixes. */
const covers = (a: Key, b: Key) => a.length <= b.length && a.every((part, i) => same(part, b[i]));

/** The keys once each, leaving out any another of them already covers. */
export function narrowest(keys: Key[]): Key[] {
  const once = [...new Map(keys.map((k) => [JSON.stringify(k), k])).values()];
  return once.filter((k) => !once.some((other) => other !== k && covers(other, k)));
}

export const MESSAGE_WAIT = 300;

export function flushQueue(invalidate: (keys: Key[]) => void, wait = MESSAGE_WAIT) {
  const pending: Key[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;
  let catchingUp = false;
  const flush = () => {
    if (timer) clearTimeout(timer);
    timer = null;
    // A catch-up under way flushes when it ends, with its own keys.
    if (catchingUp) return;
    const keys = narrowest(pending.splice(0));
    if (keys.length) invalidate(keys);
  };
  return {
    /** A message's keys: flushed with the catch-up that follows it, or after `wait`. */
    add(keys: Key[]) {
      pending.push(...keys);
      timer ??= setTimeout(flush, wait);
    },
    /** A catch-up starts reading the log: the queue waits for it. */
    begin() {
      catchingUp = true;
    },
    /** It ends, with the keys its events name (none if it failed): everything queued goes now, once each. */
    end(keys: Key[]) {
      catchingUp = false;
      pending.push(...keys);
      flush();
    },
  };
}
