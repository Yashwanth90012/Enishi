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
test("empty network", async ({ page }) => {
  page.on("pageerror", (err) => console.log(err.message));
  await page.goto("/");
  await expect(page.getByText("Agent controls")).toBeVisible();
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
  const before = process.platform === "win32" ? processes() : undefined;
  const coach = page.getByRole("switch", { name: "Learning Coach" });
  await coach.click();
  await expect(coach).toHaveAttribute("aria-checked", "true");
  if (before !== undefined) await expect.poll(processes).toBe(before + 1);
  await page.goto("about:blank");
  if (before !== undefined) await expect.poll(processes).toBe(before);
});
