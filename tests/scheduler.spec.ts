import { test, expect, type Page } from "@playwright/test";

async function desktop(page: Page) {
  await page.addInitScript(() => {
    const state = { paused: false, schedules: [] as any[], runs: [] as any[] };
    const items: any[] = [];
    let startup = false;
    const calls: string[] = [];
    Object.assign(window, {
      isTauri: true,
      calls,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          calls.push(cmd);
          if (cmd === "models") return [];
          if (cmd === "metrics") return [4e9, 16e9, 12];
          if (cmd === "list_tasks") return [...items];
          if (cmd === "plugin:event|listen") return 1;
          if (cmd === "schedule_board") return [structuredClone(state), false];
          if (cmd === "startup") {
            if (args.enabled !== null) startup = args.enabled;
            return startup;
          }
          if (cmd === "hide_to_tray") return;
          if (cmd === "add_schedule") {
            const id = state.schedules.length + 1;
            state.schedules.push({
              ...args.input,
              enabled: true,
              id,
              next: args.input.first || "2030-05-04 00:00",
            });
            if (args.input.approval)
              state.runs.push({
                schedule: id,
                id,
                due: "2030-05-04 10:00",
                updated: "2030-05-04 10:10",
                late: true,
                omitted: 2,
                outcome: "pending",
              });
            return;
          }
          if (cmd === "pause_all") {
            state.paused = args.paused;
            return;
          }
          if (cmd === "change_schedule") {
            if (args.action === "remove")
              state.schedules = state.schedules.filter((s) => s.id !== args.id);
            else
              state.schedules.find((s) => s.id === args.id).enabled =
                args.action === "resume";
            return;
          }
          if (cmd === "decide_run") {
            state.runs.find((r) => r.id === args.id).outcome = args.approve
              ? "approved"
              : "rejected";
            if (args.approve)
              items.push({
                id: 1,
                title: state.schedules[0].title,
                done: false,
              });
            return;
          }
          throw Error(cmd);
        },
      },
    });
  });
  await page.goto("/");
  await page
    .getByRole("button", { name: "Automation Studio", exact: true })
    .click();
}
test("Approval queue respects pauses and refreshes Tasks and redacted logs", async ({
  page,
}) => {
  await desktop(page);
  await page.getByLabel("Task title").fill("Private scheduled item");
  await expect(page.getByLabel("Ask before")).toBeChecked();
  await page.getByText("Save schedule", { exact: true }).click();
  const approve = page.getByRole("button", { name: "Approve", exact: true });
  await expect(approve).toBeEnabled();
  await page.getByText("Pause all", { exact: true }).click();
  await expect(approve).toBeDisabled();
  await page.getByText("Resume all", { exact: true }).click();
  await page.getByText("Pause", { exact: true }).click();
  await expect(approve).toBeDisabled();
  await page.getByText("Resume", { exact: true }).click();
  await approve.click();
  await expect(page.locator(".approval-queue")).toHaveCount(0);
  await page.getByText("Run history", { exact: true }).click();
  await expect(page.locator(".run-list")).toContainText("Approved");
  await expect(page.locator(".run-list")).toContainText(
    "2 older occurrences skipped",
  );
  await expect(page.locator("main")).not.toContainText(
    "Private scheduled item",
  );
  await page.getByLabel("Tasks", { exact: true }).click();
  await expect(
    page.getByRole("checkbox", { name: "Private scheduled item" }),
  ).toBeVisible();
});
test("Automatic launch schedule, removal confirmation and sign-in opt-in", async ({
  page,
}) => {
  await desktop(page);
  await page.getByLabel("Task title").fill("Review my plan");
  await page.getByText("On app launch", { exact: true }).click();
  await expect(page.getByLabel("First run")).toHaveCount(0);
  await page.getByLabel("Ask before").uncheck();
  await page.getByText("Allow automatic tasks").click();
  await expect(page.locator(".schedules")).toContainText("Automatic");
  await page.getByText("Remove", { exact: true }).click();
  await page.getByText("Cancel", { exact: true }).click();
  await expect(page.locator(".schedules article")).toHaveCount(1);
  await page.getByText("Remove", { exact: true }).click();
  await page.getByText("Confirm removal").click();
  await expect(page.locator(".schedules article")).toHaveCount(0);
  await page.getByText("Send to tray", { exact: true }).click();
  await page.getByText("Startup settings", { exact: true }).click();
  const checkbox = page.getByLabel("Start SAN AI in the tray");
  await expect(checkbox).not.toBeChecked();
  await checkbox.check();
  await expect(checkbox).toBeChecked();
  await checkbox.uncheck();
  const calls = await page.evaluate(() => (window as any).calls);
  expect(calls).toContain("hide_to_tray");
  expect(calls).not.toContain("chat");
});
test("Studio fits the supported viewport sizes with the composer visible", async ({
  page,
}) => {
  await desktop(page);
  await page.getByText("Once", { exact: true }).click();
  await page.getByLabel("Missed runs").selectOption("skip");
  await page.getByLabel("Task title").fill("x".repeat(240));
  await page.getByText("Save schedule", { exact: true }).click();
  await expect(page.locator(".schedules")).toContainText("Skip missed");
  for (const [width, height] of [
    [1366, 768],
    [1024, 640],
    [760, 520],
  ]) {
    await page.setViewportSize({ width, height });
    await page.getByText("Remove", { exact: true }).scrollIntoViewIfNeeded();
    expect(
      await page.evaluate(() =>
        Array.from(
          document.querySelectorAll(
            "main,.page,.schedule-form,.schedules,.approval-queue,.studio-grid",
          ),
        )
          .filter((el) => el.scrollWidth > el.clientWidth + 1)
          .map((el) => el.className),
      ),
    ).toEqual([]);
    await expect(page.locator(".composer")).toBeInViewport();
  }
});
