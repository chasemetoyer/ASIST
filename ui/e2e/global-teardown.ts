// Stops the throwaway MROS and removes its temporary data folder.
import { readFileSync, rmSync, existsSync } from "node:fs";
import { STATE } from "./global-setup.ts";

export default async function globalTeardown() {
  if (!existsSync(STATE)) return;
  const { pid, data } = JSON.parse(readFileSync(STATE, "utf8"));
  try {
    process.kill(pid, "SIGTERM");
  } catch {
    // already gone
  }
  await new Promise((r) => setTimeout(r, 500));
  if (typeof data === "string" && data.includes("mros-e2e-")) rmSync(data, { recursive: true, force: true });
  rmSync(STATE, { force: true });
}
