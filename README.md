# SAN AI

A local-first Windows desktop assistant. The v0.3 preview includes the Command Centre, AI Assistant, Memory Centre, local tasks and a small system monitor. It requires no hosted backend, paid AI key or cloud account.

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

This build cannot run scripts, send messages, access email, schedule jobs or connect external tools. Planned modules are marked Later. Closing the window exits the app. Activity, drafts and unsaved chat sessions clear on exit. Tasks, notes and saved chat copies remain in the same unencrypted SQLite database under the app's local data directory until removed. Avoid entering secrets.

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
