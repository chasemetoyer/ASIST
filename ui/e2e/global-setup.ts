// Starts a throwaway MROS for the WebKit tests: the debug binary (`cargo build` first), serving
// the UI built into ui/dist (`npm run build` first), on a free port, with a temporary data folder
// whose secrets stay in a file there (MROS_SECRET_STORE=file, debug builds only), never the
// Keychain or your store.
import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, existsSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

export const STATE = resolve(import.meta.dirname, "../../target/e2e-state.json");

function freePort(): Promise<number> {
  return new Promise((ok, fail) => {
    const s = createServer();
    s.listen(0, "127.0.0.1", () => {
      const port = (s.address() as { port: number }).port;
      s.close(() => ok(port));
    });
    s.on("error", fail);
  });
}

export default async function globalSetup() {
  const binary = resolve(import.meta.dirname, "../../target/debug/mros");
  if (!existsSync(binary)) throw new Error(`no debug build at ${binary}: run cargo build first`);
  if (!existsSync(resolve(import.meta.dirname, "../dist/index.html"))) throw new Error("no ui/dist: run npm run build first");
  const data = mkdtempSync(join(tmpdir(), "mros-e2e-"));
  const port = await freePort();
  const child = spawn(binary, ["up", "--no-browser", "--port", String(port)], {
    // I1.4: test runtimes (debug builds only), so a test can run a scripted objective here.
    env: { ...process.env, MROS_DATA_DIR: data, MROS_SECRET_STORE: "file", MROS_TEST_SHOW_PRESENCE: "1", MROS_NO_DEMO: "1", MROS_TEST_RUNTIMES: "1" },
    stdio: ["ignore", "pipe", "pipe"],
    detached: false,
  });
  const [url, presence]: [string, string] = await new Promise((ok, fail) => {
    let out = "";
    const timer = setTimeout(() => fail(new Error(`MROS didn't start: ${out}`)), 20_000);
    child.stdout!.on("data", (d) => {
      out += d.toString();
      const m = out.match(/mros up: open (http:\/\/127\.0\.0\.1:\d+\/#token=\S+)/);
      // The presence secret, which debug builds print for tests (MROS_TEST_SHOW_PRESENCE).
      const p = out.match(/presence=(\S+)/);
      if (m && p) {
        clearTimeout(timer);
        ok([m[1], p[1]]);
      }
    });
    child.on("exit", (code) => fail(new Error(`MROS exited (${code}): ${out}`)));
  });
  writeFileSync(STATE, JSON.stringify({ url, pid: child.pid, data, port, presence }));
  process.env.MROS_E2E_URL = url;
  process.env.MROS_E2E_ORIGIN = `http://127.0.0.1:${port}`;
}
