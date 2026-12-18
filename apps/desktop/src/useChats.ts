import type { Route } from "./Router";
import { useRef, useState } from "react";
import * as api from "./bridge";

export type Turn = {
  question: string;
  source?: string;
  mailRef?: number;
  answer: string;
  time: string;
  model: string;
  plan: boolean;
  state: "streaming" | "complete" | "interrupted";
};
type Session = {
  id: number;
  draft: string;
  excerpt?: boolean;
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
  session.turns[0]?.source ||
  session.turns[0]?.question ||
  (session.excerpt ? "Document draft" : session.draft.trim()) ||
  "Untitled chat";

export function useChats() {
  const serial = useRef(1);
  const [active, setActive] = useState(() => blank(1));
  const [others, setOthers] = useState<Session[]>([]);
  const busy = active.turns.at(-1)?.state === "streaming";
  const sessions = [active, ...others];
  function edit(changes: Partial<Pick<Session, "draft" | "plan" | "excerpt">>) {
    setActive((old) => ({
      ...old,
      ...changes,
      ...(changes.draft === "" ? { excerpt: false } : {}),
    }));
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
  async function send(model: string, read?: api.GoogleRead, approved?: Route) {
    const question = active.draft.trim();
    const remote =
      !read && !active.excerpt && approved?.mode !== "Local"
        ? approved
        : undefined;
    if (busy || !question || (!model && !read && !remote)) return;
    const { turns, plan } = active;
    const messages: api.Message[] = (
      active.excerpt || read || remote ? [] : turns
    )
      .filter((t) => t.state === "complete" && !t.source)
      .slice(-4)
      .flatMap((t) => [
        { role: "user" as const, content: t.question },
        { role: "assistant" as const, content: t.answer },
      ]);
    messages.push({ role: "user", content: question });
    const turn: Turn = {
      question,
      source: read?.label ?? (active.excerpt ? "Document excerpt" : undefined),
      answer: "",
      model: remote?.id ?? (read && !read.summary ? "Read only" : model),
      plan,
      time: new Date().toLocaleTimeString(),
      state: "streaming",
    };
    setActive({
      ...active,
      draft: "",
      excerpt: false,
      turns: [...turns, turn],
    });
    // Keep any draft typed while waiting. A late IPC token must not reopen a resolved turn.
    let settled = false;
    let used = turn.model;
    const update = (state: Turn["state"], token = "", mailRef?: number) => {
      setActive((old) => {
        const latest = old.turns.at(-1);
        if (old.id !== active.id || latest?.state !== "streaming") return old;
        return {
          ...old,
          turns: [
            ...turns,
            {
              ...latest,
              model: used,
              state,
              mailRef,
              answer: latest.answer + token,
            },
          ],
        };
      });
    };
    try {
      const append = (token: string) => {
        if (!settled) update("streaming", token);
      };
      if (remote) {
        try {
          const answer = await api.routerChat(remote.id, question, plan);
          update("complete", answer);
        } catch (e) {
          if (
            remote.mode !== "Auto" ||
            !model ||
            !Array.isArray(e) ||
            e[1] !== true
          )
            throw Array.isArray(e) ? e[0] : e;
          used = model + " · local fallback";
          await api.send(model, messages, plan, append);
          update("complete");
        }
      } else if (read) {
        const mailRef = await api.read(model, read.id, read.summary, append);
        update("complete", "", mailRef ?? undefined);
      } else {
        await api.send(model, messages, plan, append);
        update("complete");
      }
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
