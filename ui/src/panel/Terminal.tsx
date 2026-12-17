// A project's terminal (moved from the side panel to the dock in U1.3). Its colors are the theme's
// tokens, re-read whenever the theme changes (U1.1). It names its project, so it never stands for
// another one. It keeps its session while mounted, and a hidden dock tab stays mounted, so switching
// tabs never ends it; closing its tab does, as closing the pane did.
import { useEffect, useRef } from "react";
import { motionReduced, useMotionReduced } from "../appearanceDom";
import type { Terminal } from "@xterm/xterm";
import { apiToken } from "../api";

export function TerminalView({ projectId, label }: { projectId: string; label: string }) {
  const host = useRef<HTMLDivElement>(null);
  const live = useRef<Terminal | null>(null);
  // U1.6: the cursor blinks only while motion is on; a terminal already open follows a change at once.
  // The host carries xterm's own option back, so a check reads what the terminal has.
  const reduced = useMotionReduced();
  useEffect(() => {
    if (!live.current) return;
    live.current.options.cursorBlink = !reduced;
    if (host.current) host.current.dataset.cursorBlink = String(live.current.options.cursorBlink);
  }, [reduced]);
  useEffect(() => {
    // U1.7 (docs/U1-7-PERFORMANCE.md §3.1): xterm loads with the first terminal you open, not with the
    // app. Its box is drawn at once; the terminal fills it when its code has arrived.
    let cancelled = false;
    let stop = () => {};
    void Promise.all([import("@xterm/xterm"), import("@xterm/addon-fit")]).then(([xterm, addon]) => {
      if (cancelled || !host.current) return;
      const colors = () => {
        const css = getComputedStyle(document.documentElement);
        return { background: css.getPropertyValue("--canvas").trim(), foreground: css.getPropertyValue("--text").trim(), cursor: css.getPropertyValue("--text").trim(), selectionBackground: css.getPropertyValue("--selection").trim() };
      };
      const term = new xterm.Terminal({
        fontFamily: getComputedStyle(document.documentElement).getPropertyValue("--mono"),
        fontSize: 13,
        cursorBlink: !motionReduced(),
        theme: colors(),
      });
      const themeWatch = new MutationObserver(() => (term.options.theme = colors()));
      themeWatch.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
      const fit = new addon.FitAddon();
      term.loadAddon(fit);
      term.open(host.current);
      live.current = term;
      host.current.dataset.cursorBlink = String(term.options.cursorBlink);
      // A hidden tab has no size: fitting it then would shrink the shell to nothing.
      const sized = () => !!host.current && host.current.clientWidth > 0 && host.current.clientHeight > 0;
      if (sized()) fit.fit();
      const socket = new WebSocket(`${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/api/terminal?project=${encodeURIComponent(projectId)}&token=${encodeURIComponent(apiToken)}`);
      socket.binaryType = "arraybuffer";
      const sendSize = () => socket.readyState === WebSocket.OPEN && socket.send(JSON.stringify({ type: "resize", cols: term.cols, rows: term.rows }));
      socket.onopen = sendSize;
      socket.onmessage = (e) => term.write(typeof e.data === "string" ? e.data : new Uint8Array(e.data));
      socket.onclose = () => term.write("\r\n\x1b[2m[terminal closed]\x1b[0m\r\n");
      const input = term.onData((data) => socket.readyState === WebSocket.OPEN && socket.send(data));
      const observer = new ResizeObserver(() => {
        if (!sized()) return;
        fit.fit();
        sendSize();
      });
      observer.observe(host.current);
      if (sized()) term.focus();
      stop = () => {
        themeWatch.disconnect();
        observer.disconnect();
        input.dispose();
        socket.close();
        live.current = null;
        term.dispose();
      };
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, [projectId]);
  return <div ref={host} role="group" aria-label={label} data-terminal={projectId} className="min-h-0 flex-1 bg-canvas p-2" />;
}
