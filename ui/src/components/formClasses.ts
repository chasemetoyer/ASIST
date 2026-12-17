// U1.4: the filter forms' classes (docs/U1-4-VIEWS.md §1): labels at 13 px, fields 32 px tall.
export const FIELD = "flex flex-col gap-1 text-dense text-subtext";
const BOX = "h-8 rounded border border-border px-2 text-sm";
export const INPUT = `${BOX} bg-transparent text-text`;
export const SELECT = `${BOX} bg-background text-text`;

/** A date field, in mono. Empty, WebKit draws a placeholder date in the field's own color, so an empty
 *  field is muted: it mustn't look filled. */
export const dateInput = (value: string) => `${BOX} bg-transparent font-mono ${value ? "text-text" : "text-subtext"}`;
