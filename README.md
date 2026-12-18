# SAN AI

A local-first Windows desktop assistant. The v0.9.0 preview adds a daily briefing with optional Google sources and local prioritization. Chat, tasks, documents and scheduling work locally without a Google account. Local inference uses your own Ollama installation. Optional OpenRouter chat requires internet and an API key. Google and Notion connections require internet. Neither is required for local chat.

## Start on Windows

Use an x64 Windows machine with WebView2, the Visual C++ desktop workload and Windows SDK, Rust stable MSVC, Node.js 22.12+ and npm. Start Ollama separately for local chat. Run these commands from the repository root.

```powershell
npm ci
npm run desktop
```

The first run downloads build dependencies. The app does not download models. It checks the local Ollama server on 127.0.0.1 port 11434 for installed, supported models. The default preference order is `qwen3.5:2b`, `gemma3:1b`, `qwen3.5:0.8b`, then `llama3.2:1b`. Pick a different model in the top bar. Use Refresh models after starting Ollama. Tasks work independently of Ollama.

- **Create task** saves a local checklist item. In Tasks, use **Edit** to rename or pin an item. Search by title or filter by status and priority.
- **Ctrl+K** searches available screens and actions. The left sidebar collapses. The right panel displays current session activity.
- **Ask** streams local answers and displays cloud answers when complete. **Plan** asks for a text plan. Enter sends, Shift+Enter inserts a newline. The square stop control interrupts a reply. Use **Reuse prompt** to edit an interrupted request once the composer is empty.
- **New chat** keeps prior conversations in memory. Search the Sessions panel by message or draft and click a result to reopen it. Each chat has its own draft and mode. The model selector applies to future replies across chats. Delete chat removes that active session and draft after confirmation. Saved copies are managed separately.
- **Save chat** in the Assistant stores an independent copy of completed exchanges under a name you choose. The desktop limit is 100 completed turns and 1 MiB per copy. Nothing saves automatically. In **Memory Centre**, search by chat name, choose **Review chat** and then **Continue chat**. Save another copy to keep later messages.
- **Save note** in Memory Centre stores a preference or project detail. **Add to draft** appends it to the current message for review. You decide when to send it. Delete an item using **Delete** and **Confirm delete**. This leaves open sessions and any other copies untouched.
- **Plan open tasks** appears in an empty chat when there are open tasks and a local model is selected. Review the draft containing up to ten open tasks with pinned items first, then press Send. **Create task** below a completed reply suggests a title from its first 240 characters. Edit it before clicking **Save task**.
- **Live Inspector** shows session events and hardware samples. The title bar toggle opens or hides it. On narrow windows it starts closed.
- **Settings** saves a local display name. Eco pauses the sphere. It does not adjust the system power plan.

## Connect OpenRouter (optional)

