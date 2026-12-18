# Desktop foundation

## Boundaries in this build

1. React owns the workspace, profile, selected model, session messages and a short activity list. It renders the approved Command Centre and the AI Assistant using local fonts and artwork. Active chats and unsent drafts live in memory. Users may explicitly save a copy of completed exchanges. Only the current prompt and up to four completed pairs from the same chat can reach the chat command. Interrupted turns never enter later requests. Task planning fills an editable draft. Converting an answer into a task uses the existing task form and requires a save. Settings use the WebView profile. A normal browser runs a separate preview with no native bridge.
2. Tauri hosts a single maximized window. The webview can request title bar actions, task edits and pins, saved copies and notes, model discovery, chat, cancellation and resource samples. No shell, general filesystem or HTTP plugin is exposed.
3. The Rust library owns task validation, database queries and the loopback Ollama client. Only the desktop app opens the database. A mutex serializes the single SQLite connection. The first migration creates tasks and records its schema version in the same transaction. Unknown schema versions fail closed. The idempotent second migration adds separate tables for pins and memory without changing tasks or user_version, so the v0.2 app can still open the database. Task title and pin changes commit together.
4. Memory Centre lists notes and chat names. It loads a transcript only for review. Continuing creates an independent in-memory session. The desktop enforces a 1 MiB serialized size limit per chat copy and at most 100 completed turns. There is no automatic note retrieval for prompts. Notes can be explicitly added to a draft. Logical deletion removes the selected record and does not guarantee forensic erasure from SQLite or backups.
5. A Rust allowlist filters local tags and rejects cloud metadata. Before sending text, Rust checks the selected model again. The client bypasses HTTP proxies, refuses redirects and keeps ordinary prompts tool-free. The model server is a trusted local dependency. The app does not control other clients or independently verify Ollama's configuration.

## Target and limits

The baseline is an x64 mobile Intel CPU with 16 GB shared RAM and integrated graphics. No dedicated GPU is required. The app permits one generation at a time, sends at most nine recent messages, requests a 4096-token context and limits output to 512 tokens. Qwen thinking is disabled. Model discovery has a five-second timeout and generation has a 120-second timeout. Stop drops the response stream. Ollama controls actual model residency and receives a two-minute keep-alive request. A model switch can temporarily leave multiple models resident.

The app samples system memory and CPU every five seconds while visible. The first CPU reading can be provisional. The dashboard uses a single rotating image and respects reduced motion. Eco stops rotation. Measure memory, startup, CPU and frame pacing on the target laptop before changing the defaults.

## Local document connector

The Rust MCP SDK (`rmcp`) runs a client and a built-in server over a private, in-process duplex stream. Connect initializes the session and checks that the tool list contains exactly the expected read-only tool. No process launcher, HTTP listener, external tool configuration, folder permission or model tool call is exposed.

The Windows picker supplies the path on the native side. The connector accepts regular TXT, MD, CSV and ICS files. It rejects UNC paths, mapped network drives and final reparse points. A read-only file handle fixes the selection. Only its display name, size and selection ID reach the UI before approval. Selection is separate from granting the tool access. The approved handle moves into a single-use slot for the current MCP request. Calls with extra arguments, stale IDs or no grant fail. The content can change between selection and reading. The reader checks the size again, accepts UTF-8 with an optional byte order mark and rejects NUL characters. The client bounds connection and tool requests to eight seconds each.

Disconnect and normal page navigation release the session. SAN AI does not persist the path, permission or preview. Session events omit document names and content. The Windows file picker can have its own history. The preview is a read-only text field. No document markup is evaluated. The user can add reviewed text to a draft, which is marked private for that turn. The reviewed reference is isolated from earlier chat history. Quoted instructions may still influence a model reply. They cannot execute tools.

## Google connector

