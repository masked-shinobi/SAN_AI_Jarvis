# Desktop foundation

## Boundaries in this build

1. React owns the workspace, profile, selected model, session messages and a short activity list. It renders the approved Command Centre and the AI Assistant using local fonts and artwork. Active chats and unsent drafts live in memory. Users may explicitly save a copy of completed exchanges. Only the current prompt and up to four completed pairs from the same chat can reach the chat command. Interrupted turns never enter later requests. Task planning fills an editable draft. Converting an answer into a task uses the existing task form and requires a save. Settings use the WebView profile. A normal browser runs a separate preview with no native bridge.
2. Tauri hosts a single maximized window. The webview can request title bar actions, task edits and pins, saved copies and notes, model discovery, chat, cancellation and resource samples. No shell, general filesystem or HTTP plugin is exposed.
3. The Rust library owns task validation, database queries and the loopback Ollama client. Only the desktop app opens the database. A mutex serializes the single SQLite connection. The first migration creates tasks and records its schema version in the same transaction. Unknown schema versions fail closed. The idempotent second migration adds separate tables for pins and memory without changing tasks or user_version, so the v0.2 app can still open the database. Task title and pin changes commit together.
4. Memory Centre lists notes and chat names. It loads a transcript only for review. Continuing creates an independent in-memory session. The desktop enforces a 1 MiB serialized size limit per chat copy and at most 100 completed turns. There is no automatic note retrieval for prompts. Notes can be explicitly added to a draft. Logical deletion removes the selected record and does not guarantee forensic erasure from SQLite or backups.
5. A Rust allowlist filters local tags and rejects cloud metadata. Before sending text, Rust checks the selected model again. The client bypasses HTTP proxies, refuses redirects and offers no tools. The model server is a trusted local dependency. The app does not control other clients or independently verify Ollama's configuration.

## Target and limits

The baseline is an x64 mobile Intel CPU with 16 GB shared RAM and integrated graphics. No dedicated GPU is required. The app permits one generation at a time, sends at most nine recent messages, requests a 4096-token context and limits output to 512 tokens. Qwen thinking is disabled. Model discovery has a five-second timeout and generation has a 120-second timeout. Stop drops the response stream. Ollama controls actual model residency and receives a two-minute keep-alive request. A model switch can temporarily leave multiple models resident.

The app samples system memory and CPU every five seconds while visible. The first CPU reading can be provisional. The dashboard uses a single rotating image and respects reduced motion. Eco stops rotation. Measure memory, startup, CPU and frame pacing on the target laptop before changing the defaults.

## Local scheduler

One Windows process owns the tray, window, worker thread and database. The single-instance plugin restores the window on a second launch. Tray mode retains the WebView and any open session in memory. A private Rust channel wakes the worker after schedule changes. It sleeps indefinitely without an enabled timed schedule. Otherwise it checks local calendar minutes every 20 seconds. An event tells the UI to refresh. Window focus also refreshes the board.

Migration 003 adds schedules, occurrences and a global pause flag. Local calendar arithmetic keeps the configured hour when the UTC offset changes. A repeated clock minute has one occurrence. A skipped minute follows the missed-run policy. Launch triggers use the local calendar date and only run on process startup. They do not fire for every unlock or lid open.

Rust accepts a validated title and fixed scheduling fields. No model output, shell, network calls or commands are executed. An immediate SQLite transaction advances the cursor, records a unique occurrence and optionally creates the task. Approvals reference immutable schedule IDs. A second transaction checks status and pause flags before saving the approved task. Deleting the schedule cancels pending requests. Failed writes roll back and retry, with a visible scheduler warning. The UI shows the latest 100 occurrences plus pending approvals. SQLite keeps run records without titles, including after schedule removal.

Windows sign-in startup defaults to off. Only the explicit setting registers the current executable for the current user with a fixed background flag. The tray menu can fully quit the app. No listener or separately installed service is required.

## Future execution boundaries

- If a separate process is needed later, use authenticated per-user local IPC and keep a single database owner.
- Extend the schema by forward migrations for workflows and versioned steps, integrations, skills, checkpoints and redacted audit events. Keep tokens in Windows Credential Manager. Never store credentials in task text or logs.
- Model output can propose a typed action. Rust checks the input schema, tool identity, current scope, resource limits and approvals before execution. Require review of generated scripts, messages and external writes. A changed payload invalidates approval. A global stop must block new work and request cancellation of running jobs.
- Store a unique job occurrence before execution. At sign-in or resume, apply a configurable skip, latest-only or bounded catch-up policy. Reconcile uncertain writes with the external system before retrying. Stop on ambiguous results. No execution occurs while powered off.
- Keep MCP, Gmail, Notion, Calendar, voice and optional workers separate. The first real connector should be read-only. WhatsApp depends on an authorized supported interface. No paid service may be essential to the desktop core.

## Checklist for a Windows preview

1. Launch with Ollama stopped. Confirm a readable offline state and usable tasks. Create an item, close the app, reopen it and complete the same item.
2. Start Ollama and refresh models. Confirm that cloud-only tags are absent. Ask a question using Gemma, then switch to Qwen and request a short plan. Stop a long reply and verify that the next prompt succeeds. No plan should trigger an action.
3. Inspect CPU and RAM after two samples. Check the window buttons, Ctrl+K, sidebar, inspector, keyboard focus, local display name and Eco mode. Check 1366 × 768 and smaller effective sizes under Windows scaling.
4. Start a second chat, search for the first and restore its draft. Try planning open tasks and cancel a suggested task before saving a different title. Save a chat copy and a note. Verify that closing the window clears unsaved sessions and activity while retaining tasks and saved copies. Reopen a chat, add the note to a draft, then check that removing each copy leaves the open session intact. Pin an older task and verify its position in a new planning draft after restarting. Capture resource measurements without saving user text or credentials.

5. Schedule a test task two minutes ahead with approval on. Send the app to the tray. Reopen it after the due minute, approve once and verify one new task. Repeat with automatic creation and check history.
6. Enable startup, sign out and back in, restore the app from the tray and turn startup off. Check both missed-run settings after sleep or exit. Test Pause all and Quit separately.