1. Sign in at [OpenRouter Keys](https://openrouter.ai/settings/keys), create a standard API key named SAN AI and copy it privately. Keep it out of chats, commands and repository files.
2. In the Windows app, click the model button in the top bar. Under **OpenRouter · Free models**, paste your key and choose **Verify and save key**. This checks the key and saves it in Windows Credential Manager.
3. Choose **Cloud** or **Auto** in **Chat mode**. Leave **Free Router** selected or use **Refresh free models** to pick a specific free model. Close the dialog. Local is restored at startup.
4. Press Enter or Send to share the current message directly with OpenRouter and the selected provider. Previous turns stay on this PC. Keep secrets out of drafts, including pasted text, notes and task titles. Switch to Local for private chat. Try “Explain a stack in one sentence” to test inference. SAN AI answers simple introductions on this PC without using a model.
5. Free models have variable availability and quotas. Auto retries locally on service or quota errors if Ollama has a selected model. Cloud never retries locally. **Remove key** clears this PC's copy. Revoke compromised keys on OpenRouter.

## Skills & Scripts

In Ask, try “Can you tell me the time now?” for the Windows clock, or “Who is the prime minister of India?” for a lookup on the [official PMO site](https://www.pmindia.gov.in/en/). This is one public lookup. Other general questions do not have live web search. If the site is offline or its profile markup changes, verify on the site directly.

“Fetch me the mails that have come” opens a Gmail read request. It can include up to five plain-text previews or snippets of 900 characters each and their timestamps. In Cloud or Auto, **Read and share once** sends the displayed scope to OpenRouter and its model provider for a summary of purposes, actions and deadlines. Provider data policies apply. Uncheck cloud sharing to keep results out of OpenRouter. Uncheck previews for headers only. Use “Read #2” to inspect up to 2,400 characters. Check the evidence before acting. Attachments and linked content are excluded.

Use **Skills & Scripts** or ask “Star a Gmail message”, “Create a Gmail draft”, “Add a to-do to Notion” or “Rename a Notion page”. Requests open a form. Select the exact target and enter any text yourself. Review the change, then cancel or confirm one run. Check the service before retrying after an error. App scripts cannot send or delete messages, delete pages, run shell commands or act unattended.

- **Gmail** supports recipient-free drafts, mark read or unread, star or unstar on one of the five latest inbox messages. Existing read-only connections can use the digest without reconnecting. For changes, enable the Gmail API and add `https://www.googleapis.com/auth/gmail.modify` under Google Auth Platform → Data Access. Disconnect Google in SAN AI, choose Gmail and **Gmail changes**, reselect Calendar if desired, then authorize with your desktop JSON. The Google grant includes sending permission even though SAN AI exposes no send operation.
- **Notion** supports adding paragraphs and unchecked to-dos, plus page title changes. Enable the corresponding capabilities below. In Cloud or Auto you can explicitly share a visible page preview with OpenRouter for one summary. Adding an excerpt to a draft still uses local Ollama.
- **Review script and policy** shows a fixed action definition. Disable or enable manual runs and save a new version. Load a prior policy and save to restore it. Each script keeps its last 20 policy revisions locally, without target or message content.

## Ask about connected data

Use **Ask** for one source at a time. Check the proposed search before choosing **Allow one read**. Cancel keeps your draft. **Plan** never requests a read.

| Try asking | What you get |
| --- | --- |
| Show my latest five unread emails. | Up to five unread inbox senders and subjects |
| Is there any Internshala mail? | Up to five Gmail matches, including read messages |
| Any mail for an interview or assessment? | Search across Gmail for interviews, assessments, assignments and online or coding tests |
| What about assessments? | After a Gmail search, look for assessment terms and keep an explicit sender filter if available |
| Read #3 | Approve a plain-text preview of message 3 from the latest list |
| Summarize it | After a preview, approve another read and ask local Ollama for the action and deadline |
| Find my Notion notes | Open Notion and choose a page to review |
| Find emails from Alex today. | A sender search for the current local day |
| Search Gmail with subject Interview. | A literal subject search |
| Do I have any meetings today? | Up to ten primary calendar events overlapping today |
| Summarize my upcoming calendar events. | Titles and start times with a short local summary |
| Summarize my document. | The file picker workflow below, with the question preserved |

The router recognizes short English requests. Check the displayed filter and rephrase if needed. Gmail sends the approved filter to Google. Unread searches stay in the inbox. Calendar supports upcoming events, today and tomorrow. Times in chat include the offset returned by Calendar. Ask can preview a single read or unread result. Every follow-up needs its own approval. Use a number from the latest list in the same chat within ten minutes. Searching again replaces the numbers. An explicit new mail search resets the sender unless you specify it again. A short follow-up like “What about assessments?” can reuse a previous sender. Check scope before approving.

The lead sentence uses subject lines to suggest what to open first. An incomplete application or an interview opportunity does not establish a scheduled interview. Recruitment searches can also match the body of a message. Confirm details in the original email.

Plain lists work with Ollama stopped. For a conversational explanation, tick **Explain with** in the approval dialog or ask for a summary. A message preview shows up to 2,400 characters or a snippet. A local summary sends at most 2,000 bytes of the approved result to the selected local model. A deadline beyond that excerpt can be missed. Check the original records before acting on a summary. Text inside a message, event or document can mislead the model.

Private turns stay visible until you delete the chat or quit the app. The tray keeps sessions open. Disconnecting prevents new reads and leaves existing chat results visible. Private turns stay out of subsequent prompts, activity logs and saved chat copies. Text you manually copy into a new message follows ordinary chat rules.

## Read a document

1. Open **Integrations** or click the paperclip in the composer. Select **Connect** under Local documents. No separate MCP installation, credentials or Ollama model is required for the preview.
2. Click **Choose file**. Select a local UTF-8 file up to 128 KiB with a `.txt`, `.md`, `.csv` or `.ics` extension. Markdown, spreadsheets exported as CSV and calendar exports are shown as plain text. Save a local copy first if Windows has only an online placeholder.
3. Check the filename and size, then choose **Allow one read** or **Cancel**. The connector cannot write to the file.
4. Search or select a passage in the preview. **Add selection to draft** keeps the current prompt and appends the excerpt. With an empty draft the app suggests a summary prompt. The complete draft must fit 2,800 characters. Review the text before sending to local Ollama.
5. **Clear preview** discards the displayed text. **Disconnect** or leave Integrations to close the connection. Already copied excerpts remain in the chat draft. A turn sent from a document draft stays in the session and is excluded from saved chat copies.

## Connect Google on Windows

You can choose Gmail, Calendar or both. Use your own Google Cloud project for personal testing. No AI API key or hosted SAN AI server is needed. Google permissions cover more data than the small subset these tools request. Only approve scopes you are comfortable granting.

1. In [Google Cloud](https://console.cloud.google.com/), select or create a project. Enable the [Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com) and/or [Google Calendar API](https://console.cloud.google.com/apis/library/calendar-json.googleapis.com) for your chosen services.
2. Set up [Google Auth Platform](https://console.cloud.google.com/auth/overview). Complete Branding and Audience. For a personal account choose External, keep the project in Testing and add your Google address under Test users. Under Data Access choose the corresponding read-only scopes listed below. A managed account may require administrator approval.
3. Under [Clients](https://console.cloud.google.com/auth/clients), create an OAuth client with application type **Desktop app**. Download its JSON to a private folder on this PC outside your repository. Keep this file private. Do not paste it into chat, upload it to Git, or open it in Local documents.
4. In SAN AI, open **Integrations → Gmail & Calendar**, check the services you want and select **Choose JSON & sign in**. Select your downloaded desktop JSON. Verify the project, account and permissions in your browser. Return to SAN AI to confirm connection. Sign-in times out after three minutes. Cancel or decline to leave the app disconnected.
5. **Load unread mail** lists up to five unread inbox messages. Choose one to preview its plain text, capped at 2,400 characters. If unavailable, the app tries the Gmail snippet. Large messages may exceed the preview limit. Select **Summarize locally** to submit just the subject and preview with a summary instruction to your selected local model. Check deadlines against the original email. Summaries can be incomplete or incorrect.
6. **Upcoming events** lists up to ten current or upcoming events from the primary calendar. Timed events appear in laptop time. All-day dates keep their original calendar day. Neither service needs Ollama to display data.
7. **Clear** or leave the Google tab to clear displayed results. **Disconnect** deletes the saved local credential. To withdraw Google consent as well, remove the app in [Google Account connections](https://myaccount.google.com/connections). Disconnect and reconnect to switch accounts, change scopes or renew an expired grant. Testing grants may expire quickly.

The default read scopes are `https://www.googleapis.com/auth/gmail.readonly` and `https://www.googleapis.com/auth/calendar.events.readonly`. Optional Gmail changes replace the Gmail read scope with gmail.modify. SAN AI cannot send emails or change events. Briefing schedules queue a request for review. This preview has no unattended Google reads, external MCP servers or WhatsApp access.

For **Access denied**, verify that the signed-in account is a test user and each selected API is enabled in the same project as the desktop client. For a connection timeout, make sure your default browser can reach the app's temporary loopback address. If your network requires a proxy, the direct Google connection may fail. Other local functions remain available.

## Optional Notion setup on Windows

Skip this section if you only want Gmail. Existing Google credentials work unchanged while valid.

1. Create an [internal Notion connection](https://developers.notion.com/guides/connections-and-tokens/internal-connections) for a workspace you manage. Select **Read content** for previews. Optionally enable **Insert content** for new blocks and **Update content** for renames. Grant access to the pages you want available. Check inherited child-page access.
2. Save only its secret in a temporary, private local UTF-8 file named `notion.token` outside this repository and any synced folder. In Notepad choose **All files** so Windows does not append .txt. Never paste a token into chat.
3. Open **Integrations → Notion → Choose .token file**. SAN AI verifies the connection and stores the token separately in Windows Credential Manager. Remove the temporary file after connecting.
4. Search by title, then click a result to read one page. The preview covers up to 30 top-level blocks. Nested items, embedded files and databases are skipped. Select text and choose **Add selection to draft** to review it before sending to local Ollama.
5. Choose **Draft task** for an unchecked to-do. Edit and explicitly save a local copy, or cancel. This local task does not change Notion. Leaving the panel clears the preview. Disconnect deletes the local credential. Revoke the connection in Notion to invalidate the original token.

## Daily briefing

1. Open **Automation Studio → Daily briefing**, or press **Ctrl+K**, type **Daily briefing** and press Enter. **Open now** shows up to ten open tasks with pinned ones first. This works offline with Ollama stopped.
2. Optionally choose **Unread inbox** or **Interviews & assessments · 7 days** and select **Today's Google Calendar**. Use the existing Google connection. The hiring search includes read and unread inbox matches for interview, assessment, assignment, coding test or online test. Up to five senders and subjects and ten primary-calendar events appear. A match alone cannot confirm an invitation.
3. **Allow one read & open now** loads the selected sources once. Unavailable sources are marked separately. Check the connection in Integrations and run again if needed. The report date is the laptop's local day when you open it.
4. **Prioritize locally** asks the selected Ollama model for three suggestions using short excerpts of the displayed task names, subjects and events. Review these against the originals. **Draft task** opens the local task editor for a message or event. Edit the title before saving. Cancelling leaves the checklist unchanged.
5. To queue a briefing for later, choose **Once**, **Daily** or **On app launch**, then **Schedule briefing**. The scheduler waits for **Approve & open** in Automation Studio before reading the selected sources. Rejecting skips the read. The latest waiting request replaces an older one from the same schedule. If you use Windows sign-in startup, restore the window from the tray to review the queue.
6. **Clear briefing** or leave Automation Studio to discard the view. Hiding to tray keeps the session open. Report contents and model suggestions stay out of chat, saved copies and run history. The schedule keeps its source preferences. Titles you explicitly save become ordinary local tasks.

## Automation Studio

1. Open **Automation Studio**, enter a local task title and select **Once**, **Daily** or **On app launch**. Timed schedules start at a future minute on the laptop clock. Launch schedules run on the next process start, at most once per local day. Restoring a hidden window does not count as a launch.
2. Approval is on by default. Review pending requests in Automation Studio. To allow automatic creation, uncheck the approval box and click **Allow automatic tasks**. Each approved or automatic occurrence adds a checklist item.
3. Choose **Catch up once with the latest** or **Skip missed runs**. A run is late once its scheduled minute has passed. If several days were missed, only the latest is eligible. Older occurrences are counted in **Activity & Logs**.
4. **Send to tray** keeps scheduling active. Open the tray menu to show or quit SAN AI. Launching the same EXE again restores the window. The window close button exits. Nothing runs during sleep, shutdown or after exit. The scheduler checks again on wake or restart.
5. For an optional background start at Windows sign-in, keep the EXE in a stable location and enable **Settings → Background agent**. Turn the option off before moving or replacing it, then enable it again from the new copy. No administrator launch is required.
6. Pause one schedule or all schedules. Timed runs follow their missed-run setting when resumed. Removing a schedule cancels pending approvals and keeps previously created tasks. To change a schedule's title or permission, remove it and create a new one.

Scheduling works without Ollama. The scheduler creates local tasks or queues briefing requests. It cannot run scripts, send messages or call Google tools on its own. Closing the window exits the app. Activity, drafts and unsaved chat sessions clear on exit. Schedules, run records, tasks, notes and saved chat copies remain in the same unencrypted SQLite database under the app's local data directory on this device. Avoid entering secrets.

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

## Haveloc placement monitor (Windows preview)

1. Use the Microsoft Edge browser installed on your PC. Download the matching official [Microsoft Edge WebDriver](https://developer.microsoft.com/en-us/microsoft-edge/tools/webdriver/) release (the first three version numbers must match Edge), extract it in a private local folder, and choose **Integrations → Haveloc → Choose Edge WebDriver**. No Python, Node sidecar, API key or additional AI model is needed at runtime.
2. Select **Open sign-in browser**. SAN AI opens a dedicated Edge profile. Complete Haveloc login and any human verification yourself, then return to SAN AI and choose **Finish sign-in**. Never paste your password or verification code into SAN AI. If the portal requires sign-in again, repeat this step. No verification bypass is attempted.
3. Select **Check now**, or ask the Assistant “Check Haveloc for new jobs and notices”. Results are processed locally, even in Cloud mode. The initial check establishes a baseline. Unreviewed changes accumulate while SAN AI is running; use Mark updates reviewed to clear them. Open eligible unapplied jobs with CTC above ₹10 LPA are ranked first. A range that can exceed ₹10 LPA is also highlighted. Missing salary stays visible.
4. Enable **Check daily at 9 AM & 6 PM IST** once connected. Keep the app running, including tray mode. The native scheduler catches up only the latest missed slot. Sign-in challenges pause the checks. The Integrations badge and tray tooltip report updates; this standalone EXE does not promise Windows toast notifications.
5. Select your latest PDF with **Choose latest PDF resume**. For an open listing, choose **Review application** and confirm opening the job. The preview rechecks that the listing is still open and opens it in the dedicated browser. Upload the selected resume and submit yourself in Edge. Some listings require external forms, additional questions or documents. Automatic form fill/submission is intentionally unavailable until an open application form has been verified. Close the dedicated browser from SAN AI when done.
6. The checker reads up to 20 pages of eligible jobs and open jobs, up to 60 notices across three loaded pages, and up to 12 tracker batches. Notice reading may mark notices read in Haveloc. No chat, attachment downloads, external forms or links are accessed during a check. Reports show unavailable sections separately. Full report text and selected resume path are held in memory; only settings and change fingerprints persist in the local app data directory. The browser's separate profile retains the authenticated session per Windows/Edge behavior. To disable checks switch off the schedule; to revoke the browser session, sign out of Haveloc in the dedicated browser.