The Windows picker accepts a local desktop-client JSON up to 32 KiB. Only the installed client ID and secret are read. The native code ignores all endpoints in the file. The default browser handles Google authorization with a random state and PKCE S256. A temporary IPv4 loopback listener uses an ephemeral port and accepts only a matching GET callback, host and state. The listener closes on completion, cancellation or timeout. Token exchange and refresh use fixed HTTPS endpoints with redirects and proxies disabled. The WebView receives the three permission flags. All default to off. Partial or unexpected grants fail closed.

Windows Credential Manager holds a single generic credential with local-machine persistence for the current Windows user. It contains the desktop client details, selected services and refresh token. There is no plaintext fallback. Other processes running under this Windows user are part of the trust boundary. Disconnect deletes this credential only. The original JSON, browser history and Google consent remain separate. A saved connection can expire. The app checks access on the next explicit read.

Each read creates a private in-process MCP session for one zero-argument operation. Only Rust can supply the single-use grant and refresh the access token. These reads use GET. Reviewed script writes follow a separate path below. Inbox metadata is limited to five messages. The Google panel accepts preview IDs only from its last successful unread list. Ask uses a separate numbered result set. It keeps those IDs in RAM until the next inbox load, disconnect or exit. A full message response is capped at 2 MiB. The parser skips attachment parts and HTML and never fetches linked assets or separate attachments. The calendar tool requests ten primary-calendar entries. HTTP responses are bounded, with 15 seconds per request and 45 seconds per tool operation. Skills can also load recent inbox targets after an explicit click.

Results render as text. Clear or leaving the tab removes panel results. The tray keeps open views in memory. Panel summaries use one isolated prompt in the same single-generation Ollama client, with no chat transcript, notes or other messages. Emails can influence responses. Model output cannot invoke tools. The app omits email and event contents from activity, localStorage and SQLite. Windows, Google and Ollama have their own retention policies.

## Chat read boundaries in v0.8.0

The v0.6 chat path called Ollama directly and explicitly denied app access. Google actions were confined to the panel. Documents could only be copied into a draft. The general chat command still has no executor.

1. Only Ask submits a fresh, unattached prompt to `chat_route`. Rust uses a bounded single-line English parser without model inference. The WebView supplies local midnight boundaries to handle daylight saving. Searches quote literal terms and construct filters in Rust. Review the displayed filter because phrasing can be ambiguous.
2. A document request opens the existing connector. The user chooses a file, grants a single read, selects text and sends the reviewed draft. The draft flag bypasses routing, and the standard excerpt delimiter separates reference data for Ollama. Changing the delimiter can weaken model guidance. No document content can authorize another call.
3. For Google, Rust checks saved service flags and stages a single typed plan. The trusted main window displays the scope and summary choice. Cancel discards it. Disconnect clears the plan. The executor consumes its ID once, serializes the read against disconnect, and the MCP handler checks the actual account scope. Neither the model nor the IPC execution arguments supply a query, URL, path or message ID. The panel's preview allowlist is independent.
4. Simple lists render directly as plain text. For summaries requested in the prompt or selected in the approval dialog, the local client checks model support via `/api/show`. A tools-capable model sees one empty-argument function and a fixed prompt, with a 64-token limit. A different name, arguments or multiple calls abort the request. Without tool support or a proposed call, the same user-approved read runs directly. The result cannot cause another call.
5. The client rechecks the local tag before sending up to 2,000 UTF-8 bytes of list or selected preview content in a JSON wrapper. The final request has no tools, no earlier messages, a 192-token output budget and the same 4,096-token context. Stop uses the shared cancellation slot. No second model, background inference, polling or new dependency is required. A cancelled request may already have reached Google.
6. Private turns are held in the chat session, excluded from future prompts, chat saves, suggested task titles and activity text. Delete the chat or quit to clear them. Existing saved copies and manually retyped content follow ordinary rules. The renderer, Windows user and local Ollama instance remain trusted. Embedded text may influence a summary, so check it against the displayed records.

## Gmail follow-ups

In v0.7 the router treated “update” as a write request even inside a question. The current parser separates requests to change data from requests for news. It quotes literal alternatives, expands common hiring terms into a fixed Gmail OR group and displays the scope before approval. Plain replies combine the actual results with cautious subject-based guidance. They never claim to have verified a meeting or deadline from a subject.

