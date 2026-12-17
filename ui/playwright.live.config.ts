// I1.0: the packaged app's own UI, checked read-only on your running MROS (docs/I1-PLAN.md
// § I1.0). Playwright's WebKit opens the app's loopback UI with its API token, and every request
// but a read is blocked before it leaves the page: nothing is written to your store. Approvals
// and anything needing presence stay yours, in the window.
import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./live",
  testMatch: /.*\.spec\.ts/,
  timeout: 30_000,
  workers: 1,
  reporter: [["list"]],
  outputDir: "../target/live-results",
  projects: [{ name: "packaged-ui", use: { browserName: "webkit", viewport: { width: 1280, height: 800 } } }],
});
