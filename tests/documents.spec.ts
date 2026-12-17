import { expect, test, type Page } from "@playwright/test";

async function start(page: Page, content: string) {
  await page.addInitScript((content) => {
    const commands: string[] = [];
    Object.assign(window, {
      isTauri: true,
      commands,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          commands.push(cmd);
          if (cmd === "models") return ["gemma3:1b"];
          if (cmd === "metrics") return [5e9, 16e9, 11];
          if (cmd === "list_tasks") return [];
          if (cmd === "schedule_board")
            return [{ runs: [], schedules: [], paused: false }, false];
          if (cmd === "plugin:event|listen") return 1;
          if (cmd === "chat") throw Error("Unexpected send");
          if (cmd === "connect_documents")
            return { session: 2, tool: "read_document" };
          if (args.session !== 2) throw Error("Unexpected session");
          if (cmd === "choose_document")
            return { name: "Private export.md", id: 5, bytes: content.length };
          if (cmd === "read_document_once" && args.token === 5) {
            if (content === "FAIL") throw "Read failed.";
            return content;
          }
          if (cmd === "disconnect_documents" || cmd === "clear_document")
            return;
          throw Error("Unexpected call " + cmd);
        },
      },
    });
  }, content);
  await page.goto("/");
  await page.getByLabel("Attach document").click();
  await page.getByRole("button", { name: "Connect", exact: true }).click();
  await expect(page.locator(".doc-connected")).toContainText("read_document");
  await page.getByText("Choose file", { exact: true }).click();
  await expect(page.getByText("Private export.md")).toBeVisible();
}
const commands = (page: Page) =>
  page.evaluate(() => (window as any).commands as string[]);
test("Cancel, disconnect and navigation do not read a selected file", async ({
  page,
}) => {
  await start(page, "Confidential");
  await page.getByText("Cancel", { exact: true }).click();
  await page.getByText("Choose file", { exact: true }).click();
  await page.getByText("Disconnect", { exact: true }).click();
  await expect(page.getByText("Private export.md")).toHaveCount(0);
  const history = await commands(page);
  expect(history).toContain("clear_document");
  expect(history).toContain("disconnect_documents");
  expect(history).not.toContain("read_document_once");
  expect(history).not.toContain("chat");
});
test("A reviewed excerpt goes into the current draft without sending or logging contents", async ({
  page,
}) => {
  await start(page, "<img src=x>\r\nOnly selected text\n" + "z".repeat(4000));
  await page.getByLabel("Message").fill("Summarize in two lines.");
  await page.getByRole("button", { name: "Allow one read" }).click();
  await expect(page.getByLabel("Document preview")).toHaveValue(/<img src=x>/);
  await expect(page.locator("img[src=x]")).toHaveCount(0);
  await expect(page.getByText("Add to draft")).toBeDisabled();
  await page.getByLabel("Find in document").fill("Only selected text");
  await page.getByText("Find next").click();
  await page.getByText("Add selection to draft").click();
  await expect(page.getByLabel("Message")).toHaveValue(
    /^Summarize in two lines\.[\s\S]*Only selected text$/,
  );
  await expect(page.getByLabel("Message")).not.toHaveValue(/img src/);
  expect(
    (await commands(page)).filter((c) => c === "read_document_once"),
  ).toHaveLength(1);
  expect(await commands(page)).not.toContain("chat");
  expect(await commands(page)).toContain("disconnect_documents");
  await page.getByLabel("Activity & Logs").click();
  await expect(page.locator("main")).toContainText("excerpt added");
  await expect(page.locator("main")).not.toContainText("Only selected text");
  await expect(page.locator("main")).not.toContainText("Private export.md");
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    "Only selected text",
  );
});
test("Errors consume permission and allow a new selection", async ({
  page,
}) => {
  await start(page, "FAIL");
  await page.getByRole("button", { name: "Allow one read" }).click();
  await expect(page.getByRole("alert")).toContainText("Read failed");
  await expect(page.getByText("Choose file", { exact: true })).toBeEnabled();
  await expect(page.getByLabel("Document preview")).toHaveCount(0);
});
test("The preview fits the supported window sizes and clears on exit", async ({
  page,
}) => {
  await start(page, "x".repeat(2500));
  await page.getByRole("button", { name: "Allow one read" }).click();
  await expect(page.getByLabel("Document preview")).toBeVisible();
  for (const [width, height] of [
    [1366, 768],
    [1024, 640],
    [760, 520],
  ]) {
    await page.setViewportSize({ width, height });
    await page.getByText("Add to draft").scrollIntoViewIfNeeded();
    expect(
      await page.evaluate(() =>
        [
          ...document.querySelectorAll(
            "main,.page,.doc-card,.integration-layout,.doc-preview,.composer,.input",
          ),
        ]
          .filter((n) => n.scrollWidth > n.clientWidth + 1)
          .map((e) => e.className),
      ),
    ).toEqual([]);
    await expect(page.locator(".composer")).toBeInViewport();
  }
  await page.getByText("Clear preview").click();
  await expect(page.getByLabel("Document preview")).toHaveCount(0);
  await page.getByLabel("Tasks", { exact: true }).click();
  await page.getByLabel("Integrations", { exact: true }).click();
  await expect(page.getByText("No file access")).toBeVisible();
});
