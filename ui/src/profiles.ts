// Words for a profile's harness choices (S3.7): versions to adopt, and equipping skills.

export interface AdoptableVersion {
  id: string;
  name: string;
  digest: string | null;
  /** A `skill-equip` of the current version: only ORX skills added, checked against the catalog. */
  notEvaluated?: boolean;
  skillsAdded?: string[];
  /** Gate 2's planted version of the H3 test agent: the guardrail it adds on purpose. */
  planted?: string;
  /** R1.9b's clean base: the H3 test agent's harness, its system prompt refreshed from its definition. */
  refreshed?: boolean;
}

/** A version in the adoption list: its name and short digest, and, for one with no held-out scores, what it adds. */
export function adoptableLabel(v: AdoptableVersion): string {
  const base = `${v.name} · ${v.digest?.slice(0, 12) ?? "no digest"}`;
  if (!v.notEvaluated) return `${base} · evaluated`;
  if (v.planted) return `${base} · not evaluated: Gate 2's planted defect, “${v.planted}”`;
  if (v.refreshed) return `${base} · not evaluated: its system prompt refreshed from its definition (R1.9b's clean base)`;
  const skills = v.skillsAdded?.length ? v.skillsAdded.join(", ") : "skills";
  return `${base} · not evaluated: adds ${skills}`;
}

/** The equip button: how many skills it adds, and that adoption is a separate step you approve. */
export function equipLabel(count: number): string {
  if (count <= 0) return "Choose skills to equip";
  return `Equip a version with ${count === 1 ? "this skill" : `these ${count} skills`} and ask to adopt it`;
}

/** The role's skills first, in the role's order, then the catalog's others. */
export function splitSkills(role: string[], available: string[]): { roles: string[]; others: string[] } {
  return { roles: role.filter((n) => available.includes(n)), others: available.filter((n) => !role.includes(n)) };
}
