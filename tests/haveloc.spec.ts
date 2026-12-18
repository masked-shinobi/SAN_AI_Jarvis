import { test, expect, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

async function mockPortal(page: Page) {
  await page.addInitScript(() => {
    const calls: { cmd: string; args: any }[] = [];
    const job = {
      company: "Example Labs",
      title: "Software Engineer",
      salary: "12L",
      priority: 3,
      kind: "Full Time",
      stipend: "—",
      deadline: "Tomorrow",
      visit: "—",
      status: "Open For Applications",
      posted: "Today",
    };
    const snapshot = {
      open_ok: true,
      jobs_ok: true,
      notices_ok: true,
      tracker_ok: true,
      open: [job],
      jobs: [job],
      notices: [
        {
          title: "Interview reminder",
          sender: "Placement team",
          category: "Reminder",
          time: "1 hour ago",
          body: "Bring identification. <img src=x>",
        },
      ],
      tracker: [],
      limitations: [],
    };
    let state: any = {
      configured: true,
      confirmed: true,
      enabled: false,
      browser_open: false,
      resume: null,
      error: null,
      report: null,
    };
    Object.assign(window, {
      isTauri: true,
      placementCalls: calls,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          if (cmd === "models") return [];
          if (cmd === "metrics") return [5e9, 16e9, 1];
          if (cmd === "schedule_board")
            return [{ schedules: [], runs: [], paused: false }, false];
          if (cmd === "list_tasks") return [];
          if (cmd === "router_status") return false;
          if (cmd.startsWith("plugin:event|")) return 1;
          if (cmd === "haveloc_status") return structuredClone(state);
          calls.push({ cmd, args });
          if (cmd === "haveloc_check") {
            state.report = {
              checked_at: 123456,
              first_check: false,
              snapshot,
              new_jobs: [job],
              new_notices: snapshot.notices,
              tracker_changes: [],
            };
            return structuredClone(state);
          }
          if (cmd === "haveloc_schedule") {
            state.enabled = args.enabled;
            return;
          }
          if (cmd === "haveloc_resume") {
            state.resume = "resume.pdf";
            return "resume.pdf";
          }
          if (cmd === "haveloc_review") {
            state.browser_open = true;
            return;
          }
          if (cmd === "haveloc_chat")
            return "Example Labs — Software Engineer | 12L";
          throw Error("Unexpected command " + cmd);
        },
      },
    });
  });
  await page.goto("/");
}

test("Placement panel requires a selected resume and explicit review, and schedules only when enabled", async ({
  page,
}) => {
  await mockPortal(page);
  await page.getByLabel("Integrations", { exact: true }).click();
  await page.getByRole("button", { name: "Haveloc", exact: true }).click();
  await expect(page.getByRole("button", { name: "Check now" })).toBeEnabled();
  await page.getByRole("button", { name: "Check now" }).click();
  await expect(
    page.getByText("High priority ·", { exact: false }).first(),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Review application" }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "Choose latest PDF resume" }).click();
  await page.getByRole("button", { name: "Review application" }).click();
  await expect(
    page.getByRole("dialog", { name: "Review Haveloc application" }),
  ).toBeVisible();
  const readCalls = () => page.evaluate(() => (window as any).placementCalls);
  expect((await readCalls()).some((c: any) => c.cmd === "haveloc_review")).toBe(
    false,
  );
  await page.getByRole("button", { name: "Cancel", exact: true }).click();
  await page.getByRole("checkbox", { name: /Check daily/ }).check();
  await page.getByRole("button", { name: "Review application" }).click();
  await page.getByRole("button", { name: "Open job for review" }).click();
  expect(
    (await readCalls()).filter((c: any) => c.cmd === "haveloc_review"),
  ).toEqual([{ cmd: "haveloc_review", args: { index: 0, checkedAt: 123456 } }]);
  expect(
    (await readCalls()).filter((c: any) => c.cmd === "haveloc_schedule"),
  ).toEqual([{ cmd: "haveloc_schedule", args: { enabled: true } }]);
  expect(await page.locator("img[src=x]").count()).toBe(0);
});

test("On-demand Haveloc chat works with no Ollama model and stays private", async ({
  page,
}) => {
  await mockPortal(page);
  await page.getByLabel("AI Assistant", { exact: true }).click();
  await page
    .getByLabel("Message", { exact: true })
    .fill("Check Haveloc for new jobs and notices");
  await page.getByLabel("Message", { exact: true }).press("Enter");
  await expect(
    page.getByText("Example Labs — Software Engineer | 12L", { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByText(/Haveloc · local data · Session only/),
  ).toBeVisible();
  const calls = await page.evaluate(() => (window as any).placementCalls);
  expect(calls.some((c: any) => c.cmd === "haveloc_chat")).toBe(true);
  expect(
    calls.some((c: any) => c.cmd === "chat" || c.cmd === "router_chat"),
  ).toBe(false);
});

test("Captured DOM contracts distinguish real zero jobs from unknown layout", async ({
  page,
}) => {
  const source = readFileSync("crates/core/src/haveloc/scan.rs", "utf8");
  const script = source.match(/const JOB_TABLE: &str = r#"([\s\S]*?)"#;/)![1];
  await page.setContent(
    '<div aria-label="Jobs"><table><thead><tr><th>Title</th><th>Apply Before</th></tr></thead><tbody><tr><td><div class="company-text">Example Labs</div><div class="title-text">Engineer</div></td><td><div>12L</div><div>Full Time</div></td><td>—</td><td>Today</td><td>—</td><td>Open For Applications</td><td>—</td><td>Today</td></tr></tbody></table><button aria-label="Next page" disabled>Next</button></div>',
  );
  const extract = () =>
    page.evaluate((code) => new Function(code)(null), script);
  expect((await extract()).jobs[0]).toMatchObject({
    company: "Example Labs",
    title: "Engineer",
    salary: "12L",
    status: "Open For Applications",
  });
  await page
    .locator("tbody")
    .evaluate(
      (el) => (el.innerHTML = '<tr><td colspan="8">No jobs found</td></tr>'),
    );
  expect((await extract()).jobs).toEqual([]);
  await page
    .locator("tbody")
    .evaluate((el) => (el.innerHTML = "<tr><td>Network error</td></tr>"));
  expect(await extract()).toBeNull();
});
