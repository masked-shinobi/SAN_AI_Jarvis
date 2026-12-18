import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

export const native = isTauri();
export type Task = {
  id: number;
  title: string;
  done: boolean;
  pinned?: boolean;
};
export type Message = { role: "user" | "assistant"; content: string };
export type Metrics = [number, number, number];
const previewKey = "san-preview-tasks";
export async function tasks(): Promise<Task[]> {
  if (native) return invoke("list_tasks");
  return (JSON.parse(localStorage.getItem(previewKey) || "[]") as Task[]).sort(
    (a, b) =>
      Number(a.done) - Number(b.done) ||
      Number(!!b.pinned) - Number(!!a.pinned) ||
      b.id - a.id,
  );
}
export async function add(title: string) {
  if (native) return invoke("add_task", { title });
  localStorage.setItem(
    previewKey,
    JSON.stringify([
      { id: Date.now(), title, done: false },
      ...(await tasks()),
    ]),
  );
}
export async function toggle(task: Task) {
  if (native) return invoke("set_done", { id: task.id, done: !task.done });
  localStorage.setItem(
    previewKey,
    JSON.stringify(
      (await tasks()).map((t) =>
        t.id === task.id ? { ...t, done: !t.done } : t,
      ),
    ),
  );
}
export const metrics = () => invoke<Metrics>("metrics");
export const models = () => invoke<string[]>("models");
export const windowAction = (action: "close" | "toggleMaximize" | "minimize") =>
  getCurrentWindow()[action]();
export const stop = () => invoke("stop");
export function send(
  model: string,
  thread: Message[],
  plan: boolean,
  append: (value: string) => void,
) {
  const reply = new Channel<string>();
  reply.onmessage = append;
  const messages = thread.slice(-9);
  const size = (s: string) => new TextEncoder().encode(s).length;
  while (
    messages.length > 1 &&
    (messages.some((m) => size(m.content) > 12000) ||
      messages.reduce((a, m) => a + size(m.content), 0) > 18000)
  )
    messages.splice(0, 2);
  return invoke("chat", { model, messages, plan, reply });
}

export async function editTask(id: number, title: string, pinned: boolean) {
  if (native) return invoke("edit_task", { id, title, pinned });
  localStorage.setItem(
    previewKey,
    JSON.stringify(
      (await tasks()).map((t) => (t.id === id ? { ...t, title, pinned } : t)),
    ),
  );
}

export type SavedTurn = {
  question: string;
  answer: string;
  model: string;
  time: string;
  plan: boolean;
};
export type Entry = {
  id: number;
  title: string;
  chat: boolean;
  created: string;
};
const previewMemory = "san-preview-memory";
const previewItems = () =>
  JSON.parse(localStorage.getItem(previewMemory) || "[]") as (Entry & {
    turns: SavedTurn[] | null;
  })[];
export async function listMemories(): Promise<Entry[]> {
  if (native) return invoke("list_memories");
  return previewItems().map(({ id, title, chat, created }) => ({
    id,
    title,
    chat,
    created,
  }));
}
export async function saveMemory(title: string, turns: SavedTurn[] | null) {
  if (native) return invoke("save_memory", { title, turns });
  const entry = {
    id: Date.now(),
    title,
    chat: !!turns,
    turns,
    created: new Date().toISOString(),
  };
  localStorage.setItem(
    previewMemory,
    JSON.stringify([entry, ...previewItems()]),
  );
}
export async function readChat(id: number): Promise<SavedTurn[]> {
  if (native) return invoke("read_chat", { id });
  const turns = previewItems().find((e) => e.id === id)?.turns;
  if (!turns) throw new Error("Missing transcript");
  return turns;
}
export async function deleteMemory(id: number) {
  if (native) return invoke("delete_memory", { id });
  localStorage.setItem(
    previewMemory,
    JSON.stringify(previewItems().filter((e) => e.id !== id)),
  );
}

export type DocumentConnection = { session: number; tool: string };
export type PickedDocument = { id: number; name: string; bytes: number };
export const connectDocuments = () =>
  invoke<DocumentConnection>("connect_documents");
export const disconnectDocuments = (session: number) =>
  invoke<void>("disconnect_documents", { session });
export const chooseDocument = (session: number) =>
  invoke<PickedDocument | null>("choose_document", { session });
export const readDocument = (session: number, token: number) =>
  invoke<string>("read_document_once", { session, token });
export const clearDocument = (session: number) =>
  invoke<void>("clear_document", { session });

export type GoogleAccess = {
  modify?: boolean;
  gmail: boolean;
  calendar: boolean;
};
export type Mail = { id: string; sender: string; subject: string };
export type MailPreview = {
  text: string;
  snippet: boolean;
  truncated: boolean;
};
export type CalendarEvent = { title: string; start: string; allDay: boolean };
export const googleStatus = () => invoke<GoogleAccess | null>("google_status");
export const googleConnect = (access: GoogleAccess) =>
  invoke<GoogleAccess | null>("google_connect", { access });
export const googleCancel = () => invoke<void>("google_cancel");
export const googleDisconnect = () => invoke<void>("google_disconnect");
export const googleUnread = () => invoke<Mail[]>("google_unread");
export const googlePreview = (id: string) =>
  invoke<MailPreview>("google_preview", { id });
