// I1.9: Research Memory's view model (docs/I1-PLAN.md § I1.9). Pure, so `node --test` checks each
// verification's words: a model's judgment is never MROS's check, and nothing here is an approval.
import type { Facts } from "./timeline";

/** One verification as Research Memory gives it: EVENT-SCHEMA § Facts, with each method's own fields. */
export type Verification = Facts["verification"][number] & { check?: string; aspect?: string; item?: string; by?: string; verified?: boolean; record?: string; at?: number };

export interface MemoryEntry {
  id: string; kind: string; version: number; newest: boolean; createdAt: number; author: string; profileId: string | null;
  body: Record<string, unknown>; verification: Record<string, unknown>; verified: boolean;
  standing: { standing: string; why: string } | null; phase: string | null; papers: string[];
  cites: string[]; citedBy: string[]; objective: { id: string; title: string; projectId: string | null };
  facts: Omit<Facts, "verification"> & { verification: Verification[] };
}

/** A claim's link as MROS's level-1 check recorded it: to a paper, a run, or a record. */
export interface Link {
  link: number; source?: string; run?: string; record?: string; figure?: string; status: string; where?: string; why?: string;
  abstractOnly?: boolean; found?: { in?: string; section?: number; passageSha256?: string };
}

/** The standings a search can ask for (`research_memory::Query`), in words. */
export const STANDINGS: { id: string; label: string }[] = [
  { id: "", label: "Any standing" },
  { id: "settled", label: "Settled" },
  { id: "open", label: "Uncertain: requires review, pending or unavailable" },
  { id: "contested", label: "Contested: the judge and the Research Critic disagree, unreviewed" },
  { id: "superseded", label: "Superseded by a newer version" },
  { id: "changed-outside-mros", label: "Changed outside MROS: its signature fails" },
];

/** A record's line in the list: its own words where it has them. */
export function entryText(e: Pick<MemoryEntry, "kind" | "body">): string {
  const b = e.body;
  const t = (k: string) => (typeof b[k] === "string" ? (b[k] as string) : "");
  return t("text") || t("statement") || t("question") || t("summary") || t("procedure") || `A ${e.kind}`;
}

const said = (x: unknown) => (typeof x === "string" ? x : JSON.stringify(x ?? null));
const linkOf = (item: string | undefined) => (item?.startsWith("link:") ? Number(item.slice(5)) : null);

/** One verification, in words. A model's judgment says it isn't MROS's verification (I1-M2); a row
 *  whose signature fails says it can't be vouched for. */
export function verificationWords(v: Verification): string {
  const r = said(v.result);
  const changed = v.verified === false ? "; changed outside MROS, so it can't be vouched for" : "";
  switch (v.method) {
    case "mros-check":
      return `MROS's check (${v.check ?? "its own"}): ${r}${v.passed ? "" : ", not passed"}`;
    case "model-judgment": {
      const link = linkOf(v.item);
      const on = `${link !== null && Number.isFinite(link) ? ` on link ${link + 1}` : ""}${v.aspect ? ` (${v.aspect})` : ""}`;
      const calibration = v.calibrated ? (typeof v.accuracy === "number" ? `calibrated, ${Math.round(v.accuracy * 1000) / 10}% right on its calibration set` : "calibrated") : "uncalibrated";
      return `The claim judge's verdict${on}: ${r}. A model's judgment, not MROS's verification; ${calibration}${changed}`;
    }
    case "agent-review":
      return `The Research Critic's assessment: ${r}. An agent's review, not MROS's verification`;
    case "your-review":
      return `Your review: ${r}${changed}`;
    default:
      return `${v.method}: ${r}`;
  }
}

/** What a link points at, in words. */
export function linkTarget(l: Link): string {
  if (l.source) return l.source;
  if (l.run) return `run ${l.run}`;
  if (l.record) return l.figure ? `${l.record}'s ${l.figure}` : `record ${l.record}`;
  return "its source";
}

export type Step = { step: "claim" | "check" | "link" | "judge" | "critic" | "review"; label: string; link?: number; record?: string };

/** A claim's chain, step by step (I1-M1): the record; MROS's level-1 check; each link with its check
 *  and passage; the claim judge's verdicts; the Research Critic's assessment; your reviews. */
export function chainOf(e: MemoryEntry): Step[] {
  const kind = e.kind === "claim" && typeof e.body.kind === "string" ? e.body.kind : e.kind;
  const out: Step[] = [{ step: "claim", label: `A ${kind}: ${entryText(e)}` }];
  for (const v of e.facts.verification) if (v.method === "mros-check") out.push({ step: "check", label: verificationWords(v) });
  const links = (e.verification.links as Link[] | undefined) ?? [];
  const evidence = (e.body.evidence as { quote?: string }[] | undefined) ?? [];
  for (const l of links) {
    const quote = evidence[l.link]?.quote;
    const place = l.where ? `, in ${l.where}` : "";
    const why = l.why ? ` (${l.why})` : "";
    const full = l.abstractOnly ? ". MROS holds no full text of it, only its abstract" : "";
    out.push({ step: "link", link: l.link, label: `Link ${l.link + 1}: ${linkTarget(l)}${quote ? `, quoting “${quote}”` : ""}. MROS's check (level 1): ${l.status}${place}${why}${full}` });
  }
  for (const v of e.facts.verification) {
    if (v.method === "model-judgment") out.push({ step: "judge", label: verificationWords(v), ...(linkOf(v.item) !== null ? { link: linkOf(v.item)! } : {}) });
  }
  for (const v of e.facts.verification) {
    if (v.method === "agent-review") out.push({ step: "critic", label: verificationWords(v), ...(v.record ? { record: v.record } : {}) });
  }
  for (const v of e.facts.verification) if (v.method === "your-review") out.push({ step: "review", label: verificationWords(v) });
  return out;
}

/** Whether a link holds a passage MROS kept (so it can be read in place). */
export function hasPassage(e: MemoryEntry, link: number): boolean {
  const links = (e.verification.links as Link[] | undefined) ?? [];
  return !!links.find((l) => l.link === link)?.found?.passageSha256;
}

/** A passage's text split around its quote, from where MROS located it (byte offsets in the stored
 *  text, `judge::window`); else by the quote's words, whitespace-flexible; else unmarked. */
export function marked(text: string, quote: string, w?: { start?: number; quoteStart?: number | null; quoteEnd?: number | null }): [string, string, string] {
  if (w && typeof w.start === "number" && typeof w.quoteStart === "number" && typeof w.quoteEnd === "number") {
    const enc = new TextEncoder();
    const bytes = enc.encode(text);
    const lead = w.start > 0 ? enc.encode("… ").length : 0;
    const a = w.quoteStart - w.start + lead;
    const b = w.quoteEnd - w.start + lead;
    if (a >= 0 && a <= b && b <= bytes.length) {
      const d = new TextDecoder();
      return [d.decode(bytes.slice(0, a)), d.decode(bytes.slice(a, b)), d.decode(bytes.slice(b))];
    }
  }
  const words = quote.trim().split(/\s+/).filter(Boolean).map((x) => x.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  const m = words.length ? new RegExp(words.join("\\s+"), "i").exec(text) : null;
  if (!m) return [text, "", ""];
  return [text.slice(0, m.index), m[0], text.slice(m.index + m[0].length)];
}

/** The filters as the API takes them: blank ones left out. */
export function memoryQuery(f: Record<string, string>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(f)) if (v.trim()) out[k] = v.trim();
  return out;
}
