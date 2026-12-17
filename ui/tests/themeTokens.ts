// U1.1: reads ui/src/styles/theme.css as the browser would for each theme. The light values are
// `:root`'s; the dark ones are `:root` with `:root[data-theme="dark"]` over it. Every var() is
// resolved to its final value, so the tests score what ships and never a copy.
import { readFileSync } from "node:fs";

export type Theme = "light" | "dark";

function blocks(css: string, selector: string): Record<string, string> {
  const out: Record<string, string> = {};
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const re = new RegExp(`(^|[}\\s])${selector.replace(/[[\]"=()]/g, (c) => "\\" + c)}\\s*\\{([^}]*)\\}`, "g");
  for (const m of clean.matchAll(re)) {
    for (const decl of m[2].split(";")) {
      const i = decl.indexOf(":");
      if (i < 0) continue;
      const name = decl.slice(0, i).trim();
      if (name.startsWith("--")) out[name] = decl.slice(i + 1).trim();
    }
  }
  return out;
}

export function themeTokens(path = new URL("../src/styles/theme.css", import.meta.url)): Record<Theme, Record<string, string>> {
  const css = readFileSync(path, "utf8");
  const root = blocks(css, ":root");
  const dark = { ...root, ...blocks(css, ':root[data-theme="dark"]') };
  const resolve = (all: Record<string, string>) => {
    const done: Record<string, string> = {};
    const get = (name: string, seen: string[] = []): string => {
      if (done[name] !== undefined) return done[name];
      if (seen.includes(name)) throw new Error(`a var() cycle: ${[...seen, name].join(" → ")}`);
      const raw = all[name];
      if (raw === undefined) throw new Error(`${name} isn't defined`);
      const v = raw.replace(/var\((--[a-z0-9-]+)\)/g, (_, n: string) => get(n, [...seen, name]));
      return (done[name] = v);
    };
    for (const n of Object.keys(all)) get(n);
    return done;
  };
  return { light: resolve(root), dark: resolve(dark) };
}
