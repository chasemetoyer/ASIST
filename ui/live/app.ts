// The running app's loopback UI, opened read-only. The token is read from MROS's owner-only file
// and only ever placed in the page's URL fragment, which the server never receives; it is never
// printed. Every request but GET (and HEAD) is aborted and counted.
import type { Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

export const port = Number(process.env.MROS_LIVE_PORT ?? 4801);

export async function openReadOnly(page: Page, path = "/"): Promise<{ blocked: string[] }> {
  const token = readFileSync(join(homedir(), "Library/Application Support/MROS/api-token"), "utf8").trim();
  const blocked: string[] = [];
  await page.route("**/*", (route) => {
    const r = route.request();
    if (r.method() === "GET" || r.method() === "HEAD") return route.continue();
    blocked.push(`${r.method()} ${new URL(r.url()).pathname}`);
    return route.abort();
  });
  await page.goto(`http://127.0.0.1:${port}${path}#token=${token}`);
  return { blocked };
}
