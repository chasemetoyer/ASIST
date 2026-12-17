// U1.2: the component tests in WebKit, on the component gallery (docs/U1-2-COMPONENTS.md). The gallery
// is served by the project's own Vite for these tests only; no MROS is started.
import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./components",
  testMatch: /.*\.spec\.ts/,
  timeout: 30_000,
  workers: 1,
  reporter: [["list"]],
  outputDir: "../target/component-results",
  snapshotPathTemplate: "{testDir}/__baselines__/{arg}{ext}",
  expect: { toHaveScreenshot: { animations: "disabled", caret: "hide", maxDiffPixelRatio: 0 } },
  webServer: {
    command: "npx --no-install vite --config vite.gallery.config.ts",
    url: "http://127.0.0.1:5181/",
    reuseExistingServer: false,
    timeout: 60_000,
  },
  use: { baseURL: "http://127.0.0.1:5181", browserName: "webkit", viewport: { width: 1200, height: 800 }, deviceScaleFactor: 1 },
  projects: [{ name: "webkit", use: { browserName: "webkit" } }],
});
