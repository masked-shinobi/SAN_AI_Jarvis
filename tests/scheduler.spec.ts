import { test, expect, type Page } from "@playwright/test";

async function desktop(page: Page, mode = "offline") {
  await page.addInitScript((mode) => {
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
          if (cmd === "models") return mode === "online" ? ["gemma3:1b"] : [];
          if (cmd === "open_briefing") {
            const { id, sources } = args;
            if (id !== null) {
              const run = state.runs.find((r) => r.id === id);
              if (!run || run.outcome !== "pending") throw "Stale run";
              run.outcome = "approved";
              run.briefing = "ready";
            }
            Object.assign(window, { opened: args });
            return {
              date: "2030-05-04",
              total: 1,
              tasks: ["Review report"],
              mail:
                sources.mail === "off" || mode === "partial"
                  ? []
                  : [
                      {
                        subject: "<img src=x> Interview details",
                        sender: "Private sender",
                      },
                    ],
              events: sources.calendar
                ? [
                    {
                      title: "Design review",
                      start: "2030-05-04",
                      allDay: true,
                    },
                  ]
                : [],
              mailError: mode === "partial" ? "Gmail unavailable." : null,
              calendarError: null,
            };
          }
          if (cmd === "chat") {
            Object.assign(window, { planInput: args.messages });
            args.reply.onmessage("Prepare for the design review.");
            return;
          }
          if (cmd === "metrics") return [4e9, 16e9, 12];
          if (cmd === "add_task") {
            items.push({
              id: items.length + 1,
              title: args.title,
              done: false,
            });
            return;
          }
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
  }, mode);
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

test("Briefing on demand defaults to local only and works without a model", async ({
  page,
}) => {
  await desktop(page);
  await page.keyboard.press("Control+k");
  await page.getByLabel("Search commands").fill("Daily briefing");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Open now", exact: true }).click();
  await expect(page.getByText("Review report")).toBeVisible();
  await expect(page.getByText("Prioritize locally")).toBeDisabled();
  expect(await page.evaluate(() => (window as any).opened)).toEqual({
    id: null,
    sources: { calendar: false, mail: "off" },
  });
  await page.getByText("Clear briefing").click();
  await expect(page.getByText("Review report")).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).calls)).not.toContain(
    "chat",
  );
});

test("Launch briefing needs one approval and a separate local planning request", async ({
  page,
}) => {
  await desktop(page, "online");
  await page
    .getByLabel("Message", { exact: true })
    .fill("Separate conversation");
  await page
    .getByRole("button", { name: "Daily briefing", exact: true })
    .click();
  await page.getByLabel("Gmail", { exact: true }).selectOption("hiring");
  await page.getByLabel("Today's Google Calendar").check();
  await page.getByText("On app launch").click();
  await page.getByText("Schedule briefing").click();
  await expect(page.locator(".approval-queue")).toContainText(
    "interview, assessment",
  );
  await expect(page.getByLabel("Ask before")).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).calls)).not.toContain(
    "open_briefing",
  );
  const open = page.getByText("Approve & open");
  await page.getByText("Pause all", { exact: true }).click();
  await expect(open).toBeDisabled();
  await page.getByText("Resume all").click();
  await open.click();
  await expect(page.locator(".approval-queue")).toHaveCount(0);
  await expect(page.locator(".brief-result")).toContainText(
    "Interview details",
  );
  await expect(page.locator("img[src=x]")).toHaveCount(0);
  await expect(page.locator(".brief-result")).toContainText("All day");
  expect(await page.evaluate(() => (window as any).opened)).toEqual({
    id: 1,
    sources: { mail: "hiring", calendar: true },
  });
  expect(await page.evaluate(() => (window as any).calls)).not.toContain(
    "chat",
  );
  await page.getByText("Prioritize locally").click();
  await expect(page.getByText("Prepare for the design review.")).toBeVisible();
  const plan = await page.evaluate(() => (window as any).planInput);
  expect(plan).toHaveLength(1);
  expect(plan[0].content).toContain("Review report");
  expect(plan[0].content).not.toContain("Private sender");
  expect(plan[0].content).not.toContain("Separate conversation");
  await page.getByText("Draft task").last().click();
  await expect(page.getByLabel("Task title")).toHaveValue(/Interview details/);
  await page.keyboard.press("Escape");
  await expect(page.getByLabel("Message", { exact: true })).toHaveValue(
    "Separate conversation",
  );
  await page.getByText("Run history").click();
  await expect(page.locator(".run-list")).toContainText("Briefing ready");
  await expect(page.locator("main")).not.toContainText("Interview details");
  expect(await page.evaluate(() => (window as any).calls)).not.toContain(
    "add_task",
  );
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    "Interview details",
  );
});
test("Partial briefing shows working sources, fits narrow windows and clears on navigation", async ({
  page,
}) => {
  await desktop(page, "partial");
  await page
    .getByRole("button", { name: "Daily briefing", exact: true })
    .click();
  await page.getByLabel("Gmail", { exact: true }).selectOption("unread");
  await page.getByLabel("Today's Google Calendar").check();
  await page.getByText("Allow one read & open now").click();
  await expect(page.getByRole("alert")).toContainText("Gmail unavailable");
  await expect(page.getByText("Design review")).toBeVisible();
  for (const [width, height] of [
    [1366, 768],
    [760, 520],
  ]) {
    await page.setViewportSize({ width, height });
    expect(
      await page.evaluate(() =>
        Array.from(
          document.querySelectorAll(
            "main,.brief-result,.brief-columns,.schedule-form,.brief-sources",
          ),
        )
          .filter((e) => e.scrollWidth > e.clientWidth + 1)
          .map((e) => e.className),
      ),
    ).toEqual([]);
  }
  await page.getByText("Draft task").click();
  await page.getByRole("button", { name: "Save task" }).click();
  await page.getByLabel("Tasks", { exact: true }).click();
  await expect(
    page.getByRole("checkbox", { name: "Follow up on Design review" }),
  ).toBeVisible();
  await page.getByLabel("Automation Studio", { exact: true }).click();
  await expect(page.locator(".brief-result")).toHaveCount(0);
});