The immediately previous completed private turn supplies only a numeric reference to Rust. One native slot holds up to five Gmail IDs, the approved search filter and a selected index. A new list replaces the slot. It is ineligible after ten minutes and cleared on the next route check, disconnect or exit. “Summarize them” proposes a fresh search with the previous filter. Selection by number requires another one-use approval, and the existing MIME parser handles the bounded preview. An isolated local summary can use the preview with its own limited budget. No email body, sender header, tool result or model text supplies new search arguments.

## Notion and reviewed tasks

The optional internal token uses a separate Credential Manager entry. A native picker accepts a local .token file up to 512 bytes. The app verifies it with a fixed HTTPS GET to the Notion bot endpoint. Only the connected flag reaches the WebView. Use read-only permissions unless enabling changes, and limit which pages the connection can see. SAN AI cannot independently verify the full privilege set of a supplied token.

Rust pins Notion API version 2025-09-03, bypasses proxies, disallows redirects and bounds requests to 15 seconds and responses to 512 KiB. A title search uses POST /v1/search with a page-only filter and up to five results. The bridge receives disposable numeric keys. A selection consumes the result set and fetches a single page’s first 30 blocks from the fixed children endpoint. The preview accepts up to 600 characters per text block and 8,000 bytes overall. Unsupported blocks, embeds and nested pages are never followed. Explicitly adding an excerpt uses the private document workflow. Up to five unchecked to-dos can populate the existing editable task form. Saving persists the reviewed title in SQLite. Neither the model nor the scheduler can issue connector commands.

## Local scheduler

One Windows process owns the tray, window, worker thread and database. The single-instance plugin restores the window on a second launch. Tray mode retains the WebView and any open session in memory. A private Rust channel wakes the worker after schedule changes. It sleeps indefinitely without an enabled timed schedule. Otherwise it checks local calendar minutes every 20 seconds. An event tells the UI to refresh. Window focus also refreshes the board.

Migration 003 adds schedules, occurrences and a global pause flag. Local calendar arithmetic keeps the configured hour when the UTC offset changes. A repeated clock minute has one occurrence. A skipped minute follows the missed-run policy. Launch triggers use the local calendar date and only run on process startup. They do not fire for every unlock or lid open.

Rust accepts a validated title and fixed scheduling fields. No model output, shell, network calls or commands are executed. An immediate SQLite transaction advances the cursor, records a unique occurrence and optionally creates the task. Approvals reference immutable schedule IDs. A second transaction checks status and pause flags before saving the approved task. Deleting the schedule cancels pending requests. Failed writes roll back and retry, with a visible scheduler warning. The UI shows the latest 100 occurrences plus pending approvals. SQLite keeps run records without titles, including after schedule removal.

Windows sign-in startup defaults to off. Only the explicit setting registers the current executable for the current user with a fixed background flag. The tray menu can fully quit the app. No listener or separately installed service is required.

## Daily briefing

Migration 004 adds a source selection keyed by schedule ID and a redacted status keyed by approved occurrence ID. Existing schedules remain local tasks. The scheduler inserts the source selection and schedule atomically. A briefing must require approval. The worker queues an occurrence and supersedes older waiting requests for that briefing. It never contacts a remote service. The ordinary task approval path refuses briefing IDs.

The main window can explicitly request one current snapshot or approve a pending occurrence. For scheduled runs, Rust compares the displayed source choices against the saved choices and checks both pause flags and pending state in an immediate transaction. It consumes the approval before network I/O. An interrupted request cannot be replayed. The log records opened, ready or partial without private results. Reopening on demand is a new user action.

The local snapshot limits tasks to ten, pinned first. SQLite computes both local day boundaries in UTC for the calendar range. Optional Google reads reuse the scoped private MCP tools. Gmail uses the inbox label and either unread status or a fixed seven-day hiring search. No individual message bodies are requested, no message IDs reach the UI and these reads do not change the numbered chat context. The Google connection lock prevents account changes during reads. An unavailable source leaves the other sections usable. A queued request uses the account connected at approval time.

