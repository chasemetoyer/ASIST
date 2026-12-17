// U1-A2, in part (docs/U1-2-COMPONENTS.md): dialogs trap focus and return it; tabs move with the
// arrow keys, open with Enter, and close with Delete; axe.
import { test, expect } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

for (const theme of THEMES) {
  test(`the dialog traps focus, closes on Esc, and returns focus to its opener (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "dialog", theme);
    // Opened from the keyboard: WebKit doesn't focus a button on a click, so a mouse has no opener
    // for focus to return to.
    const opener = root.getByRole("button", { name: "Open the dialog" });
    await opener.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Choose harness and model" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Search" })).toBeFocused();
    // Forward past the last control comes back to the first, and backward past the first to the last.
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Claude Code" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("textbox", { name: "Search" })).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(dialog.getByRole("button", { name: "Claude Code" })).toBeFocused();
    expect(await serious(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(root.locator("[data-dialog-state]")).toHaveText("closed");
    await expect(opener).toBeFocused();
  });

  test(`tabs: one tab stop, arrows move without opening, Enter opens, Home and End, Delete closes (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "tabs", theme);
    const list = root.getByRole("tablist", { name: "Panes" });
    const files = list.getByRole("tab", { name: "Files" });
    await expect(files).toHaveAttribute("aria-selected", "true");
    await expect(list.getByRole("tab", { name: "Experiments" })).toHaveAttribute("tabindex", "-1");
    // The panel is labelled by its tab.
    const panel = root.getByRole("tabpanel", { name: "Files" });
    await expect(panel).toHaveText("The files pane");
    await files.focus();
    await page.keyboard.press("ArrowRight");
    await expect(list.getByRole("tab", { name: "Experiments" })).toBeFocused();
    await expect(files).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Enter");
    await expect(list.getByRole("tab", { name: "Experiments" })).toHaveAttribute("aria-selected", "true");
    await expect(root.getByRole("tabpanel", { name: "Experiments" })).toHaveText("The experiments pane");
    await page.keyboard.press("End");
    await expect(list.getByRole("tab", { name: "Terminal" })).toBeFocused();
    await page.keyboard.press("Home");
    await expect(files).toBeFocused();
    await page.keyboard.press("ArrowLeft");
    await expect(list.getByRole("tab", { name: "Terminal" })).toBeFocused();
    await page.keyboard.press("Delete");
    await expect(list.getByRole("tab")).toHaveCount(2);
    await expect(root.locator("[data-close-tab]").first()).toHaveAttribute("tabindex", "-1");
    await expect(root.locator("[data-close-tab]").first()).toHaveAttribute("title", "Close tab (⌘ W)");
    await expect(list.getByRole("tab", { name: "Files" })).toHaveAttribute("aria-keyshortcuts", "Delete");
    expect(await serious(page)).toEqual([]);
  });
}
