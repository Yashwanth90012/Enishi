import { test, expect, Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";

const shot = async (p: Page, name: string) => {
  await p.evaluate(() => document.fonts.ready);
  await p.screenshot({
    path: "../docs/screens/" + name + ".png",
    animations: "disabled",
    fullPage: true,
  });
};
const click = async (p: Page, name: string) =>
  p.getByRole("button", { name, exact: true }).click();
async function open(p: Page) {
  const created = p.waitForResponse(
    (r) => r.url().endsWith("/live") && r.request().method() === "POST",
  );
  await p.goto("/");
  await expect(p.getByText("Enrolled agents")).toBeVisible();
  await expect(p.locator(".legend").getByText("6 online")).toBeVisible({
    timeout: 30000,
  });
  await expect(p.getByText("6 registered")).toBeVisible({ timeout: 30000 });
  await expect(p.getByRole("switch")).toHaveCount(0);
  return (await created).json();
}
async function completed(p: Page) {
  await expect(p.getByRole("button", { name: "STOP" })).toBeVisible();
  await expect(p.getByRole("button", { name: "STOP" })).toHaveCount(0);
  await expect(p.locator(".result h3")).toContainText("completed");
}

test("judge journey", async ({ page: p }) => {
  const errors: string[] = [];
  p.on("pageerror", (e) => errors.push(e.message));
  await open(p);
  await click(p, "Reduced motion");
  await expect(
    p.getByRole("button", { name: "Reduced motion" }),
  ).toHaveAttribute("aria-pressed", "true");
  await click(p, "Reduced motion");
  await click(p, "Expand graph");
  await p.keyboard.press("Escape");
  await click(p, "Inspect Learning Coach");
  await expect(p.getByRole("dialog")).toContainText("test-coach");
  await expect(p.getByRole("dialog")).toContainText("education · Verified");
  await expect(
    p.getByRole("dialog").getByText("Verified", { exact: true }),
  ).toHaveCount(2);
  await click(p, "Close passport");
  await click(p, "Open live mission");
  await click(p, "Start mission");
  await completed(p);
  await expect(p.locator(".result")).toContainText("ORBIT-F1");
  await expect(
    p.locator(".discovery").filter({ hasText: "Autonomous discovery" }),
  ).toBeVisible();
  await shot(p, "education");
  await click(p, "finance");
  await click(p, "Start mission");
  await completed(p);
  await expect(p.locator(".result")).toContainText("$200.00");
  await click(p, "Network");
  await shot(p, "network");
  await click(p, "Live Mission");
  await click(p, "Start mission");
  await click(p, "STOP");
  await expect(p.locator(".result")).toContainText("cancelled");
  await click(p, "Attack Arena");
  for (const [label, response] of [
    ["Impostor", "invalid authentication"],
    ["Review Ring", "no verified assignment receipt"],
    ["Rogue Specialist", "evidence failed verification"],
  ]) {
    await p.locator(".attack").filter({ hasText: label }).click();
    await completed(p);
    await expect(
      p.locator(".timeline summary").filter({ hasText: response }).first(),
    ).toBeAttached();
  }
  await expect(
    p.locator(".timeline summary").filter({ hasText: "TrustGuard excluded" }),
  ).toBeAttached();
  await expect(p.locator(".findings")).toContainText("-16.67");
  await p.locator(".attack").filter({ hasText: "Classical key test" }).click();
  await expect(p.locator(".response")).toContainText(
    "Ed25519 passed · ML-DSA-65 failed · Rejected",
  );
  await shot(p, "arena");
  await click(p, "Trust Receipts");
  await click(p, "Verify original");
  await expect(p.getByRole("status")).toHaveText("Original · Verified");
  await click(p, "Tamper with copy");
  await expect(p.getByRole("status")).toHaveText("Modified copy · Rejected");
  await click(p, "Verify original");
  await expect(p.getByRole("status")).toHaveText("Original · Verified");
  const download = p.waitForEvent("download");
  await click(p, "Download JSON");
  const file = await (await download).path();
  const data = JSON.parse(readFileSync(file, "utf8"));
  expect(data.signature.ml_dsa_65.length).toBe(6618);
  expect(data.summary.result.decision).toBe("learning-plan");
  const pin = p.waitForEvent("download");
  await click(p, "Public pin");
  const key = readFileSync(await (await pin).path(), "utf8");
  expect(key.length).toBe(3997);
  execFileSync(
    resolve(
      "../target/debug/enishi" + (process.platform === "win32" ? ".exe" : ""),
    ),
    ["verify", file, "--key", key],
    { windowsHide: true, stdio: "ignore" },
  );
  await p.locator("summary").filter({ hasText: "Hash chain" }).click();
  await shot(p, "receipts");
  await p.locator(".record").last().click();
  await expect(p.locator(".document .result")).toContainText("ORBIT-F1");
  await click(p, "Network");
  p.once("dialog", (d) => d.accept());
  await click(p, "New sandbox");
  await expect(p.locator(".legend").getByText("6 online")).toBeVisible({
    timeout: 30000,
  });
  p.once("dialog", (d) => d.accept());
  await click(p, "End session");
  await expect(p.getByText("Sandbox session ended")).toBeVisible();
  expect(errors).toEqual([]);
});

test("alternative evidence and abstention", async ({ page: p }) => {
  await open(p);
  await click(p, "Live Mission");
  await p.getByText("Approved curriculum").click();
  await expect(
    p
      .locator("details")
      .getByText(/ORBIT-F1/)
      .first(),
  ).toBeVisible();
  for (const [domain, fixture, response] of [
    ["education", "missing", "missing answer"],
    ["education", "conflict", "conflicting answers"],
    ["finance", "matching", "$0.00"],
    ["finance", "missing", "missing-evidence"],
  ]) {
    await click(p, domain);
    await p.getByLabel("Fixture").selectOption(fixture);
    await click(p, "Start mission");
    await completed(p);
    await expect(p.locator(".result")).toContainText(response);
  }
  p.once("dialog", (d) => d.accept());
  await click(p, "End session");
  await expect(p.getByText("Sandbox session ended")).toBeVisible();
});

test("mobile, isolation, cleanup and safe halt", async ({
  page: p,
  request,
}) => {
  await p.setViewportSize({ width: 390, height: 844 });
  await p.emulateMedia({ reducedMotion: "reduce" });
  const a = await open(p);
  const b = await (
    await request.post("/live", { data: { browser: true } })
  ).json();
  const op = async (session: string, admin: string, data: object) =>
    request.post("/live/" + session + "/control", {
      headers: { Authorization: "Bearer " + admin },
      data,
    });
  expect(
    (await op(a.session, b.admin, { op: "launch", role: "coach" })).status(),
  ).toBe(403);
  expect(
    (
      await op(a.session, a.admin, { op: "launch", role: "arbitrary" })
    ).status(),
  ).toBe(403);
  expect(
    (
      await op(a.session, a.admin, { op: "launch", role: "coach", url: "x" })
    ).status(),
  ).toBe(403);
  await op(b.session, b.admin, { op: "close" });
  await click(p, "Live Mission");
  await click(p, "Start mission");
  await completed(p);
  await click(p, "Network");
  await p.evaluate(() => scrollTo(0, 0));
  await shot(p, "mobile");
  await click(p, "Inspect Learning Coach");
  await expect(p.getByRole("dialog")).toBeVisible();
  await shot(p, "passport");
  await p.keyboard.press("Escape");
  await click(p, "Attack Arena");
  await p.getByRole("checkbox").uncheck();
  await p.locator(".attack").filter({ hasText: "Rogue Specialist" }).click();
  await expect(p.locator(".result")).toContainText("no eligible partner");
  expect(
    await p.evaluate(() => document.documentElement.scrollWidth),
  ).toBeLessThanOrEqual(390);
  // Navigating away/refreshing keeps session alive until explicit End session or idle expiry.
  await p.reload();
  await expect(p.getByText("7 registered")).toBeVisible({ timeout: 20000 });
  await expect(p.locator(".meta")).toContainText("resumed");
  await expect(p.locator(".roster")).toContainText("paused · retained");
  expect((await op(a.session, a.admin, { op: "status" })).status()).toBe(200);
  p.once("dialog", (d) => d.accept());
  await p.getByRole("button", { name: "End session", exact: true }).click();
  await expect(p.getByText("Sandbox session ended")).toBeVisible();
  await expect
    .poll(async () => (await op(a.session, a.admin, { op: "status" })).status())
    .toBe(403);
});
