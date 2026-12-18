import { test, expect, type Page } from "@playwright/test";

async function openGoogle(page: Page, mode = "normal") {
  await page.addInitScript((mode) => {
    const reads: string[] = [];
    let access = null;
    let cancel: () => void = () => {};
    Object.assign(window, {
      isTauri: true,
      reads,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          if (cmd === "models") return mode === "offline" ? [] : ["gemma3:1b"];
          if (cmd === "metrics") return [5e9, 16e9, 5];
          if (cmd === "schedule_board")
            return [{ schedules: [], runs: [], paused: false }, false];
          if (cmd === "plugin:event|listen") return 1;
          if (cmd === "list_tasks") return [];
          if (cmd === "google_status") return access;
          if (cmd === "google_connect") {
            if (mode === "cancel")
              return new Promise((resolve) => {
                cancel = () => resolve(null);
              });
            if (mode === "denied") throw "Sign-in denied.";
            access = args.access;
            return access;
          }
          if (cmd === "google_cancel") {
            cancel();
            return;
          }
          if (cmd === "google_disconnect") {
            access = null;
            return;
          }
          reads.push(cmd);
          if (cmd === "google_unread")
            return [
              { id: "1", subject: "Private project update", sender: "Team" },
            ];
          if (cmd === "google_preview" && args.id === "1")
            return {
              text: "<img src=x> Review by Friday.",
              snippet: true,
              truncated: false,
            };
          if (cmd === "google_events")
            return [
              { title: "Project review", start: "2026-03-01", allDay: true },
            ];
          if (cmd === "chat") {
            Object.assign(window, { lastChat: args.messages });
            args.reply.onmessage("Review due Friday.");
            return;
          }
          throw Error("Unexpected command " + cmd);
        },
      },
    });
  }, mode);
  await page.goto("/");
  await page.getByLabel("Integrations", { exact: true }).click();
  await page.getByRole("button", { name: "Gmail & Calendar" }).click();
  await expect(gmail(page)).toBeEnabled();
}
const reads = (page: Page) => page.evaluate(() => (window as any).reads);
const connect = (page: Page) =>
  page.getByRole("button", { name: "Choose JSON & sign in" });
const gmail = (page: Page) => page.getByRole("checkbox", { name: /Gmail/ });
const calendar = (page: Page) =>
  page.getByRole("checkbox", { name: /Google Calendar/ });

test("One explicit message preview and isolated local summary preserve the draft", async ({
  page,
}) => {
  await openGoogle(page);
  await expect(connect(page)).toBeDisabled();
  await page.getByLabel("Message", { exact: true }).fill("Separate chat draft");
  await gmail(page).check();
  await connect(page).click();
  await expect(page.getByText("Upcoming events")).toHaveCount(0);
  await expect(page.getByText("Load unread mail")).toBeVisible();
  expect(await reads(page)).toEqual([]);
  await page.getByText("Load unread mail").click();
  await page.getByText("Private project update").click();
  await expect(page.getByText("Snippet only")).toBeVisible();
  await expect(page.locator("img[src=x]")).toHaveCount(0);
  expect(await reads(page)).toEqual(["google_unread", "google_preview"]);
  await page.getByText("Summarize locally").click();
  await expect(page.getByText("Review due Friday.")).toBeVisible();
  const messages = await page.evaluate(() => (window as any).lastChat);
  expect(messages).toHaveLength(1);
  expect(messages[0].content).toContain("Review by Friday.");
  expect(messages[0].content).not.toContain("Separate chat draft");
  await page.getByText("Disconnect", { exact: true }).click();
  await expect(connect(page)).toBeVisible();
  await expect(page.getByText("Private project update")).toHaveCount(0);
  await expect(page.getByLabel("Message", { exact: true })).toHaveValue(
    "Separate chat draft",
  );
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    "Friday",
  );
});

test("Calendar-only access works with Ollama offline and does not reload events on return", async ({
  page,
}) => {
  await page.setViewportSize({ width: 820, height: 580 });
  await openGoogle(page, "offline");
  await calendar(page).check();
  await connect(page).click();
  await page.getByText("Upcoming events").click();
  await expect(page.getByText("Project review")).toBeVisible();
  await expect(page.getByText(/All day/)).toBeVisible();
  await expect(page.getByText("Load unread mail")).toHaveCount(0);
  await page.getByRole("button", { name: "Local documents" }).click();
  await page.getByRole("button", { name: "Gmail & Calendar" }).click();
  await expect(page.getByText("Upcoming events")).toBeVisible();
  await expect(page.getByText("Project review")).toHaveCount(0);
  expect(await reads(page)).toEqual(["google_events"]);
});

for (const mode of ["cancel", "denied"]) {
  test(
    "Sign-in " + mode + " leaves both services disconnected",
    async ({ page }) => {
      await openGoogle(page, mode);
      await gmail(page).check();
      await calendar(page).check();
      await connect(page).click();
      if (mode === "cancel") await page.getByText("Cancel sign-in").click();
      else await expect(page.getByRole("alert")).toHaveText("Sign-in denied.");
      await expect(connect(page)).toBeEnabled();
      expect(await reads(page)).toEqual([]);
    },
  );
}