An explicit local planning request includes up to 66 characters per task, subject or event title, event times and date context. It omits sender fields, service errors and conversation history. The reply is plain text with no tools. Closing the view discards the report and requests cancellation of active inference. Requests already submitted to Google may finish. Only a reviewed and saved draft title becomes a persistent task.

## Future execution boundaries

- If a separate process is needed later, use authenticated per-user local IPC and keep a single database owner.
- Extend the schema by forward migrations for workflows and versioned steps, integrations, skills, checkpoints and redacted audit events. Keep tokens in Windows Credential Manager. Never store credentials in task text or logs.
- Model output can propose a typed action. Rust checks the input schema, tool identity, current scope, resource limits and approvals before execution. Require review of generated scripts, messages and external writes. A changed payload invalidates approval. A global stop must block new work and request cancellation of running jobs.
- Store a unique job occurrence before execution. At sign-in or resume, apply a configurable skip, latest-only or bounded catch-up policy. Reconcile uncertain writes with the external system before retrying. Stop on ambiguous results. No execution occurs while powered off.
- Keep external MCP servers, Notion, voice and optional workers separate. Review scopes before enabling a new server. WhatsApp depends on an authorized supported interface. No paid service may be essential to the desktop core.

## Checklist for a Windows preview

1. Launch with Ollama stopped. Confirm a readable offline state and usable tasks. Create an item, close the app, reopen it and complete the same item.
2. Start Ollama and refresh models. Confirm that cloud-only tags are absent. Ask a question using Gemma, then switch to Qwen and request a short plan. Stop a long reply and verify that the next prompt succeeds. No plan should trigger an action.
3. Inspect CPU and RAM after two samples. Check the window buttons, Ctrl+K, sidebar, inspector, keyboard focus, local display name and Eco mode. Check 1366 × 768 and smaller effective sizes under Windows scaling.
4. Start a second chat, search for the first and restore its draft. Try planning open tasks and cancel a suggested task before saving a different title. Save a chat copy and a note. Verify that closing the window clears unsaved sessions and activity while retaining tasks and saved copies. Reopen a chat, add the note to a draft, then check that removing each copy leaves the open session intact. Pin an older task and verify its position in a new planning draft after restarting. Capture resource measurements without saving user text or credentials.

5. Schedule a test task two minutes ahead with approval on. Send the app to the tray. Reopen it after the due minute, approve once and verify one new task. Repeat with automatic creation and check history.
6. Enable startup, sign out and back in, restore the app from the tray and turn startup off. Check both missed-run settings after sleep or exit. Test Pause all and Quit separately.
7. Open Integrations, connect and pick a small local Markdown file. Cancel and confirm no preview. Pick it again, approve once, select a phrase and add it to an existing draft. Check that the phrase is present, nothing was sent and returning to Integrations requires connecting again. Try a file larger than 128 KiB and verify the rejection.

8. Use a test Google project and mailbox. Decline consent, check cancellation and retry with Calendar alone. Verify an all-day event and a timed event on the primary calendar. Restart to check the saved credential. Disconnect, then reconnect with Gmail. Confirm preview leaves a message unread, verify a local summary and stop one mid-stream. Check that the ordinary draft, history and activity contain no email data. Disconnect and revoke the test grant.
9. CI tests local callback parsing, PKCE, scope enforcement, MIME extraction, MCP rejection and a temporary Windows credential round trip. Browser tests use a mocked bridge. Live Google consent, Google API responses and performance on the target laptop require a separate user test.


10. In Ask, cancel a Gmail search, then approve it and check the displayed filter and inbox against Gmail. Request today’s calendar and verify the local day. Try an unsupported scope, an empty result and a stopped summary. Test a document containing a fake tool instruction. Confirm private turns stay out of subsequent requests and saved chat copies. Repeat a list with Ollama stopped.


