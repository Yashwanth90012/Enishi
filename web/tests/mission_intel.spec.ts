import { test, expect } from "@playwright/test";

test("team composer, baseline comparison, and verified trust replay", async ({
  page: p,
}) => {
  const errors: string[] = [];
  p.on("pageerror", (e) => errors.push(e.message));

  await p.goto("/");
  await expect(p.getByText("6 registered")).toBeVisible({ timeout: 30000 });
  await expect(p.locator(".legend").getByText("6 online")).toBeVisible({
    timeout: 30000,
  });

  // Live Mission -> preview team & synthetic benchmark vs global baseline
  await p.getByRole("button", { name: "Open live mission" }).click();
  await p.getByRole("button", { name: "Preview team & benchmark" }).click();
  await expect(p.locator(".benchBox")).toContainText(
    "Explicitly labeled synthetic benchmark",
  );
  await expect(p.locator(".benchBox")).toContainText(
    "assessment=specialist-b,curriculum=curriculum-c".replace(
      "curriculum-c",
      "generalist-a",
    ),
  );

  // Run genuine Education mission and verify Team Composer shows dependency graph + selected team
  await p.getByRole("button", { name: "Start mission" }).click();
  await expect(p.locator(".result h3")).toContainText("completed", {
    timeout: 30000,
  });
  await expect(p.locator(".teamPanel")).toContainText("Selected team");
  await expect(p.locator(".depGraph")).toContainText("assessment");
  await expect(p.locator(".depGraph")).toContainText("curriculum");
  await p.evaluate(() => document.fonts.ready);
  await p.screenshot({
    path: "../docs/screens/team_composer.png",
    animations: "disabled",
    fullPage: true,
  });

  // Trust Receipts -> verify & launch Trust Replay flight recorder
  await p.getByRole("button", { name: "Trust Receipts" }).click();
  await p.getByRole("button", { name: "Trust Replay" }).click();
  await expect(p.locator(".replayActive")).toContainText("Verified ·", {
    timeout: 15000,
  });
  await expect(p.locator(".replayActive")).toContainText("1 / ");
  await p.getByRole("button", { name: "Next event" }).click();
  await expect(p.locator(".replayActive")).toContainText("2 / ");
  await p.getByRole("button", { name: "Jump to end" }).click();
  await p.evaluate(() => document.fonts.ready);
  await p.screenshot({
    path: "../docs/screens/replay.png",
    animations: "disabled",
    fullPage: true,
  });

  // Tamper test locks replay cleanly
  await p.locator(".replayImport summary").click();
  const raw = await p.getByLabel("Receipt JSON for replay").inputValue();
  await p
    .getByLabel("Receipt JSON for replay")
    .fill(raw.replace("learning-plan", "altered-plan"));
  await p.getByRole("button", { name: "Verify & load replay" }).click();
  await expect(p.locator(".replayLock")).toContainText("Replay locked:");

  p.once("dialog", (d) => d.accept());
  await p.getByRole("button", { name: "End session", exact: true }).click();
  await expect(p.getByText("Sandbox session ended")).toBeVisible();
  expect(errors).toEqual([]);
});
