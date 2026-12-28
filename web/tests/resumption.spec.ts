import { test, expect } from "@playwright/test";
import { spawn } from "node:child_process";
import { resolve } from "node:path";

test("session survives refresh with identity, reputation, history, paused state and browser isolation", async ({
  browser,
}) => {
  const ctx1 = await browser.newContext();
  const p1 = await ctx1.newPage();
  const errors: string[] = [];
  p1.on("pageerror", (e) => errors.push(e.message));

  const created1 = p1.waitForResponse(
    (r) => r.url().endsWith("/live") && r.request().method() === "POST",
  );
  await p1.goto("/");
  const s1 = await (await created1).json();
  const shortId1 = s1.session.slice(0, 8);
  await expect(p1.getByText("6 registered")).toBeVisible({ timeout: 30000 });
  await expect(p1.locator(".legend").getByText("6 online")).toBeVisible({
    timeout: 30000,
  });

  // Enroll a real external agent with verified + unverified capabilities
  const inviteResp = p1.waitForResponse(
    (r) =>
      r.url().endsWith(`/live/${s1.session}/control`) &&
      (r.request().postData() || "").includes("open_invite"),
  );
  await p1.getByRole("button", { name: "Generate scoped one-time invite" }).click();
  const invite = await (await inviteResp).json();
  const bin = resolve(
    "../target/debug/enishi" + (process.platform === "win32" ? ".exe" : ""),
  );
  const child = spawn(
    bin,
    [
      "join",
      "--url",
      new URL(p1.url()).origin,
      "--session",
      s1.session,
      "--name",
      "Aurora Resume",
      "--owner",
      "team-aurora",
      "--capabilities",
      "assessment,study.draft-note",
    ],
    {
      env: { ...process.env, ENISHI_INVITE_TICKET: invite.ticket },
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  try {
    await expect(p1.getByText("7 registered")).toBeVisible({ timeout: 25000 });
    await expect(p1.locator(".legend").getByText("7 online")).toBeVisible({
      timeout: 25000,
    });

    // Complete an Education mission so reputation & mission archive populate
    await p1.getByRole("button", { name: "Open live mission" }).click();
    await p1.getByRole("button", { name: "Start mission" }).click();
    await expect(p1.locator(".result h3")).toContainText("completed", {
      timeout: 30000,
    });
    await expect(p1.locator(".statsStrip")).toContainText(/1\s*Missions/);

    // Pause Receiving Agent -> retained as paused (NOT deleted)
    await p1.getByRole("button", { name: "Network", exact: true }).click();
    await p1.getByRole("button", { name: "Inspect Receiving Agent" }).click();
    await p1.getByRole("button", { name: "Pause participation" }).click();
    await expect(p1.getByRole("dialog")).toContainText("PAUSED (retained)");
    await p1.getByRole("button", { name: "Close passport" }).click();

    // Ensure no credentials stored in localStorage/sessionStorage
    const storageCounts = await p1.evaluate(() => ({
      local: localStorage.length,
      session: sessionStorage.length,
    }));
    expect(storageCounts).toEqual({ local: 0, session: 0 });

    // Full browser refresh -> MUST resume same sandbox with all state retained!
    const resumed = p1.waitForResponse(
      (r) => r.url().endsWith("/live/resume") && r.request().method() === "POST",
    );
    await p1.reload();
    const resResp = await resumed;
    expect(resResp.status()).toBe(200);
    const resJson = await resResp.json();
    expect(resJson.session).toBe(s1.session);
    expect(resJson.admin).toBeUndefined();

    await expect(p1.locator(".meta")).toContainText(shortId1);
    await expect(p1.locator(".meta")).toContainText("resumed");
    await expect(p1.getByText("7 registered")).toBeVisible({ timeout: 20000 });
    await expect(p1.locator(".statsStrip")).toContainText(/1\s*Missions/);
    await expect(p1.locator(".roster")).toContainText("paused · retained");

    // Verify external agent profile & attestations persisted
    await p1.getByRole("button", { name: "Inspect Aurora Resume" }).first().click();
    const dlg = p1.getByRole("dialog");
    await expect(dlg).toContainText("team-aurora");
    await expect(dlg).toContainText("ext-");
    await expect(dlg).toContainText("assessment · Verified");
    await expect(dlg).toContainText("study.draft-note · Unverified");
    await p1.getByRole("button", { name: "Close passport" }).click();

    // Verify reputation persisted & Trust Receipts still lists completed mission
    await expect(p1.locator(".roster")).toContainText("60");
    await p1.getByRole("button", { name: "Trust Receipts", exact: true }).click();
    await expect(p1.locator(".record")).toHaveCount(1);

    // Second browser context MUST remain completely isolated!
    const ctx2 = await browser.newContext();
    const p2 = await ctx2.newPage();
    const created2 = p2.waitForResponse(
      (r) => r.url().endsWith("/live") && r.request().method() === "POST",
    );
    await p2.goto("/");
    const s2 = await (await created2).json();
    expect(s2.session).not.toBe(s1.session);
    await expect(p2.getByText("6 registered")).toBeVisible({ timeout: 30000 });
    await expect(p2.locator(".roster")).not.toContainText("Aurora Resume");
    await expect(p2.locator(".statsStrip")).toContainText(/0\s*Missions/);
    p2.once("dialog", (d) => d.accept());
    await p2.getByRole("button", { name: "End session", exact: true }).click();
    await expect(p2.getByText("Sandbox session ended")).toBeVisible();
    await ctx2.close();

    // Explicit End session closes session and clears cookie
    p1.once("dialog", (d) => d.accept());
    await p1.getByRole("button", { name: "End session", exact: true }).click();
    await expect(p1.getByText("Sandbox session ended")).toBeVisible();
    await p1.reload();
    await expect(p1.getByText("6 registered")).toBeVisible({ timeout: 30000 });
    p1.once("dialog", (d) => d.accept());
    await p1.getByRole("button", { name: "End session", exact: true }).click();
    await expect(p1.getByText("Sandbox session ended")).toBeVisible();
    expect(errors).toEqual([]);
  } finally {
    child.kill();
    await ctx1.close();
  }
});