11. Search Gmail for a sender, ask about assessments, and verify the sender remains in the approval. Ask for any interview or assessment mail and check that this new search spans the mailbox. Try a valid number, a stale number after disconnect and a different chat. Review an HTML-only snippet and stop a local summary.
12. Optional Notion test with a read-only sandbox connection. Limit sharing to one page with checked and unchecked tasks, search for its title, review the page, cancel one task and save another. Check that the source page remains unchanged. Disconnect and verify that Gmail is still connected.

13. Open an offline briefing and verify pinned tasks appear first. Schedule a launch briefing, restart, reject it and confirm no task is created. Test an approved run with a test inbox and local-day calendar. Check that a disconnected service leaves a partial result. Cancel a draft and save another. Inspect run history after removal and verify that no result text was retained. The Windows CI smoke test checks a pending briefing on process launch. Live Google responses and Ollama output need a separate device check.

## Optional OpenRouter chat on Windows

Local is the startup mode. One distinct Windows credential (app.sanai.desktop.openrouter) holds the API key. The password input clears on submit. Only the connect command receives the key from the UI. Rust checks it with GET /api/v1/key before saving. Status returns a boolean. Remove key deletes the local credential. Revoke the key separately on OpenRouter.

The Rust client uses fixed HTTPS endpoints at openrouter.ai with no redirects or proxy. Discovery reads the public /api/v1/models list after setup or explicit refresh. Requests permit openrouter/free and syntactically restricted :free IDs, with provider price ceilings of zero for prompt, completion and request. No paid fallback, tools or plugins are requested.

Selecting Cloud or Auto enables direct sending for ordinary chat during this session. The desktop handles standalone introductions without inference. Both model paths share a SAN AI identity instruction. POST /api/v1/chat/completions receives a fixed Ask or Plan instruction and the current message (up to 12,000 UTF-8 bytes). The user can include sensitive text by typing, pasting or adding tasks or notes to the draft. Cloud turns omit prior history. Briefings and marked excerpts retain their local paths. The approved cloud digest paths are described below. The local chat history can include completed cloud answers when switching back to Local. Treat all output as untrusted text.

Cloud returns a single answer (2,048 token budget, 90 seconds). Stop cancels the local wait and cannot recall transmitted data. Auto permits one Ollama retry with just that message on availability or quota failures when a local model is selected. Cancellation and rejected credentials do not trigger retries.


## Skills, scripts and approved cloud summaries

The trusted desktop UI handles device time and date locally. The PM lookup sends no prompt, fetches only the fixed PM India home page, checks the profile section and fails closed if it cannot extract a name. There is no general browsing agent. The cloud instruction includes the UTC date. A filter trims common introductory phrases and the UI renders fenced code as plain preformatted text.

Gmail search can issue a single-use MCP digest read for up to five results and bounded previews, with an optional receive timestamp in UTC. The approval dialog selects headers or previews, and names the cloud route if sharing. Rust blocks cloud transfer for Calendar. An approved Gmail summary passes untrusted evidence to an isolated OpenRouter request without tools. Failures leave the original evidence available. Notion sharing is a separate explicit preview button in Integrations. The user's normal draft and earlier conversation never enter either summary. Both providers may retain shared text. Untrusted output is never interpreted as a script.

The trusted WebView opens the relevant form for an Ask action. Review binds the displayed target and inputs to one manual run. SQLite migration 005 stores policy revisions only. Rust verifies the exact enabled version for every mutation. Unsupported action names, stale policies and unselected targets fail closed. A script can create a recipient-free draft or change one UNREAD or STARRED label from a recent list with the optional Gmail modify grant. The OAuth grant is broader than the app commands. Existing grants default to modify=false. A Notion search issues single-use numeric keys for one page. PATCH can add one paragraph or to-do, or update the title. The UI gate trusts the main window, not arbitrary untrusted WebView code. Never retry an ambiguous write automatically. The scheduler cannot invoke these commands.
