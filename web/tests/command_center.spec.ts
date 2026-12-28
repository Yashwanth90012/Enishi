import { test, expect } from "@playwright/test";
import { spawn } from "node:child_process";
import { resolve } from "node:path";

test("dynamic command center, graph controls, and live external agent join", async ({
  page: p,
}) => {
  const errors: string[] = [];
  p.on("pageerror", (e) => errors.push(e.message));

  const created = p.waitForResponse(
    (r) => r.url().endsWith("/live") && r.request().method() === "POST",
  );
  await p.goto("/");
  const { session } = await (await created).json();

  await expect(p.getByText("6 registered")).toBeVisible({ timeout: 30000 });
  await expect(p.locator(".legend").getByText("6 online")).toBeVisible({
    timeout: 30000,
  });

  // 1. Dynamic Command Center — Education NL request
  const input = p.getByLabel("Natural-language task");
  await input.fill("Create a personalized learning plan for fictional learner K-17");
  await p.getByRole("button", { name: "Dispatch task" }).click();
  await expect(p.locator(".composerMeta")).toContainText(
    "Routed to education / standard",
  );
  await expect(p.locator(".statsStrip")).toContainText(/1\s*Missions/, {
    timeout: 30000,
  });

  // 2. Dynamic Command Center — Finance NL request
  await input.fill("Reconcile invoice P-02.");
  await p.getByRole("button", { name: "Dispatch task" }).click();
  await expect(p.locator(".composerMeta")).toContainText(
    "Routed to finance / mismatch",
  );
  await expect(p.locator(".statsStrip")).toContainText(/2\s*Missions/, {
    timeout: 30000,
  });

  // 3. Unsupported request rejected honestly
  await input.fill("Send $500 to Bob");
  await p.getByRole("button", { name: "Dispatch task" }).click();
  await expect(p.locator(".composerMeta.rejected")).toContainText(
    "Request rejected:",
  );

  // 4. Graph filter and zoom controls
  for (const label of ["Online", "Attested", "Threats", "Focus mission", "All"]) {
    await p.getByRole("button", { name: label, exact: true }).click();
  }
  await p.getByRole("button", { name: "Zoom in" }).click();
  await p.getByRole("button", { name: "Zoom out" }).click();
  await p.getByRole("button", { name: "Reset view" }).click();

  // 5. Real separate external agent process discovers manifest and enrolls
  const inviteResp = p.waitForResponse(
    (r) =>
      r.url().endsWith(`/live/${session}/control`) &&
      r.request().method() === "POST" &&
      (r.request().postData() || "").includes("open_invite"),
  );
  await p.getByRole("button", { name: "Generate scoped one-time invite" }).click();
  const invite = await (await inviteResp).json();
  expect(typeof invite.ticket).toBe("string");

  const bin = resolve(
    "../target/debug/enishi" + (process.platform === "win32" ? ".exe" : ""),
  );
  const child = spawn(
    bin,
    [
      "join",
      "--url",
      "http://127.0.0.1:18326",
      "--session",
      session,
      "--name",
      "Aurora External",
      "--owner",
      "team-aurora",
      "--capabilities",
      "assessment",
    ],
    {
      env: { ...process.env, ENISHI_INVITE_TICKET: invite.ticket },
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  try {
    await expect(p.getByText("7 registered")).toBeVisible({ timeout: 25000 });
    await expect(p.locator(".legend").getByText("7 online")).toBeVisible({
      timeout: 25000,
    });
    await p.getByRole("button", { name: "Inspect Aurora External" }).first().click();
    const dlg = p.getByRole("dialog");
    await expect(dlg).toContainText("Aurora External");
    await expect(dlg).toContainText("team-aurora");
    await expect(dlg).toContainText("ext-");
    await expect(dlg).toContainText("assessment · Verified");
    await p.getByRole("button", { name: "Close passport" }).click();
  } finally {
    child.kill();
  }

  p.once("dialog", (d) => d.accept());
  await p.getByRole("button", { name: "End session", exact: true }).click();
  await expect(p.getByText("Sandbox session ended")).toBeVisible();
  expect(errors).toEqual([]);
});
