// U1.5 (docs/U1-5-IDENTITY.md §2.5): the empty states' drawings, drawn in-house for A.S.I.S.T. Ink line
// art in the text's own color (currentColor), over a faint wash, so both themes hold; hidden from screen
// readers, since each empty state's sentence carries its meaning. Decoration never imitates data: no
// charts, no axes, nothing animated. Each is approved by you before it's wired into its empty state.
import type { ReactNode } from "react";

export type DrawingName = "memory" | "experiments" | "tasks" | "activity" | "runs" | "skills" | "research" | "chat" | "files";

/** A faint ink spot behind the subject; its shape varies a little from drawing to drawing. */
function Wash({ d }: { d: string }) {
  return <path d={d} fill="currentColor" stroke="none" opacity={0.07} />;
}

const DRAWINGS: Record<DrawingName, ReactNode> = {
  // Research Memory, no records: an open notebook, its lines still blank, a ribbon in it.
  memory: (
    <>
      <Wash d="M24 72C20 46 50 22 84 24C118 26 142 42 138 68C134 92 102 100 72 96C44 92 28 92 24 72Z" />
      <path d="M80 32C68 28 46 28 30 32V90C46 86 68 86 80 90Z" />
      <path d="M80 32C92 28 114 28 130 32V90C114 86 92 86 80 90Z" />
      <path d="M38 44H72M38 52H72M38 60H72M38 68H66" opacity={0.55} />
      <path d="M88 44H122M88 52H122M88 60H122M88 68H110" opacity={0.55} />
      <path d="M112 30V50L116 46L120 50V30" />
      <path d="M34 96L40 92M44 96L50 92M54 96L60 92M100 96L106 92M110 96L116 92M120 96L126 92" opacity={0.4} />
    </>
  ),
  // The Experiment Explorer, no experiments: a flask on the bench, a few bubbles rising.
  experiments: (
    <>
      <Wash d="M30 74C24 50 48 26 80 26C112 26 136 46 132 72C128 94 100 100 76 98C50 96 34 94 30 74Z" />
      <path d="M68 24H92" />
      <path d="M72 24V44L50 84C48 88 50 90 54 90H106C110 90 112 88 110 84L88 44V24" />
      <path d="M58 74C64 71 68 71 72 74C76 77 80 77 86 74C92 71 96 71 102 74" opacity={0.7} />
      <circle cx="77" cy="64" r="2" />
      <circle cx="85" cy="58" r="1.5" />
      <circle cx="80" cy="51" r="1" />
      <path d="M34 94H126" />
      <path d="M44 98L48 94M56 98L60 94M100 98L104 94M112 98L116 94" opacity={0.4} />
    </>
  ),
  // The Task Explorer, no tickets: a clipboard whose boxes are all still empty.
  tasks: (
    <>
      <Wash d="M34 70C28 46 52 24 82 24C114 24 136 42 132 68C128 92 102 100 78 98C52 96 38 92 34 70Z" />
      <rect x="52" y="24" width="56" height="70" rx="4" />
      <rect x="68" y="18" width="24" height="10" rx="3" />
      <rect x="60" y="40" width="7" height="7" rx="1" />
      <rect x="60" y="54" width="7" height="7" rx="1" />
      <rect x="60" y="68" width="7" height="7" rx="1" />
      <path d="M73 43.5H98M73 57.5H94M73 71.5H96" opacity={0.55} />
    </>
  ),
  // Activity, no events yet: an hourglass, its sand still.
  activity: (
    <>
      <Wash d="M32 72C26 48 50 24 80 24C112 24 134 44 130 70C126 94 100 100 76 98C52 96 38 94 32 72Z" />
      <path d="M56 22H104M56 94H104" />
      <path d="M62 22V94M98 22V94" opacity={0.5} />
      <path d="M68 26C68 44 78 50 80 58C82 50 92 44 92 26" />
      <path d="M68 90C68 72 78 66 80 58C82 66 92 72 92 90" />
      <path d="M71 90C74 82 86 82 89 90Z" fill="currentColor" stroke="none" opacity={0.3} />
      <path d="M73 34H87" opacity={0.3} />
    </>
  ),
  // Run history, no runs: a stopwatch at zero.
  runs: (
    <>
      <Wash d="M34 72C28 48 52 26 82 26C112 26 134 44 130 70C126 94 100 100 78 98C54 96 40 94 34 72Z" />
      <circle cx="80" cy="64" r="26" />
      <rect x="75" y="28" width="10" height="6" rx="1.5" />
      <path d="M80 34V38M99 45L103 41" />
      <path d="M80 41V44M80 84V87M57 64H60M100 64H103M64 48L66 50M94 78L96 80M96 48L94 50M66 78L64 80" opacity={0.55} />
      <path d="M80 64V47" />
      <circle cx="80" cy="64" r="1.5" fill="currentColor" stroke="none" />
    </>
  ),
  // Skills, no catalog yet: a card index, its cards still blank.
  skills: (
    <>
      <Wash d="M30 72C26 48 52 26 82 26C114 26 136 46 132 72C128 94 100 100 76 98C50 96 34 94 30 72Z" />
      <path d="M54 58L58 32H98L102 58" />
      <path d="M62 58L68 38H108L106 58" />
      <path d="M86 38V34H98V38" opacity={0.6} />
      <path d="M42 58H118L112 92H48Z" />
      <rect x="70" y="70" width="20" height="8" rx="1" />
      <path d="M50 96L54 92M60 96L64 92M98 96L102 92M108 96L112 92" opacity={0.4} />
    </>
  ),
  // The Research pane, no objective here: a lens over a page.
  research: (
    <>
      <Wash d="M30 70C24 46 48 22 80 22C114 22 138 42 134 70C130 94 102 100 76 98C50 96 36 92 30 70Z" />
      <path d="M44 24H92L104 36V94H44Z" />
      <path d="M92 24V36H104" />
      <path d="M54 46H92M54 54H88M54 62H84" opacity={0.55} />
      <circle cx="98" cy="72" r="15" />
      <path d="M90 64C92 61 96 60 99 61" opacity={0.5} />
      <path d="M109 83L124 98" strokeWidth={4} />
    </>
  ),
  // A new chat: a nib and a blank page, a question to ask.
  chat: (
    <>
      <Wash d="M28 72C22 48 46 24 78 24C112 24 136 44 132 70C128 94 100 100 74 98C48 96 34 94 28 72Z" />
      <rect x="38" y="28" width="62" height="64" rx="2" />
      <path d="M62 50C62 44 66 41 71 41C76 41 80 44 80 49C80 54 76 56 71 58V63" opacity={0.6} />
      <circle cx="71" cy="70" r="1.2" fill="currentColor" stroke="none" opacity={0.6} />
      <path d="M112 20L126 34L102 72L94 76L98 68Z" />
      <path d="M98 68L106 56" />
      <circle cx="108" cy="50" r="2" />
      <circle cx="94" cy="78" r="1.5" fill="currentColor" stroke="none" />
    </>
  ),
  // An empty project's Files: a folder, open and empty.
  files: (
    <>
      <Wash d="M30 72C24 48 50 26 82 26C114 26 138 46 134 72C130 94 102 100 76 98C50 96 36 94 30 72Z" />
      <path d="M40 88V38H62L68 44H118V58" />
      <path d="M40 88L50 58H128L118 88Z" />
      <path d="M44 94L48 90M54 94L58 90M104 94L108 90M114 94L118 90" opacity={0.4} />
    </>
  ),
};

/** One of the empty states' drawings, 160 × 112, in the text's own color, hidden from screen readers. */
export function Drawing({ name, className }: { name: DrawingName; className?: string }) {
  return (
    <svg viewBox="0 0 160 112" width={160} height={112} aria-hidden="true" data-drawing={name} className={className} fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round">
      {DRAWINGS[name]}
    </svg>
  );
}

export const DRAWING_NAMES = Object.keys(DRAWINGS) as DrawingName[];
