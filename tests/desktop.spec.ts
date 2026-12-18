import { expect, test, Page } from "@playwright/test";

async function mockDesktop(page: Page) {
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          if (cmd === "metrics") return [7 * 2 ** 30, 16 * 2 ** 30, 10];
          if (cmd === "list_tasks") return [];
          if (cmd === "chat_route") return null;
          if (cmd === "models") return ["qwen3.5:2b", "gemma3:1b"];
          if (cmd === "chat") {
            args.reply.onmessage("Local ");
            args.reply.onmessage(
              args.model + " " + (args.plan ? "plan" : "reply"),
            );
            return;
          }
          throw Error("Unexpected command " + cmd);
        },
      },
    });
  });
}
test("Create a task and keep completion across reload", async ({ page }) => {
  await page.goto("/");
  await page.getByText("Create task", { exact: true }).click();
  await page.getByLabel("Task title").fill("Review design");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Tasks", exact: true }).click();
  await page.getByRole("checkbox", { name: "Review design" }).check();
  await page.reload();
  await page.getByRole("button", { name: "Tasks", exact: true }).click();
  await expect(
    page.getByRole("checkbox", { name: "Review design" }),
  ).toBeChecked();
});
test("Keyboard palette, sidebar and planned capabilities", async ({ page }) => {
  await page.goto("/");
  await page.getByLabel("Collapse sidebar").click();
  await page.keyboard.press("Control+k");
  await page.keyboard.type("system");
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("heading", { name: "System Monitor" }),
  ).toBeVisible();
  await page.getByLabel("Expand sidebar").click();
  await page.getByLabel("Integrations").click();
  await expect(
    page.getByRole("heading", { name: "Local documents" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Connect", exact: true }),
  ).toBeDisabled();
  await page.getByLabel("Skills & Scripts").click();
  await expect(page.getByRole("dialog")).toContainText("Planned");
  await page.keyboard.press("Escape");
  await page.getByLabel("Message").fill("Hello");
  await page.getByLabel("Send").click();
  await expect(page.getByRole("dialog")).toContainText("Windows desktop");
});
test("Desktop bridge double, model selection and streamed plan", async ({
  page,
}) => {
  await mockDesktop(page);
  await page.goto("/");
  await page.locator(".model").click();
  await page.getByRole("button", { name: "gemma3:1b", exact: true }).click();
  await page.getByText("Plan", { exact: true }).click();
  await page.getByLabel("Message").fill("Help me plan");
  await page.keyboard.press("Enter");
  await expect(page.locator(".message").last()).toContainText(
    "Local gemma3:1b plan",
  );
  await page.getByText("New chat").click();
  await expect(page.locator(".message")).toHaveCount(0);
});
for (const [width, height] of [
  [1366, 768],
  [1024, 640],
  [760, 520],
]) {
  test("Desktop geometry " + width, async ({ page }) => {
    await mockDesktop(page);
    await page.setViewportSize({ width, height });
    await page.goto("/");
    await expect(page.locator(".model")).toContainText("qwen3.5:2b");
    await page.waitForLoadState("networkidle");
    const result = await page.evaluate(() => ({
      overflow: [
        ...document.querySelectorAll(
          "body,.app,.bar,main,.composer,.input,.intro,.core",
        ),
      ]
        .filter((e) => e.scrollWidth > e.clientWidth + 1)
        .map((e) => e.className),
      assets: Array.from(document.images)
        .filter(
          (i) =>
            !i.naturalWidth ||
            !i.width ||
            (i.src.endsWith(".svg") && i.width !== i.naturalWidth),
        )
        .map((i) => i.src),
      sphere: document.querySelector(".sphere span")!.getBoundingClientRect()
        .width,
      chat: document.querySelector(".composer")!.getBoundingClientRect().bottom,
      end: document.querySelector("main")!.getBoundingClientRect().bottom,
    }));
    expect(result.assets).toEqual([]);
    expect(result.overflow).toEqual([]);
    expect(result.sphere).toBeGreaterThan(150);
    if (width === 1366) expect(Math.round(result.sphere)).toBe(256);
    expect(result.chat).toBeLessThanOrEqual(height);
    expect(result.end).toBeLessThan(height - 90);
  });
}

async function assistantFixture(page: Page) {
  await page.addInitScript(() => {
    const tasks = [
      { id: 1, title: "Outline slides", done: false },
      { id: 2, title: "Closed item", done: true },
    ];
    const requests: unknown[] = [];
    let cancel: () => void;
    Object.assign(window, {
      isTauri: true,
      requests,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          if (cmd === "chat_route") return null;
          if (cmd === "models") return ["gemma3:1b", "qwen3.5:2b"];
          if (cmd === "metrics") return [7 * 2 ** 30, 16 * 2 ** 30, 23];
          if (cmd === "list_tasks") return [...tasks];
          if (cmd === "add_task") {
            tasks.push({ id: 3, title: args.title, done: false });
            return;
          }
          const copies = JSON.parse(
            localStorage.getItem("test-copies") || "[]",
          );
          if (cmd === "save_memory") {
            copies.push({
              id: 1,
              title: args.title,
              created: new Date().toISOString(),
              chat: true,
              turns: args.turns,
            });
            localStorage.setItem("test-copies", JSON.stringify(copies));
            return;
          }
          if (cmd === "list_memories") return copies;
          if (cmd === "read_chat") return copies[0].turns;
          if (cmd === "delete_memory") {
            localStorage.setItem("test-copies", "[]");
            return;
          }
          if (cmd === "stop") {
            cancel();
            return;
          }
          if (cmd === "chat") {
            requests.push(args.messages);
            if (args.messages.at(-1).content === "Stop me") {
              args.reply.onmessage("Partial reply");
              return new Promise((_, reject) => {
                cancel = () => reject("Reply stopped.");
              });
            }
            args.reply.onmessage(
              args.plan ? "Draft an outline" : "Private answer",
            );
            return;
          }
          throw Error(cmd);
        },
      },
    });
  });
  await page.goto("/");
  await expect(page.locator(".model")).toContainText("gemma3:1b");
  await page.getByRole("button", { name: "AI Assistant", exact: true }).click();
}
async function ask(page: Page, text: string) {
  await page.getByLabel("Message").fill(text);
  await page.getByLabel("Send", { exact: true }).click();
}
test("Search, switch, delete and clear session chats without mixing context", async ({
  page,
}) => {
  await assistantFixture(page);
  await ask(page, "First topic");
  await expect(page.locator(".reply")).toContainText("Private answer");
  await page.getByLabel("Message").fill("Unsent note");
  await page.getByText("New chat").click();
  await expect(page.getByLabel("Message")).toHaveValue("");
  await page.locator(".model").click();
  await page.getByRole("button", { name: "qwen3.5:2b", exact: true }).click();
  await ask(page, "Second topic");
  await expect(page.locator(".reply")).toContainText("qwen3.5:2b");
  await page.getByLabel("Filter sessions").fill("UNSENT");
  await expect(page.locator(".history button")).toHaveCount(1);
  await page.locator(".history button").click();
  await expect(page.getByLabel("Message")).toHaveValue("Unsent note");
  await expect(page.locator(".reply")).toContainText("gemma3:1b");
  await ask(page, "Follow up");
  await expect(page.locator(".reply")).toHaveCount(2);
  expect(await page.evaluate(() => (window as any).requests)).toEqual([
    [{ role: "user", content: "First topic" }],
    [{ role: "user", content: "Second topic" }],
    [
      { role: "user", content: "First topic" },
      { role: "assistant", content: "Private answer" },
      { role: "user", content: "Follow up" },
    ],
  ]);
  await page.getByText("Delete chat", { exact: true }).click();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Delete chat" })
    .click();
  await expect(page.locator(".history")).not.toContainText("First topic");
  await expect(page.locator(".question")).toHaveText("Second topic");
  await page.getByLabel("Activity & Logs").click();
  await expect(page.locator("main")).not.toContainText("Second topic");
  await page.reload();
  await page.getByRole("button", { name: "AI Assistant", exact: true }).click();
  await expect(page.locator(".message")).toHaveCount(0);
  await expect(page.locator(".history")).not.toContainText("Second topic");
});
test("Plan open tasks and review the proposed title before saving", async ({
  page,
}) => {
  await assistantFixture(page);
  await page.getByText("Plan 1 open task").click();
  await expect(page.getByLabel("Message")).toHaveValue(/Outline slides/);
  await expect(page.getByLabel("Message")).not.toHaveValue(/Closed item/);
  expect(await page.evaluate(() => (window as any).requests)).toEqual([]);
  await page.getByLabel("Send", { exact: true }).click();
  await page.getByText("Create task", { exact: true }).click();
  await expect(page.getByLabel("Task title")).toHaveValue("Draft an outline");
  await page.keyboard.press("Escape");
  await page.getByLabel("Tasks", { exact: true }).click();
  await expect(page.getByRole("checkbox")).toHaveCount(2);
  await page.getByRole("button", { name: "AI Assistant", exact: true }).click();
  await page.getByText("Create task", { exact: true }).click();
  await page.getByLabel("Task title").fill("Reviewed outline");
  await page.getByText("Save task").click();
  await page.getByLabel("Tasks", { exact: true }).click();
  await expect(
    page.getByRole("checkbox", { name: "Reviewed outline" }),
  ).toBeVisible();
});
test("Stop preserves new drafts and excludes interrupted turns from future requests", async ({
  page,
}) => {
  await assistantFixture(page);
  await ask(page, "Stop me");
  await expect(page.locator(".reply")).toContainText("Partial reply");
  await expect(page.getByText("New chat")).toBeDisabled();
  await page.getByLabel("Message").fill("Next message");
  await page.getByLabel("Stop reply").click();
  await expect(page.locator(".reply")).toContainText("Interrupted");
  await expect(page.getByLabel("Message")).toHaveValue("Next message");
  await expect(page.getByText("Reuse prompt")).toBeDisabled();
  await page.getByLabel("Send", { exact: true }).click();
  await expect(page.locator(".reply").last()).toContainText("Private answer");
  expect(await page.evaluate(() => (window as any).requests[1])).toEqual([
    { role: "user", content: "Next message" },
  ]);
});
test("Assistant fits the target display and closes inspector on narrow resize", async ({
  page,
}) => {
  await assistantFixture(page);
  await expect(page.getByLabel("CPU use")).toHaveAttribute("value", "23");
  await ask(page, "x".repeat(2000));
  await expect(page.locator(".reply")).toBeInViewport();
  for (const [width, height] of [
    [1366, 768],
    [1024, 640],
    [760, 520],
  ]) {
    await page.setViewportSize({ width, height });
    await expect(page.locator(".live")).toHaveCount(width >= 1180 ? 1 : 0);
    await expect(page.locator(".reply-actions")).toBeInViewport();
    expect(
      await page.evaluate(() =>
        [
          ...document.querySelectorAll(
            ".app,.bar,main,.sessions,.feed,.message,.composer",
          ),
        ]
          .filter((el) => el.scrollWidth > el.clientWidth + 1)
          .map((el) => el.className),
      ),
    ).toEqual([]);
    const chat = await page.locator(".composer").boundingBox();
    const area = await page.locator(".feed").boundingBox();
    expect(area!.y + area!.height).toBeLessThanOrEqual(chat!.y);
    expect(chat!.y + chat!.height).toBeLessThanOrEqual(height);
  }
});

