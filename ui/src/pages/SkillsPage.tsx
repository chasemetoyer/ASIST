// U1.3: Skills, formerly Customize (decided at U1.0; removals R1 and R2, approved 2026-11-07). It lists
// the skill catalog MROS imported, from GET /api/skills, which the server already sends. Importing
// and equipping stay on the Agent Control Center's Skill catalog card. The route stays /customize.
import { useQuery } from "@tanstack/react-query";
import { api, relativeTime } from "../api";
import { navigate } from "../router";
import { Button, PageHeader } from "../ui";
import { Section } from "../components/Layout";
import { EmptyState, ErrorState, LoadingState } from "../components/States";
import { StateLine } from "../components/StateLine";
import { skillsStateLine } from "../views/stateLines";

export function SkillsPage() {
  const view = useQuery({ queryKey: ["skill-catalog"], queryFn: api.skillCatalog });
  const c = view.data?.catalog;
  const packages = view.data?.packages ?? [];
  const toControlCenter = <Button onClick={() => navigate("/agents")}>Open the Agent Control Center</Button>;
  return (
    <>
      <PageHeader title="Skills" subtitle="The skill catalog MROS imported from your OpenResearch checkout. A harness version pins the skills it equips; its agent loads the others only when it asks." />
      {/* U2.7: its line of state, when a catalog is imported (else its empty state says so). */}
      {c && <StateLine className="mt-0 mb-6">{skillsStateLine({ skills: packages.length, imported: relativeTime(c.createdAt) })}</StateLine>}
      {view.isLoading && <LoadingState />}
      {view.error && <ErrorState error={view.error} />}
      {view.data && !c && <EmptyState drawing="skills" action={toControlCenter}>No skill catalog imported yet. Import it on the Agent Control Center's Skill catalog card.</EmptyState>}
      {c && (
        <Section title="The catalog" aside={<span className="text-sm text-subtext">{packages.length} {packages.length === 1 ? "skill" : "skills"}</span>}>
          <p className="mt-0 mb-3 text-sm text-subtext">
            Imported {relativeTime(c.createdAt)}
            {c.source.commit ? ` from commit ${c.source.commit.slice(0, 7)}` : ""}
            {c.source.openresearchVersion ? ` (OpenResearch ${c.source.openresearchVersion})` : ""}. Import it again, or equip a profile, on the Agent Control Center.
          </p>
          <ul aria-label="Skills in the catalog" className="m-0 list-none p-0">
            {packages.map((p) => (
              <li key={p.id} data-skill={p.name} className="border-t border-border-variant py-2">
                <span className="font-mono text-sm">{p.name}</span> <span className="text-xs text-subtext">· {p.files} {p.files === 1 ? "file" : "files"}</span>
                <div className="text-sm text-subtext">{p.description}</div>
                {p.unknownCommands.length > 0 && <div className="text-xs text-text">Uses commands MROS's orx doesn't know: {p.unknownCommands.join(", ")}</div>}
              </li>
            ))}
          </ul>
          <div className="mt-3">{toControlCenter}</div>
        </Section>
      )}
    </>
  );
}
