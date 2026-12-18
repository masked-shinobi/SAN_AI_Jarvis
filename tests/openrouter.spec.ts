import { test, expect, type Page } from "@playwright/test";

async function fixture(page: Page, local = false) {
  await page.addInitScript((local) => {
    const sent: unknown[] = [];
    let ready = false;
    Object.assign(window, {
      isTauri: true,
      sent,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          if (cmd === "list_tasks") return [];
          if (cmd === "metrics") return [1, 2, 3];
          if (cmd === "models") return local ? ["qwen3.5:2b"] : [];
          if (cmd === "chat_route") return null;
          if (cmd === "router_status") return ready;
          if (cmd === "router_connect") {
            if (args.key !== "mock-api-key") throw "Invalid key";
            ready = true;
            return;
          }
          if (cmd === "router_clear") {
            ready = false;
            return;
          }
          if (cmd === "router_models") return ["test/model:free"];
          if (cmd === "router_chat") {
            sent.push(args);
            if (args.prompt === "Stop") throw ["Reply stopped.", false];
            if (local) throw ["Quota reached", true];
            return "Cloud answer";
          }
          if (cmd === "chat") {
            sent.push(args.messages);
            args.reply.onmessage("Local answer");
            return;
          }
          throw Error(cmd);
        },
      },
    });
  }, local);
  await page.goto("/");
  await page.locator(".model").click();
  const key = page.getByLabel("OpenRouter API key");
  await expect(key).toHaveAttribute("type", "password");
  await key.fill("mock-api-key");
  await page.getByText("Verify and save key").click();
  await page.getByLabel("Chat mode").selectOption(local ? "Auto" : "Cloud");
  await page
    .getByRole("combobox", { name: "Free model" })
    .selectOption("test/model:free");
  await page.keyboard.press("Escape");
}
async function send(page: Page, msg: string) {
  await page.getByLabel("Message", { exact: true }).fill(msg);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toContainText(msg);
}
const calls = (page: Page) => page.evaluate(() => (window as any).sent);
test("Cloud works without Ollama, requires per-message consent and never replays history", async ({
  page,
}) => {
  await fixture(page);
  await send(page, "First");
  await page.getByText("Cancel", { exact: true }).click();
  expect(await calls(page)).toEqual([]);
  await expect(page.getByLabel("Message", { exact: true })).toHaveValue(
    "First",
  );
  await page.getByLabel("Send", { exact: true }).click();
  await page.getByText("Send once").click();
  await expect(page.locator(".reply")).toContainText("Cloud answer");
  await send(page, "Second");
  await page.getByText("Send once").click();
  await expect(page.locator(".reply").last()).toContainText("Cloud answer");
  expect(await calls(page)).toEqual(
    ["First", "Second"].map((prompt) => ({
      prompt,
      model: "test/model:free",
      plan: false,
    })),
  );
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    "mock-api-key",
  );
  await page.locator(".model").click();
  await page.getByText("Remove key").click();
  await expect(page.getByLabel("OpenRouter API key")).toBeVisible();
  await expect(page.locator(".model")).not.toContainText("OpenRouter");
});
test("Auto retries only the approved text with the local model on quota errors", async ({
  page,
}) => {
  await fixture(page, true);
  await send(page, "One");
  await page.getByText("Send once").click();
  await expect(page.locator(".reply")).toContainText("local fallback");
  await expect(page.locator(".reply")).toContainText("Local answer");
  expect((await calls(page))[1]).toEqual([{ role: "user", content: "One" }]);
});

test("Auto never retries an interrupted cloud reply", async ({ page }) => {
  await fixture(page, true);
  await send(page, "Stop");
  await page.getByText("Send once").click();
  await expect(page.locator(".reply")).toContainText("Interrupted");
  expect(await calls(page)).toHaveLength(1);
});