test("Only explicit copies persist, without drafts or interrupted replies", async ({
  page,
}) => {
  await assistantFixture(page);
  await ask(page, "Stop me");
  await page.getByLabel("Stop reply").click();
  await expect(page.getByText("Save chat", { exact: true })).toBeDisabled();
  await ask(page, "Keep this");
  await page.getByLabel("Message").fill("Unsaved text");
  await page.getByText("Save chat", { exact: true }).click();
  await expect(page.getByLabel("Chat name")).toHaveValue("Keep this");
  await page.keyboard.press("Escape");
  expect(
    await page.evaluate(() => localStorage.getItem("test-copies")),
  ).toBeNull();
  await page.getByText("Save chat", { exact: true }).click();
  await page.getByLabel("Chat name").fill("Review ideas");
  await page.getByText("Save copy").click();
  await expect(page.locator(".saved")).toContainText("Review ideas");
  const saved = await page.evaluate(() => localStorage.getItem("test-copies"));
  expect(saved).not.toMatch(/Unsaved text|Partial reply|Stop me/);
  await page.reload();
  await page.getByLabel("Memory Centre", { exact: true }).click();
  await page.getByText("Review chat").click();
  await expect(page.getByLabel("Saved conversation")).toContainText(
    "Keep this",
  );
  await page.getByText("Continue chat").click();
  await expect(page.locator(".reply")).toHaveCount(1);
  expect(await page.evaluate(() => (window as any).requests)).toEqual([]);
  await ask(page, "Next question");
  expect(await page.evaluate(() => (window as any).requests[0])).toEqual([
    { role: "user", content: "Keep this" },
    { role: "assistant", content: "Private answer" },
    { role: "user", content: "Next question" },
  ]);
  await page.getByLabel("Memory Centre", { exact: true }).click();
  await page.getByText("Delete", { exact: true }).click();
  await page.getByText("Confirm delete").click();
  await expect(page.locator(".saved")).toHaveCount(0);
  await page.getByRole("button", { name: "AI Assistant", exact: true }).click();
  await expect(page.locator(".reply")).toHaveCount(2);
});

