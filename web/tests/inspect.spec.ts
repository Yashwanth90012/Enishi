import { test, expect } from "@playwright/test";
import { execFileSync } from "node:child_process";
function processes() {
  return execFileSync(
    "tasklist.exe",
    ["/fi", "IMAGENAME eq enishi.exe", "/fo", "csv", "/nh"],
    { encoding: "utf8", windowsHide: true },
  )
    .split("\n")
    .filter((line) => line.toLowerCase().includes('"enishi.exe"')).length;
}
test("autonomous enrollment and cleanup", async ({ page }) => {
  page.on("pageerror", (err) => console.log(err.message));
  const before = process.platform === "win32" ? processes() : undefined;
  await page.goto("/");
  await expect(page.getByText("Enrolled agents")).toBeVisible();
  // All 6 predefined workers self-enroll autonomously without manual ON/OFF switches.
  await expect(page.getByText("6 registered")).toBeVisible({ timeout: 30000 });
  await expect(page.getByRole("switch")).toHaveCount(0);
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({
    path: "test-results/empty.png",
    animations: "disabled",
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.screenshot({
    path: "test-results/small.png",
    animations: "disabled",
  });
  if (before !== undefined) await expect.poll(processes).toBe(before + 6);
  // Refresh preserves enrolled workers; explicit End session reaps them.
  await page.reload();
  await expect(page.getByText("6 registered")).toBeVisible({ timeout: 20000 });
  if (before !== undefined) await expect.poll(processes).toBe(before + 6);
  page.once("dialog", (d) => d.accept());
  await page.getByRole("button", { name: "End session", exact: true }).click();
  await expect(page.getByText("Sandbox session ended")).toBeVisible();
  if (before !== undefined) await expect.poll(processes).toBe(before);
});
