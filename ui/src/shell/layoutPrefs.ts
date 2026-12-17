// U1.6, batch 2 (docs/U1-6-CUSTOMIZATION.md §4): the rail's pins and order, and the inspector's position,
// kept in the layout state on the server (ui_state), each a top-level key. The server stores whatever it's
// sent, so every value is checked when it's read. The defaults are U1.5's look: nothing pinned, the
// groups in their order, the inspector on the right. Pure, so the unit tests can read it.
// With its extension, so the unit tests (node, no bundler) can import this file.
import { GROUPS, PAGE_LABEL, type PageId, type RailGroup } from "./nav.ts";

export const GROUP_IDS = GROUPS.map((g) => g.id);

/** The groups' order: the ids it names, once each and only those that exist, then any it left out, in
 *  their usual order. */
export function readRailOrder(raw: unknown): string[] {
  const named = Array.isArray(raw) ? raw.filter((x): x is string => typeof x === "string" && GROUP_IDS.includes(x)) : [];
  const once = [...new Set(named)];
  return [...once, ...GROUP_IDS.filter((id) => !once.includes(id))];
}

/** The groups as the rail shows them: ⌘1–5 follow the order shown. */
export function orderedGroups(order: string[]): RailGroup[] {
  return readRailOrder(order).map((id, i) => ({ ...GROUPS.find((g) => g.id === id)!, n: (i + 1) as RailGroup["n"] }));
}

/** One step up or down; at an end it stays. */
export function moveGroup(order: string[], id: string, step: -1 | 1): string[] {
  const list = readRailOrder(order);
  const i = list.indexOf(id);
  const j = i + step;
  if (i < 0 || j < 0 || j >= list.length) return list;
  [list[i], list[j]] = [list[j], list[i]];
  return list;
}

export type Pin = { kind: "page"; id: PageId } | { kind: "project"; id: string };
const isPage = (id: unknown): id is PageId => typeof id === "string" && Object.prototype.hasOwnProperty.call(PAGE_LABEL, id);

/** Your pins, in the order you pinned them: a page MROS knows, or a project by its id, once each. */
export function readRailPinned(raw: unknown): Pin[] {
  const out: Pin[] = [];
  for (const p of Array.isArray(raw) ? raw : []) {
    const o = p && typeof p === "object" ? (p as Record<string, unknown>) : {};
    const pin: Pin | null = o.kind === "page" && isPage(o.id) ? { kind: "page", id: o.id } : o.kind === "project" && typeof o.id === "string" && o.id !== "" ? { kind: "project", id: o.id } : null;
    if (pin && !out.some((q) => q.kind === pin.kind && q.id === pin.id)) out.push(pin);
  }
  return out;
}
export const isPinned = (pins: Pin[], pin: Pin) => pins.some((p) => p.kind === pin.kind && p.id === pin.id);
/** Pinned, or unpinned if it was. */
export function togglePin(pins: Pin[], pin: Pin): Pin[] {
  return isPinned(pins, pin) ? pins.filter((p) => !(p.kind === pin.kind && p.id === pin.id)) : [...pins, pin];
}

export type InspectorPosition = "right" | "bottom";
export const readInspectorPosition = (raw: unknown): InspectorPosition => (raw === "bottom" ? "bottom" : "right");

export const INSPECTOR_HEIGHT_MIN = 200;
export const INSPECTOR_HEIGHT_DEFAULT = 320;
/** A bottom inspector's height: the one saved (else the default), never under 200 px, and never more than
 *  the room it has, which leaves the list three rows. */
export function inspectorHeight(saved: unknown, room: number): number {
  const h = typeof saved === "number" && Number.isFinite(saved) ? saved : INSPECTOR_HEIGHT_DEFAULT;
  return Math.round(Math.max(INSPECTOR_HEIGHT_MIN, Math.min(h, room)));
}
