# SAN AI

A local-first Windows desktop assistant. This first development build includes a Command Centre, local tasks, session chat and a small system monitor. It requires no hosted backend, paid AI key or cloud account.

## Start on Windows

Use an x64 Windows machine with WebView2, the Visual C++ desktop workload and Windows SDK, Rust stable MSVC, Node.js 22.12+ and npm. Start Ollama separately for chat. Run these commands from the repository root.

```powershell
npm ci
npm run desktop
```

The first run downloads build dependencies. The app does not download models. It checks the local Ollama server on 127.0.0.1 port 11434 for installed, supported models. The default preference order is `qwen3.5:2b`, `gemma3:1b`, `qwen3.5:0.8b`, then `llama3.2:1b`. Pick a different model in the top bar. Use Refresh models after starting Ollama. Tasks work independently of Ollama.

- **Create task** saves a local checklist item. Open Tasks to complete or reopen it.
- **Ctrl+K** searches available screens and actions. The left sidebar collapses. The right panel displays current session activity.
- **Ask** streams an answer. **Plan** asks for a text plan. Enter sends, Shift+Enter inserts a newline. The square stop control interrupts a reply. New chat clears the visible conversation.
- **Settings** saves a local display name. Eco pauses the sphere. It does not adjust the system power plan.

This build cannot run scripts, send messages, access email, schedule jobs or connect external tools. Planned modules are marked Later. Closing the window exits the app. The log and chat history are session-only. Tasks remain on disk in an unencrypted SQLite database under the app's local data directory. Avoid entering secrets.

## Build and test

```powershell
npm run build
cargo test --locked -p san-core
npx playwright install chromium
npm test
npm run desktop:build
```

The desktop build targets an unsigned standalone executable at `target/release/san-ai.exe`. An installer is planned separately. The browser-only preview (`npm run dev`) uses a separate localStorage task list. Native features including Ollama chat and hardware readings require the desktop app.

See [architecture and verification](docs/architecture.md) for boundaries, data handling, performance targets and a Windows smoke test.
