/**
 * R2.10: the literature services, what OpenAlex says is left of your key's allowance, a mandate's
 * extensions, and what an assignment's agent did, in words. Never your key: the window only ever
 * says whether MROS has one.
 */

/** Money as the window shows it (`api.usd`'s rule, kept here so this module has no imports). */
function usd(value: number): string {
  if (value === 0) return "$0.00";
  if (Math.abs(value) < 0.01) return `$${value.toFixed(4)}`;
  return `$${value.toFixed(2)}`;
}

export interface OpenalexAllowance { remainingUsd: number | null; limitUsd: number | null; prepaidUsd: number | null; resetsAt: number | null; seenAt: number }
export interface OpenalexView { keySet: boolean; allowance: OpenalexAllowance | null; stop: { kind: "spent" | "paced"; until: number } | null }
export interface LiteratureService { id: string; name: string; hosts: string[]; what: string; off: string | null }
export interface LiteratureView { openalex: OpenalexView; services: LiteratureService[] }
export interface MandateExtension { id: string; addEffects: string[]; literatureQueries: number | null; approval: string; at: number; verified: boolean }
export interface ActivityItem { seq: number; at: number; what: string; detail: string; status: number; ok: boolean; why: string | null }
export interface ActivityView { assignment: string; items: ActivityItem[]; lost: number }

const defaultClock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

/** What OpenAlex's last answer said of the allowance, and whether it is spent. */
export function allowanceLine(v: OpenalexView, now = Date.now(), clock = defaultClock): string {
  const parts: string[] = [v.keySet ? "Your key is stored" : "No key: OpenAlex's small keyless allowance"];
  const a = v.allowance;
  if (!a) parts.push("not checked yet");
  else {
    if (a.remainingUsd != null && a.limitUsd != null) parts.push(`${usd(a.remainingUsd)} of today's ${usd(a.limitUsd)} left`);
    else if (a.remainingUsd != null) parts.push(`${usd(a.remainingUsd)} left today`);
    if (a.prepaidUsd != null) parts.push(`${usd(a.prepaidUsd)} prepaid`);
    if (a.resetsAt != null) parts.push(`resets at ${clock(a.resetsAt)}`);
  }
  if (v.stop && v.stop.until > now) {
    parts.push(v.stop.kind === "spent"
      ? `spent until ${clock(v.stop.until)}: MROS sends it no searches or lists until then`
      : `OpenAlex asked MROS to wait until ${clock(v.stop.until)}, with money left: no searches or lists until then`);
  }
  return parts.join(" · ");
}

const NAMES: Record<string, string> = { openalex: "OpenAlex", alphaxiv: "alphaXiv", arxiv: "arXiv", "arxiv-fulltext": "arXiv full text", pubmed: "PubMed", biorxiv: "bioRxiv" };

/** What an extension of a mandate added, at your approval. */
export function extensionLine(e: MandateExtension): string {
  const added = e.addEffects.map((x) => x.replace(/^literature:/, "")).map((x) => NAMES[x] ?? x);
  const parts: string[] = [];
  if (added.length) parts.push(`its agents may also query ${added.join(", ")}`);
  if (e.literatureQueries != null) parts.push(`up to ${e.literatureQueries} literature queries in all`);
  return `Extended at your approval: ${parts.join("; ")}${e.verified ? "" : ". Changed outside MROS, so nothing runs under it"}`;
}

/** One request of an agent, on one line: what, and why it didn't succeed. */
export function activityLine(i: ActivityItem): string {
  return i.ok ? i.detail : `${i.detail} — failed (${i.status})${i.why ? `: ${i.why}` : ""}`;
}

/** How many of an agent's requests failed, said once. */
export function activitySummary(items: ActivityItem[]): string {
  const failed = items.filter((i) => !i.ok).length;
  const n = items.length;
  return `${n} request${n === 1 ? "" : "s"}${failed ? `, ${failed} failed` : ""}`;
}
