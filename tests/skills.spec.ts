import { test, expect, type Page } from "@playwright/test";
async function start(page: Page) {
  await page.addInitScript(() => {
    const calls: any[] = [];
    let policy = [{ version: 1, enabled: true }];
    Object.assign(window, {
      isTauri: true,
      calls,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, a: any) => {
          switch (cmd) {
            case "list_tasks":
            case "models":
              return [];
            case "metrics":
              return [1, 2, 3];
            case "router_status":
              return true;
            case "skill_history":
              return policy;
            case "skill_save":
              policy = [
                ...policy,
                { version: a.version + 1, enabled: a.enabled },
              ];
              return;
            case "chat_route":
              return a.prompt.includes("mails")
                ? {
                    kind: "google",
                    id: 1,
                    label: "Gmail · up to 5 inbox messages",
                    gmail: true,
                    summary: false,
                    preview: false,
                  }
                : null;
            case "chat_read":
              calls.push([cmd, a.cloudModel, a.details]);
              a.reply.onmessage("Review the assignment by Friday.");
              return 1;
            case "india_pm":
              return "Source: Prime Minister’s Office";
            case "router_chat":
              calls.push([cmd, a.prompt]);
              return "A regular answer";
            case "notion_clear":
            case "discard_read":
              return;
            case "notion_search":
              return [{ key: 12, title: "My notes" }];
            case "skill_inbox":
              return [{ id: "42", subject: "Interview", sender: "Recruiter" }];
            case "skill_label":
            case "skill_page":
            case "skill_draft":
              calls.push([cmd, a]);
              return;
            default:
              throw Error(cmd);
          }
        },
      },
    });
  });
  await page.goto("/");
  await page.locator(".model").click();
  await page.getByLabel("Chat mode").selectOption("Cloud");
  await page.keyboard.press("Escape");
}
async function ask(page: Page, q: string) {
  await page.getByLabel("Message", { exact: true }).fill(q);
  await page.keyboard.press("Enter");
}
const calls = (page: Page) => page.evaluate(() => (window as any).calls);
test("Device time and PM lookup bypass chat inference", async ({ page }) => {
  await start(page);
  await ask(page, "Can you tell me the time now?");
  await expect(page.locator(".reply")).toContainText("Device clock");
  await expect(page.locator(".reply")).toContainText(/\d+:\d\d/);
  await ask(page, "can you say the prime minister of india ?");
  await expect(page.locator(".reply").last()).toContainText(
    "Prime Minister’s Office",
  );
  expect(await calls(page)).toEqual([]);
});
test("Gmail digest is one approved, isolated operation", async ({ page }) => {
  await start(page);
  await ask(page, "ok can you fetch me the mails that has come");
  await expect(page.getByText("Read and share once")).toBeVisible();
  expect(await calls(page)).toEqual([]);
  await page.getByText("Read and share once").click();
  await expect(page.locator(".reply")).toContainText("assignment by Friday");
  await ask(page, "Hi");
  await expect(page.locator(".reply").last()).toContainText("A regular answer");
  expect(await calls(page)).toEqual([
    ["chat_read", "openrouter/free", true],
    ["router_chat", "Hi"],
  ]);
  await ask(page, "Show my mails");
  await page.getByLabel(/Share these Gmail/).uncheck();
  await page.getByLabel(/Include timestamps/).uncheck();
  await page.getByText("Allow one read", { exact: true }).click();
  await expect.poll(() => calls(page)).toHaveLength(3);
  expect((await calls(page))[2]).toEqual(["chat_read", null, false]);
});
test("Scripts block disabled runs, restore a revision and save only a reviewed draft", async ({
  page,
}) => {
  await start(page);
  await page.getByLabel("Skills & Scripts").click();
  await page.getByText("Review script and policy").click();
  await page.getByLabel("Allow manual runs with confirmation").uncheck();
  await page.getByText("Save new version").click();
  await expect(
    page.getByText("This script is blocked by your policy."),
  ).toBeVisible();
  await page.getByText("Load v1").click();
  await page.getByText("Save new version").click();
  await page.getByLabel("Subject", { exact: true }).fill("Follow-up");
  await page.getByLabel("Draft body").fill("Hello team");
  await page.getByText("Review change").click();
  await page.getByRole("button", { name: "Cancel" }).click();
  expect(await calls(page)).toEqual([]);
  await page.getByText("Review change").click();
  await page.getByText("Confirm and run").click();
  await expect(page.getByText(/Saved in Gmail Drafts/)).toBeVisible();
  expect(await calls(page)).toEqual([
    ["skill_draft", { version: 3, subject: "Follow-up", body: "Hello team" }],
  ]);
});
test("Chat opens the matching controlled action without writing or sharing the request", async ({
  page,
}) => {
  await start(page);
  await ask(page, "Add a todo to Notion");
  await page.getByLabel("Page title to search").fill("notes");
  await page.getByRole("button", { name: "Search shared pages" }).click();
  await page.getByText("My notes", { exact: true }).click();
  await page.getByLabel("Text to add").fill("Finish tests");
  await page.getByText("Review change").click();
  expect(await calls(page)).toEqual([]);
  await page.getByText("Confirm and run").click();
  await expect(page.getByText("Change confirmed by Notion.")).toBeVisible();
  await page.getByRole("button", { name: "Star message", exact: true }).click();
  await page.getByText("Load five recent emails").click();
  await page.getByText("Interview — Recruiter").click();
  await page.getByText("Review change").click();
  await page.getByText("Confirm and run").click();
  await expect(page.getByText("Change confirmed by Gmail.")).toBeVisible();
  expect(await calls(page)).toEqual([
    [
      "skill_page",
      { version: 1, key: 12, action: "todo", text: "Finish tests" },
    ],
    ["skill_label", { version: 1, id: "42", action: "star" }],
  ]);
});
