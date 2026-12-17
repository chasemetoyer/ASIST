// U1-C1 and U1-C2 (docs/U1-2-COMPONENTS.md): the chips keep their channels, and the approval card
// keeps the integrity wording and is off without you at the window; axe on every story, both themes.
import { test, expect } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

const WHY = "This needs you at the MROS window: approving, denying, pausing or cancelling spends money or changes what runs, so the window's presence secret must be here. Open MROS from the app.";
const SEVEN = ["running", "waiting", "blocked", "failed", "done", "cancelled", "queued"];

for (const theme of THEMES) {
  test(`U1-C1: each state chip has its own glyph and its word, and takes only status tokens (${theme})`, async ({ page }) => {
    const root = await story(page, "state-chips", theme);
    const glyphs: string[] = [];
    for (const s of SEVEN) {
      const chip = root.locator(`[data-state="${s}"]`).first();
      const glyph = (await chip.getAttribute("data-glyph"))!;
      glyphs.push(glyph);
      await expect(chip).toContainText(s[0].toUpperCase() + s.slice(1));
      const styles = await chip.evaluate((el) => [el, ...el.querySelectorAll("*")].map((n) => n.getAttribute("style") ?? "").join(" "));
      expect(styles, `${s}'s chip`).toMatch(/var\(--status-/);
      expect(styles, `${s}'s chip`).not.toMatch(/--outcome-|--human-action|--data-/);
    }
    expect(new Set(glyphs).size, `glyphs: ${glyphs.join(", ")}`).toBe(7);
    // A word Design A has no state for stands alone: no glyph, no hue.
    for (const s of ["paused", "interrupted"]) await expect(root.locator(`[data-state="${s}"]`).first()).toHaveAttribute("data-glyph", "none");
    // Beside a word the caller shows, the glyph is decorative, and a glyphless word leaves a spacer.
    const bare = root.locator('[data-state="running"]').nth(1);
    await expect(bare.locator("svg")).toHaveAttribute("aria-hidden", "true");
    await expect(bare).not.toContainText("Running");
    await expect(root.locator('[data-state="paused"]').nth(1)).toHaveText("");
    expect(await serious(page)).toEqual([]);
  });

  test(`U1-C1: an outcome tag takes only outcome tokens; pre-registered carries a lock (${theme})`, async ({ page }) => {
    const root = await story(page, "outcome-tags", theme);
    for (const o of ["pre-registered", "supported", "refuted", "inconclusive", "exploratory"]) {
      const tag = root.locator(`[data-outcome="${o}"]`);
      const style = (await tag.getAttribute("style")) ?? "";
      expect(style).toMatch(new RegExp(`var\\(--outcome-${o}\\)`));
      expect(style).not.toMatch(/--status-|--human-action/);
    }
    await expect(root.locator('[data-outcome="pre-registered"] svg')).toHaveCount(1);
    await expect(root.locator('[data-outcome="unknown"]')).toHaveText("something-else");
    expect(await serious(page)).toEqual([]);
  });

  test(`U1-C1: a statement's facts use only the text colors, and a judgment is a balance, never a seal (${theme})`, async ({ page }) => {
    const root = await story(page, "facts-line", theme);
    const styles = await root.locator("[data-facts-line]").evaluateAll((els) => els.flatMap((el) => [el, ...el.querySelectorAll("*")].map((n) => n.getAttribute("style") ?? "")).join(" "));
    expect(styles).not.toMatch(/--status-|--outcome-|--human-action|--data-/);
    const first = root.locator("[data-facts-line]").first();
    await expect(first.locator('[data-fact="judgment"] [data-mark="balance"]')).toHaveCount(1);
    await expect(first.locator('[data-fact="judgment"] [data-mark="seal"]')).toHaveCount(0);
    await expect(first.locator('[data-fact="check"] [data-mark="seal"]')).toHaveCount(1);
    await expect(root.locator('[data-fact="check"] [data-mark="broken-seal"]')).toHaveCount(1);
    await expect(first).toContainText("A model's judgment, not MROS's verification");
    expect(await serious(page)).toEqual([]);
  });

  test(`U1-C1: the evidence chip keeps standing, check, judgment and review apart (${theme})`, async ({ page }) => {
    const root = await story(page, "evidence-chip", theme);
    const chip = root.locator('[data-evidence-chip="rr_1a2b3c4d"]');
    await expect(chip).toContainText("Supports");
    await expect(chip.getByRole("img", { name: "MROS check passed" })).toBeVisible();
    await expect(chip).toContainText("supports");
    await expect(chip).toContainText("accepted");
    expect(await serious(page)).toEqual([]);
  });

  test(`U1-C2: without you at the window, Approve is off and says why, word for word (${theme})`, async ({ page }) => {
    const root = await story(page, "approval-card-absent", theme);
    const approve = root.getByRole("button", { name: /Approve/ });
    await expect(approve).toBeDisabled();
    const id = await approve.getAttribute("aria-describedby");
    expect(id).toBeTruthy();
    await expect(page.locator(`[id="${id}"]`)).toHaveText(WHY);
    await expect(root.locator("[data-ceiling]")).toContainText("ceiling $0.25");
    await expect(root.locator("[data-ceiling]")).toContainText(/expires in \d+ h/);
    // This page's Decline isn't gated today, and the card keeps it so.
    await expect(root.getByRole("button", { name: /Deny/ })).toBeEnabled();
    expect(await serious(page)).toEqual([]);
  });

  test(`U1-C2: with you at the window, Approve acts (${theme})`, async ({ page }) => {
    const root = await story(page, "approval-card-present", theme);
    await expect(root.getByRole("button", { name: /Approve/ })).toBeEnabled();
    await expect(root.locator("[data-why-presence]")).toHaveCount(0);
    expect(await serious(page)).toEqual([]);
  });

  test(`U1-C2: compact cards share the page's explanation; where Decline is gated, it is off too (${theme})`, async ({ page }) => {
    const root = await story(page, "approval-card-compact", theme);
    for (const id of ["ap_one", "ap_two"]) {
      const row = root.locator(`[data-pending="${id}"]`);
      await expect(row.getByRole("button", { name: "Approve" })).toBeDisabled();
      await expect(row.getByRole("button", { name: "Deny" })).toBeDisabled();
      await expect(row.getByRole("button", { name: "Approve" })).toHaveAttribute("aria-describedby", "story-why");
    }
    await expect(root.locator('[data-pending="ap_two"]')).toContainText("(at most $5.00)");
    expect(await serious(page)).toEqual([]);
  });

  test(`a decided card shows what was spent and its own actions, and no Approve (${theme})`, async ({ page }) => {
    const root = await story(page, "approval-card-decided", theme);
    const used = root.locator('[data-approval="ap_used"]');
    await expect(used).toContainText("Expected");
    await expect(used).toContainText("spent $0.04");
    await expect(used.getByRole("button", { name: /Approve/ })).toHaveCount(0);
    await expect(used.getByRole("button", { name: "Stop spending" })).toBeVisible();
    expect(await serious(page)).toEqual([]);
  });
}
