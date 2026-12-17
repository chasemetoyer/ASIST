// U1.7 (docs/U1-7-PERFORMANCE.md §3.4): a long text (a run's log, a file, a diff) drawn line by line, only the
// lines in view, once it passes LONG_TEXT lines; below that its caller draws it as before. Its lines don't wrap,
// since each row has one height: the view scrolls sideways instead. Select-all and find reach only the lines
// drawn, so it has Copy all.
import { forwardRef, useEffect, useLayoutEffect, useMemo, useRef, useState, type ForwardedRef, type MutableRefObject } from "react";
import { windowOf } from "../data/virtual";
import { cx } from "../cx";
import { Button } from "../ui";

export { isLong, LONG_TEXT } from "../data/longText";

const LINE = "whitespace-pre px-3 font-mono text-xs leading-relaxed";

type Props = {
  text: string;
  /** The region's name, as the short form had it. */
  label: string;
  className?: string;
  /** A line's own attributes and classes (a diff's added and removed lines). */
  lineProps?: (line: string) => { className?: string; data?: Record<string, string> };
  /** Kept at the newest line, as a run's log is, whenever the text or the line's height changes. */
  follow?: boolean;
};

export const LongText = forwardRef(function LongText({ text, label, className, lineProps, follow = false }: Props, ref: ForwardedRef<HTMLDivElement>) {
  const lines = useMemo(() => text.split("\n"), [text]);
  const box = useRef<HTMLDivElement | null>(null);
  const probe = useRef<HTMLDivElement>(null);
  const [row, setRow] = useState(20);
  const [top, setTop] = useState(0);
  const [height, setHeight] = useState(400);
  const [copied, setCopied] = useState(false);
  // A line's height as drawn, at this text size, and the box's.
  useLayoutEffect(() => {
    const measure = () => {
      if (probe.current) setRow(Math.max(1, probe.current.getBoundingClientRect().height));
      if (box.current) setHeight(box.current.clientHeight);
    };
    measure();
    const o = new ResizeObserver(measure);
    if (probe.current) o.observe(probe.current);
    if (box.current) o.observe(box.current);
    return () => o.disconnect();
  }, []);
  useEffect(() => setCopied(false), [text]);
  // At the newest line once laid out at the measured height: a caller's own jump, before the line's height
  // is measured (at a larger text size, say), would land short of it.
  useLayoutEffect(() => {
    if (follow && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [follow, text, row]);
  const w = windowOf(top, height, row, lines.length, 30);
  const setBox = (el: HTMLDivElement | null) => {
    box.current = el;
    if (typeof ref === "function") ref(el);
    else if (ref) (ref as MutableRefObject<HTMLDivElement | null>).current = el;
  };
  return (
    <div className={cx("flex min-h-0 flex-1 flex-col", className)} data-long-text>
      <div className="flex shrink-0 items-center gap-2 border-b border-border-variant px-3 py-1 text-xs text-subtext">
        <span className="min-w-0 flex-1">
          <span className="font-mono tabular-nums">{lines.length.toLocaleString()}</span> lines, drawn as you scroll: find and select-all reach only those in view.
        </span>
        <Button onClick={() => void navigator.clipboard?.writeText(text).then(() => setCopied(true))} className="h-6 px-2 text-xs">{copied ? "Copied" : "Copy all"}</Button>
      </div>
      {/* Named and focusable so the keyboard can scroll it, as the short form is. */}
      <div ref={setBox} role="region" tabIndex={0} aria-label={label} onScroll={(e) => setTop(e.currentTarget.scrollTop)} className="relative min-h-0 flex-1 overflow-auto bg-canvas py-3">
        <div ref={probe} aria-hidden="true" className={cx(LINE, "invisible absolute")}>M</div>
        <div style={{ height: lines.length * row }}>
          <div style={{ height: w.before }} />
          {lines.slice(w.start, w.end).map((line, k) => {
            const own = lineProps?.(line);
            const data = Object.fromEntries(Object.entries(own?.data ?? {}).map(([key, v]) => [`data-${key}`, v]));
            return (
              <div key={w.start + k} data-line={w.start + k + 1} className={cx(LINE, own?.className)} style={{ height: row }} {...data}>
                {line || " "}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
});
