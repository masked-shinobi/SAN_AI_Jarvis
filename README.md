# SAN AI

A local-first Windows desktop assistant. The v0.5 preview adds a built-in, read-only MCP connector for local documents. It requires no hosted backend, paid AI key or cloud account.

## Start on Windows

Use an x64 Windows machine with WebView2, the Visual C++ desktop workload and Windows SDK, Rust stable MSVC, Node.js 22.12+ and npm. Start Ollama separately for chat. Run these commands from the repository root.

```powershell
npm ci
npm run desktop
```

The first run downloads build dependencies. The app does not download models. It checks the local Ollama server on 127.0.0.1 port 11434 for installed, supported models. The default preference order is `qwen3.5:2b`, `gemma3:1b`, `qwen3.5:0.8b`, then `llama3.2:1b`. Pick a different model in the top bar. Use Refresh models after starting Ollama. Tasks work independently of Ollama.

- **Create task** saves a local checklist item. In Tasks, use **Edit** to rename or pin an item. Search by title or filter by status and priority.
- **Ctrl+K** searches available screens and actions. The left sidebar collapses. The right panel displays current session activity.
- **Ask** streams an answer. **Plan** asks for a text plan. Enter sends, Shift+Enter inserts a newline. The square stop control interrupts a reply. Use **Reuse prompt** to edit an interrupted request once the composer is empty.
- **New chat** keeps prior conversations in memory. Search the Sessions panel by message or draft and click a result to reopen it. Each chat has its own draft and mode. The model selector applies to future replies across chats. Delete chat removes that active session and draft after confirmation. Saved copies are managed separately.
- **Save chat** in the Assistant stores an independent copy of completed exchanges under a name you choose. The desktop limit is 100 completed turns and 1 MiB per copy. Nothing saves automatically. In **Memory Centre**, search by chat name, choose **Review chat** and then **Continue chat**. Save another copy to keep later messages.
- **Save note** in Memory Centre stores a preference or project detail. **Add to draft** appends it to the current message for review. You decide when to send it. Delete an item using **Delete** and **Confirm delete**. This leaves open sessions and any other copies untouched.
- **Plan open tasks** appears in an empty chat when there are open tasks and a local model is selected. Review the draft containing up to ten open tasks with pinned items first, then press Send. **Create task** below a completed reply suggests a title from its first 240 characters. Edit it before clicking **Save task**.
- **Live Inspector** shows session events and hardware samples. The title bar toggle opens or hides it. On narrow windows it starts closed.
- **Settings** saves a local display name. Eco pauses the sphere. It does not adjust the system power plan.

## Read a document

1. Open **Integrations** or click the paperclip in the composer. Select **Connect** under Local documents. No separate MCP installation, credentials or Ollama model is required for the preview.
2. Click **Choose file**. Select a local UTF-8 file up to 128 KiB with a `.txt`, `.md`, `.csv` or `.ics` extension. Markdown, spreadsheets exported as CSV and calendar exports are shown as plain text. Save a local copy first if Windows has only an online placeholder.
3. Check the filename and size, then choose **Allow one read** or **Cancel**. The connector cannot write to the file.
4. Search or select a passage in the preview. **Add selection to draft** keeps the current prompt and appends the excerpt. With an empty draft the app suggests a summary prompt. The complete draft must fit 2,800 characters. Review the text before sending to local Ollama.
5. **Clear preview** discards the displayed text. **Disconnect** or leave Integrations to close the connection. Already copied excerpts remain in the chat draft. If you send and explicitly save that chat, the copy will include the excerpt.

This release supports the bundled document server only. It does not sign into Notion, Gmail, Google Calendar or WhatsApp. External servers, automatic tool calls and scheduling document reads are outside this preview.

## Automation Studio

1. Open **Automation Studio**, enter a local task title and select **Once**, **Daily** or **On app launch**. Timed schedules start at a future minute on the laptop clock. Launch schedules run on the next process start, at most once per local day. Restoring a hidden window does not count as a launch.
2. Approval is on by default. Review pending requests in Automation Studio. To allow automatic creation, uncheck the approval box and click **Allow automatic tasks**. Each approved or automatic occurrence adds a checklist item.
3. Choose **Catch up once with the latest** or **Skip missed runs**. A run is late once its scheduled minute has passed. If several days were missed, only the latest is eligible. Older occurrences are counted in **Activity & Logs**.
4. **Send to tray** keeps scheduling active. Open the tray menu to show or quit SAN AI. Launching the same EXE again restores the window. The window close button exits. Nothing runs during sleep, shutdown or after exit. The scheduler checks again on wake or restart.
5. For an optional background start at Windows sign-in, keep the EXE in a stable location and enable **Settings → Background agent**. Turn the option off before moving or replacing it, then enable it again from the new copy. No administrator launch is required.
6. Pause one schedule or all schedules. Timed runs follow their missed-run setting when resumed. Removing a schedule cancels pending approvals and keeps previously created tasks. To change a schedule's title or permission, remove it and create a new one.

Scheduling works without Ollama. This build cannot run scripts, send messages, access email or connect external tools. Planned modules are marked Later. Closing the window exits the app. Activity, drafts and unsaved chat sessions clear on exit. Schedules, run records, tasks, notes and saved chat copies remain in the same unencrypted SQLite database under the app's local data directory on this device. Avoid entering secrets.

## Build and test

```powershell
npm run build
cargo test --locked -p san-core
npx playwright install chromium
npm test
npm run desktop:build
```

The desktop build targets an unsigned standalone executable at `target/release/san-ai.exe`. An installer is planned separately. The browser-only preview (`npm run dev`) uses separate localStorage for tasks and notes. Native features including Ollama chat and hardware readings require the desktop app.

See [architecture and verification](docs/architecture.md) for boundaries, data handling, performance targets and a Windows smoke test.
