import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

export const native = isTauri();
export type Task = { id: number; title: string; done: boolean };
export type Message = { role: "user" | "assistant"; content: string };
export type Metrics = [number, number, number];
const previewKey = "san-preview-tasks";
export async function tasks(): Promise<Task[]> {
  if (native) return invoke("list_tasks");
  return (JSON.parse(localStorage.getItem(previewKey) || "[]") as Task[]).sort(
    (a, b) => Number(a.done) - Number(b.done) || b.id - a.id,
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
