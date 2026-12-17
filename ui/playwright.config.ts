// I1.0: rendering, interaction and accessibility tests in WebKit, the engine of the app's
// window (docs/I1-PLAN.md § I1.0). Each run starts a throwaway MROS (the debug binary, a
// temporary data folder, secrets in a file there, its own port) and never touches your store.
import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./e2e",
  testMatch: /.*\.spec\.ts/,
  timeout: 30_000,
  workers: 1,
  reporter: [["list"]],
  globalSetup: "./e2e/global-setup.ts",
  globalTeardown: "./e2e/global-teardown.ts",
  outputDir: "../target/e2e-results",
  projects: [{ name: "webkit", use: { browserName: "webkit", viewport: { width: 1280, height: 800 } } }],
});
