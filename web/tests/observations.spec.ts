import { test, expect } from "@playwright/test";
import { spawn } from "node:child_process";
import { resolve } from "node:path";
import { randomUUID } from "node:crypto";

test("unseen claim, recruitment, variable teams, observed outputs and live attacks", async ({
  page: p,
  request,
}) => {
  const errors: string[] = [];
  p.on("pageerror", (e) => errors.push(e.message));
  const created = p.waitForResponse((r) => r.url().endsWith("/live"));
  await p.goto("/");
  const { session, admin } = await (await created).json();
  const control = async (data: object) => {
    const r = await request.post("/live/" + session + "/control", {
      headers: { Authorization: "Bearer " + admin },
      data,
    });
    expect(r.status()).toBe(200);
    return r.json();
  };
  const click = (name: string) =>
    p.getByRole("button", { name, exact: true }).click();
  const task = async (prompt: string, input: number[]) => {
    await p.getByLabel("Natural-language task").fill(prompt);
    await p.getByLabel("Fictional input evidence").fill(JSON.stringify(input));
    await click("Dispatch task");
  };
  await expect(p.locator(".legend")).toContainText("6 online", {
    timeout: 30000,
  });
  await click("Inspect Receiving Agent");
  await click("Pause participation");
  await expect(p.getByText("Resume participation")).toBeVisible();
  await click("Close passport");
  await task("Count distinct readings", [6, 4, 6, 1]);
  await expect(
    p.getByText("WAITING_FOR_CAPABILITY", { exact: true }),
  ).toBeVisible();
  const inv = await control({ op: "open_invite" });
  const unknown = "tides." + randomUUID().slice(0, 8);
  const child = spawn(
    resolve(
      "../target/debug/enishi" + (process.platform === "win32" ? ".exe" : ""),
    ),
    [
      "join",
      "--url",
      new URL(p.url()).origin,
      "--session",
      session,
      "--name",
      "Tidal Census",
      "--owner",
      "test-estuary",
      "--description",
      "Fictional buoy observations",
      "--tools",
      "buoy.counter",
      "--capabilities",
      unknown + ",numbers.count",
      "--permissions",
      "read:numbers.count,read:" + unknown,
      "--manifests",
      JSON.stringify([
        { name: unknown, description: "Fictional coastal patterns" },
      ]),
    ],
    {
      stdio: ["pipe", "ignore", "ignore"],
      windowsHide: true,
      env: { SystemRoot: process.env.SystemRoot },
    },
  );
  child.stdin.end(inv.ticket + "\n");
  try {
    await expect(p.locator(".composer .result")).toContainText(
      "numbers.count · 3",
      { timeout: 24000 },
    );
    await expect(p.locator(".composerMeta")).toContainText("Tidal Census");
    const first = (await control({ op: "status" })).current;
    expect(
      (await control({ op: "verify", run: first.id, tamper: false })).verified,
    ).toBe(true);
    expect(
      (await control({ op: "verify", run: first.id, tamper: true })).verified,
    ).toBe(false);
    await p
      .locator(".plot")
      .screenshot({
        path: "../docs/screens/open-agent.png",
        animations: "disabled",
      });
    await click("Inspect Tidal Census");
    const dialog = p.getByRole("dialog");
    await expect(dialog).toContainText(unknown + " · Unverified");
    await expect(dialog).toContainText("numbers.count · Verified");
    await expect(dialog).toContainText("Fictional coastal patterns");
    await dialog.screenshot({
      path: "../docs/screens/claim.png",
      animations: "disabled",
    });
    await click("Close passport");
    const snapshot = await control({ op: "status" });
    const ext = Object.keys(snapshot.agents).find((k) => k.startsWith("ext-"))!;
    expect(snapshot.agents[ext].profile.permissions).toEqual([
      "read:numbers.count",
    ]);
    await task("Count distinct readings", [7, 7, 7]);
    await expect(p.locator(".composer .result")).toContainText(
      "numbers.count · 1",
    );
    await task("Count readings", [7, 7, 7, 7]);
    await expect(p.locator(".composer .result")).toContainText(
      "numbers.count · 4",
    );
    const before = await control({ op: "status" });
    await task("Predict tomorrow's tides", [7, 7, 7]);
    await expect(p.locator(".composer .result")).toContainText("Human review");
    const after = await control({ op: "status" });
    expect(after.agents[ext].reputation).toEqual(before.agents[ext].reputation);
    await click("Attack Arena");
    await expect(p.getByLabel("Attack target")).toHaveValue("observations");
    for (const label of ["Impostor", "Review Ring", "Rogue Specialist"]) {
      await p.locator(".attack").filter({ hasText: label }).click();
      await expect(p.getByRole("button", { name: "STOP" })).toBeVisible();
      await expect(p.locator(".arena .result")).toContainText(
        "numbers.count · 4",
      );
      await expect(p.locator(".findingRow").first()).toContainText(
        label === "Rogue Specialist" ? "evidence failed verification" : ext,
      );
      const current = (await control({ op: "status" })).current;
      expect(
        (await control({ op: "verify", run: current.id, tamper: false }))
          .verified,
      ).toBe(true);
    }
    await expect(p.locator(".recoveryNote")).toContainText("Tidal Census");
    expect(errors).toEqual([]);
  } finally {
    child.kill();
    await request
      .post("/live/" + session + "/control", {
        headers: { Authorization: "Bearer " + admin },
        data: { op: "close" },
      })
      .catch(() => {});
  }
});
