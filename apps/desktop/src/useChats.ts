import { useRef, useState } from "react";
import * as api from "./bridge";

export type Turn = {
  question: string;
  answer: string;
  time: string;
  model: string;
  plan: boolean;
  state: "streaming" | "complete" | "interrupted";
};
type Session = {
  id: number;
  draft: string;
  plan: boolean;
  turns: Turn[];
};
const blank = (id: number): Session => ({
  id,
  draft: "",
  plan: false,
  turns: [],
});
export const sessionName = (session: Session) =>
  session.turns[0]?.question || session.draft.trim() || "Untitled chat";

export function useChats() {
  const serial = useRef(1);
  const [active, setActive] = useState(() => blank(1));
  const [others, setOthers] = useState<Session[]>([]);
  const busy = active.turns.at(-1)?.state === "streaming";
  const sessions = [active, ...others];
  function edit(changes: Partial<Pick<Session, "draft" | "plan">>) {
    setActive((old) => ({ ...old, ...changes }));
  }
  function open(id?: number) {
    if (busy || id === active.id) return;
    const target =
      id === undefined
        ? blank(++serial.current)
        : others.find((s) => s.id === id);
    if (!target) return;
    setOthers(
      sessions.filter((s) => s.id !== id && (s.turns.length || s.draft.trim())),
    );
    setActive(target);
  }
  function restore(turns: api.SavedTurn[]) {
    if (busy || !turns.length) return;
    setOthers(sessions.filter((s) => s.turns.length || s.draft.trim()));
    setActive({
      ...blank(++serial.current),
      plan: turns.at(-1)!.plan,
      turns: turns.map((t) => ({ ...t, state: "complete" })),
    });
  }
  function remove() {
    if (busy) return;
    setActive(others[0] ?? blank(++serial.current));
    setOthers(others.slice(1));
  }
  async function send(model: string) {
    const question = active.draft.trim();
    if (busy || !question || !model) return;
    const { turns, plan } = active;
    const messages: api.Message[] = turns
      .filter((t) => t.state === "complete")
      .slice(-4)
      .flatMap((t) => [
        { role: "user" as const, content: t.question },
        { role: "assistant" as const, content: t.answer },
      ]);
    messages.push({ role: "user", content: question });
    const turn: Turn = {
      question,
      answer: "",
      model,
      plan,
      time: new Date().toLocaleTimeString(),
      state: "streaming",
    };
    setActive({ ...active, draft: "", turns: [...turns, turn] });
    // Keep any draft typed while waiting. A late IPC token must not reopen a resolved turn.
    let settled = false;
    const update = (state: Turn["state"], token = "") => {
      setActive((old) => {
        const latest = old.turns.at(-1);
        if (old.id !== active.id || latest?.state !== "streaming") return old;
        return {
          ...old,
          turns: [
            ...turns,
            { ...latest, state, answer: latest.answer + token },
          ],
        };
      });
    };
    try {
      await api.send(model, messages, plan, (token) => {
        if (!settled) update("streaming", token);
      });
      update("complete");
    } catch (error) {
      update("interrupted");
      throw error;
    } finally {
      settled = true;
    }
  }
  return { active, sessions, busy, edit, open, remove, restore, send };
}
export type Chats = ReturnType<typeof useChats>;