test("Notes are local and appended to an existing draft only on request", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByLabel("Memory Centre", { exact: true }).click();
  await page.getByLabel("New memory").fill("Use short bullet points");
  await page.getByText("Save note").click();
  await expect(page.locator(".saved")).toHaveCount(1);
  await page.reload();
  await page.getByLabel("Memory Centre", { exact: true }).click();
  await page.getByLabel("Search notes and chat names").fill("missing");
  await expect(page.getByText("No matches.")).toBeVisible();
  await page.getByLabel("Search notes and chat names").fill("BULLET");
  await expect(page.locator(".saved")).toHaveCount(1);
  await page.getByLabel("Message").fill("Draft");
  await page.getByText("Add to draft").click();
  await expect(page.getByLabel("Message")).toHaveValue(
    "Draft\n\nUse short bullet points",
  );
  await expect(page.locator(".message")).toHaveCount(0);
  await page.getByLabel("Memory Centre", { exact: true }).click();
  await page.getByText("Delete", { exact: true }).click();
  await page.getByText("Cancel").click();
  await expect(page.locator(".saved")).toHaveCount(1);
  await page.getByText("Delete", { exact: true }).click();
  await page.getByText("Confirm delete").click();
  await expect(page.locator(".saved")).toHaveCount(0);
  await page.reload();
  await page.getByLabel("Memory Centre", { exact: true }).click();
  await expect(page.getByText(/Save a note here/)).toBeVisible();
});

