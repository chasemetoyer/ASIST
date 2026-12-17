// U1.0: reference screenshots of today's pages, in both themes, in WebKit (the engine of the app's
// window), on the same throwaway MROS as the WebKit tests (synthetic fixtures only; never your
// store). Reference images for U1, not U1.2's regression baselines. Run (after `cargo build` and
// `npm run build`):
//   MROS_REFERENCE_DIR=../docs/u1-reference npx playwright test -c playwright.reference.config.ts
import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./reference",
  testMatch: /.*\.spec\.ts/,
  timeout: 240_000,
  workers: 1,
  reporter: [["list"]],
  globalSetup: "./e2e/global-setup.ts",
  globalTeardown: "./e2e/global-teardown.ts",
  outputDir: "../target/reference-results",
  projects: [{ name: "webkit", use: { browserName: "webkit", viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 } }],
});