export const googleEvents = () => invoke<CalendarEvent[]>("google_events");

export type GoogleRead = {
  gmail?: boolean;
  details?: boolean;
  cloudModel?: string;
  kind: "google";
  id: number;
  label: string;
  summary: boolean;
  preview?: boolean;
};
export function route(prompt: string, previous?: number) {
  const now = new Date();
  // Compute each midnight separately so a DST change doesn't shift the end.
  const midnights = [-1, 0, 1, 2].map(
    (offset) =>
      new Date(
        now.getFullYear(),
        now.getMonth(),
        now.getDate() + offset,
      ).getTime() / 1000,
  );
  return invoke<GoogleRead | { kind: "document" } | { kind: "notion" } | null>(
    "chat_route",
    {
      prompt,
      midnights,
      previous: previous ?? null,
    },
  );
}
export const discardRead = (id: number) => invoke<void>("discard_read", { id });
export function read(
  model: string,
  read: GoogleRead,
  append: (value: string) => void,
) {
  const reply = new Channel<string>();
  reply.onmessage = append;
  return invoke<number | null>("chat_read", {
    id: read.id,
    model,
    summarize: read.summary,
    reply,
    ...(read.gmail
      ? { details: !!read.details, cloudModel: read.cloudModel ?? null }
      : {}),
  });
}

export type NotionPage = { key: number; title: string };
export type NotionExcerpt = { text: string; tasks: string[]; partial: boolean };
export const notionStatus = () => invoke<boolean>("notion_status");
export const notionConnect = () => invoke<boolean>("notion_connect");
export const notionDisconnect = () => invoke<void>("notion_disconnect");
export const notionClear = () => invoke<void>("notion_clear");
export const notionSearch = (query: string) =>
  invoke<NotionPage[]>("notion_search", { query });
export const notionRead = (key: number) =>
  invoke<NotionExcerpt>("notion_read", { key });

export const routerStatus = () => invoke<boolean>("router_status");
export const routerConnect = (key: string) =>
  invoke<void>("router_connect", { key });
export const routerClear = () => invoke<void>("router_clear");
export const routerModels = () => invoke<string[]>("router_models");
export const routerChat = (model: string, prompt: string, plan: boolean) =>
  invoke<string>("router_chat", { model, prompt, plan });

export const indiaPM = () => invoke<string>("india_pm");
export const skillInbox = () => invoke<Mail[]>("skill_inbox");
export const skillLabel = (version: number, id: string, action: string) =>
  invoke<void>("skill_label", { version, id, action });
export const skillDraft = (version: number, subject: string, body: string) =>
  invoke<void>("skill_draft", { version, subject, body });
export const skillPage = (
  version: number,
  key: number,
  action: string,
  text: string,
) => invoke<void>("skill_page", { version, key, action, text });

export const skillHistory = (action: string) =>
  invoke<{ version: number; enabled: boolean }[]>("skill_history", { action });
export const skillSave = (action: string, version: number, enabled: boolean) =>
  invoke<void>("skill_save", { action, version, enabled });

export type PlacementJob = {
  company: string;
  title: string;
  salary: string;
  kind: string;
  priority: number;
  stipend: string;
  deadline: string;
  visit: string;
  status: string;
  posted: string;
};
export type PlacementNotice = {
  title: string;
  sender: string;
  category: string;
  time: string;
  body: string;
};
export type PlacementRound = {
  company: string;
  title: string;
  applied: string;
  status: string;
  rounds: string[];
};
export type PlacementReport = {
  checked_at: number;
  first_check: boolean;
  snapshot: {
    open: PlacementJob[];
    jobs: PlacementJob[];
    notices: PlacementNotice[];
    tracker: PlacementRound[];
    limitations: string[];
    open_ok: boolean;
    jobs_ok: boolean;
    notices_ok: boolean;
    tracker_ok: boolean;
  };
  new_jobs: PlacementJob[];
  new_notices: PlacementNotice[];
  tracker_changes: PlacementRound[];
};
export type PlacementStatus = {
  configured: boolean;
  confirmed: boolean;
  enabled: boolean;
  browser_open: boolean;
  checking: boolean;
  resume: string | null;
  error: string | null;
  report: PlacementReport | null;
};
export const havelocStatus = () => invoke<PlacementStatus>("haveloc_status");
export const havelocDriver = () => invoke<boolean>("haveloc_driver");
export const havelocResume = () => invoke<string | null>("haveloc_resume");
export const havelocLogin = () => invoke<void>("haveloc_login");
export const havelocFinish = (confirm: boolean) =>
  invoke<void>("haveloc_finish", { confirm });
export const havelocSchedule = (enabled: boolean) =>
  invoke<void>("haveloc_schedule", { enabled });
export const havelocCheck = () => invoke<PlacementStatus>("haveloc_check");
export const havelocChat = () => invoke<string>("haveloc_chat");
export const havelocReview = (index: number, checkedAt: number) =>
  invoke<void>("haveloc_review", { index, checkedAt });

export const havelocAcknowledge = () => invoke<void>("haveloc_acknowledge");