test("Task edits, priority and filters survive using an older task list", async ({
  page,
}) => {
  await page.goto("/");
  await page.evaluate(() =>
    localStorage.setItem(
      "san-preview-tasks",
      JSON.stringify([
        { id: 1, title: "Older", done: false },
        { id: 2, title: "Recent", done: false },
      ]),
    ),
  );
  await page.reload();
  await page.getByLabel("Tasks", { exact: true }).click();
  await page.getByLabel("Edit Older").click();
  await page.getByLabel("Task title").fill("Today");
  await page.getByLabel("Pin to top").check();
  await page.getByText("Save task").click();
  await expect(page.locator(".task-item").first()).toContainText("Today");
  await page.reload();
  await page.getByLabel("Tasks", { exact: true }).click();
  await page.getByRole("button", { name: "Pinned", exact: true }).click();
  await expect(page.locator(".task-item")).toHaveCount(1);
  await page.getByRole("checkbox", { name: "Today" }).check();
  await page.getByRole("button", { name: "Done", exact: true }).click();
  await expect(page.locator(".task-item")).toContainText("Today");
  await page.getByRole("button", { name: "Open", exact: true }).click();
  await expect(page.locator(".task-item")).toContainText("Recent");
  await page.getByLabel("Search tasks").fill("Today");
  await expect(page.getByText("No matching tasks.")).toBeVisible();
});
