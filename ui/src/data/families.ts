// I1.3b: every query family the UI reads, with what keeps it current, so narrowing invalidation
// can't silently stop a page updating (docs/I1-PLAN.md § I1.3). A test scans ui/src and fails on a
// family this table lacks.
//
// - "log": invalidated by the events the doorbell's catch-up reads (catchup.ts, keysFor);
// - "stream": by the stream's own entity notice (events.ts), named;
// - "polls": refetched on an interval while shown;
// - "asked": fetched when you open or change it, and changed only by you there.

export type Kept = "log" | "stream" | "polls" | "asked";

export const FAMILIES: Record<string, Kept[]> = {
  "activity": ["log", "polls"],
  "approvals": ["log"],
  "canary": ["stream"],
  "chats": ["stream"],
  "compute": ["log", "stream", "polls"],
  "diagnoses": ["log"],
  "drafts": ["log"],
  "engine": ["log", "stream", "polls"],
  "env": ["stream"],
  "event-log": ["log"],
  "experiments": ["log", "stream"],
  "experiments-all": ["log"],
  "file": ["asked"],
  "files": ["asked"],
  "git": ["asked"],
  "harness-diff": ["stream"],
  "harness-evidence": ["log"],
  "harness-version": ["log", "stream"],
  "harness-versions": ["log", "stream"],
  "harness2-jobs": ["polls"],
  "harness2-log": ["polls"],
  "harness2-status": ["polls"],
  "harnesses": ["log"],
  "improvement": ["log", "stream", "polls"],
  "improvement-catalog": ["asked"],
  "improvements": ["log", "stream", "polls"],
  "judge": ["log", "polls"],
  "literature": ["log", "polls"],
  "measure": ["stream"],
  "memory": ["polls"],
  "messages": ["stream"],
  "model-config": ["stream"],
  "notices": ["log"],
  // U1.3: the command palette's searches, made only while it is open, on what you type.
  "palette": ["asked"],
  "private-files": ["asked"],
  "profile": ["log", "stream"],
  "profiles": ["log", "stream"],
  "project-ui": ["asked"],
  "projects": ["stream"],
  "proposals": ["log", "polls"],
  "providers": ["log", "stream", "polls"],
  "research": ["log", "polls"],
  "research-memory": ["log"],
  "research-objectives": ["log", "polls"],
  "runs": ["log", "stream"],
  "runtime": ["asked"],
  "runtime-sign-ins": ["asked"],
  "settings": ["stream"],
  "skill-catalog": ["asked"],
  "spend": ["log"],
  "stagnation-settings": ["asked"],
  "sweep": ["log"],
  "ticket": ["log", "stream", "polls"],
  "tickets": ["log", "stream"],
  "tools": ["asked"],
  "ui-state": ["asked"],
  "usage": ["log", "stream", "polls"],
};
