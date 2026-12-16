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
