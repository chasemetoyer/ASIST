// U1.2: the approval card (docs/U1-2-COMPONENTS.md; design system §7). One card for every approval.
// It presents and gates; the caller keeps its own action, so approving does exactly what it did.
// Without you at the window, Approve is off and says why, word for word (the integrity wording,
// design system §12). Whether Decline needs you there is the caller's, set as its page behaves today.
import { useId, type ReactNode } from "react";
import type { Approval } from "../api";
import { relativeTime } from "../api";
import { authorizationReason, usd } from "../views/control";
import { cx } from "../cx";
import { InlineError } from "./InlineError";

/** An expiry, in words, from now. */
export function expiryWords(expiresAt: number, now = Date.now()): string {
  const ms = expiresAt - now;
  if (!expiresAt) return "";
  if (ms <= 0) return "expired";
  const m = Math.round(ms / 60_000);
  if (m < 60) return `expires in ${m} min`;
  const h = Math.round(m / 60);
  if (h < 48) return `expires in ${h} h`;
  return `expires in ${Math.round(h / 24)} days`;
}

export function ApprovalCard({
  approval: a, presence, approveLabel, declineLabel = "Decline", onApprove, onDecline, declineNeedsPresence, approving, declining, error, whyId, compact, actions, children, now, appliedAt, stacked, ...rest
}: {
  approval: Approval;
  /** The presence secret, or "" when the page wasn't opened from the window. */
  presence: string;
  approveLabel?: ReactNode;
  declineLabel?: ReactNode;
  /** U1.4: absent for a card with no single Approve (the research choice card, batch 5). */
  onApprove?: () => void;
  /** U1.4: absent where the page offers no Decline today (§4: each site's behavior kept). */
  onDecline?: () => void;
  /** Today's behavior, per page: whether Decline is gated on presence too. */
  declineNeedsPresence: boolean;
  /** Approve is off while its request runs. */
  approving?: boolean;
  /** Decline is off while its request runs, where its page does that today. */
  declining?: boolean;
  error?: unknown;
  /** The id of an explanation the caller already shows; without it the card shows its own. */
  whyId?: string;
  /** One line: the title with its ceiling, and the two actions. */
  compact?: boolean;
  /** Further actions, for a card already decided (run it, stop its spending). */
  actions?: ReactNode;
  children?: ReactNode;
  now?: number;
  /** U1.4: for a card applied on its own page, where (in place of Approve, which would strand it). */
  appliedAt?: ReactNode;
  /** U1.4: its buttons under its body, for a narrow pane (the side panel's research view). */
  stacked?: boolean;
} & Record<`data-${string}`, string | undefined>) {
  const ownWhy = useId();
  const why = authorizationReason(presence);
  const describedBy = why ? whyId ?? ownWhy : undefined;
  const pending = a.status === "pending";
  const approveOff = !!why || !!approving;
  const declineOff = (declineNeedsPresence && !!why) || !!declining;
  // U1.6: in a stacked card (a narrow pane), above 100% text, a long label may wrap. At 100% and below,
  // and in every other card, the buttons are as they were.
  const sized = stacked && !compact ? "h-8 whitespace-nowrap larger-text:h-auto larger-text:min-h-8 larger-text:py-1 larger-text:text-start larger-text:whitespace-normal" : "h-8 whitespace-nowrap";
  const approveButton = appliedAt ?? (onApprove ? <button type="button" disabled={approveOff} aria-describedby={describedBy} onClick={onApprove} className={cx("inline-flex items-center gap-1.5 rounded-md bg-human-action px-3 text-sm text-human-action-fg hover:opacity-90 disabled:opacity-50", sized, compact && "h-7 px-2")}>{approveLabel}</button> : null);
  const declineButton = onDecline ? <button type="button" disabled={declineOff} aria-describedby={declineNeedsPresence ? describedBy : undefined} onClick={onDecline} className={cx("inline-flex items-center gap-1.5 rounded-md border border-border px-3 text-sm text-text hover:bg-surface disabled:opacity-50", sized, compact && "h-7 px-2")}>{declineLabel}</button> : null;
  const buttons = pending && (approveButton || declineButton) ? <>{approveButton}{declineButton}</> : null;
  const worst = (a.estimate as { worstCaseUsd?: number })?.worstCaseUsd ?? a.estimateUsd;
  const who = a.requestedBy === "user" ? "you" : "an agent or script";
  const expiry = pending ? expiryWords(a.expiresAt, now) : "";
  // U1.4: the message in the text color, after a red mark (hues are marks).
  const errorText = <InlineError error={error} className="mt-1" />;
  if (compact) {
    return (
      <div data-approval={a.id} data-status={a.status} className="flex flex-wrap items-center gap-2 py-1" {...rest}>
        <span className="min-w-0 flex-1">{a.title} (at most {usd(a.maxUsd)})</span>
        {buttons}
        {errorText}
      </div>
    );
  }
  return (
    <div data-approval={a.id} data-status={a.status} className="relative rounded-xl border border-border-variant py-3 ps-5 pe-4" {...rest}>
      {pending && <span aria-hidden="true" className="absolute inset-y-3 start-1.5 w-1 rounded-full bg-human-action" />}
      <div className={cx("flex items-start", stacked ? "flex-col gap-2" : "justify-between gap-4")}>
        {/* U1.4: a long id in its words breaks, rather than running past the card (the research choice card's detail names its records). */}
        <div className="min-w-0 wrap-break-word">
          <div className="text-base font-medium">{a.title}</div>
          {/* U1.4: its line breaks kept (the research choice card's detail lists its candidates). */}
          {a.detail && <div className="mt-0.5 text-sm whitespace-pre-line text-subtext">{a.detail}</div>}
          <div className="mt-1 text-sm" data-ceiling>
            {a.kind === "harness2-model-run" ? "Expected" : "Worst case"} <strong>{usd(worst)}</strong> · ceiling <strong>{usd(a.maxUsd)}</strong>
            {!pending && <> · spent {usd(a.spentUsd)}</>}
            <span className="text-subtext"> · requested by {who} {relativeTime(a.createdAt)} · {a.status}{expiry && ` · ${expiry}`}</span>
          </div>
          {children}
          {errorText}
          {pending && why && !whyId && <p id={ownWhy} className="mt-2 mb-0 text-sm" data-why-presence>{why}</p>}
        </div>
        {/* A pending card with nothing to press beside its body (the choice card: its controls are in its
            body) draws no column, so its body keeps the width; every other card is as it was. */}
        {(buttons || actions || !pending) && (
          <div className={cx("flex shrink-0 gap-2", stacked && "flex-wrap")}>
            {buttons}
            {actions}
          </div>
        )}
      </div>
    </div>
  );
}
