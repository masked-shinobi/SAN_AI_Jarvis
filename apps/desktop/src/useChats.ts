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

// Match only standalone introductions. Model questions and compound requests
// still go through the selected provider.
export function isIntroduction(session: Session) {
  if (session.excerpt) return false;
  const text = session.draft
    .toLowerCase()
    .replace(/[’']/g, "")
    .replace(/[?!.,]+/g, " ")
    .trim()
    .replace(/\s+/g, " ");
  return /^(?:(?:hi|hello|hey) )?(?:(?:can|could|may) i (?:know|ask) |(?:can|could|would) you |please )?(?:who (?:are you|you are)|what(?:s| is) your name|your name|introduce yourself|tell me (?:about yourself|who you are|your name))(?: please)?$/.test(
    text,
  );
}

export function utility(session: Session) {
  if (session.excerpt) return;
  if (
    !session.plan &&
    api.native &&
    /(?:haveloc|placement portal|placement updates?|job tracker|new job postings)/i.test(
      session.draft,
    ) &&
    /(?:check|show|fetch|any|updates?|status|notices?|jobs?|tracker)/i.test(
      session.draft,
    )
  )
    return "haveloc";
  const q = session.draft
    .toLowerCase()
    .replace(/[’']/g, "")
    .replace(/[?.,!]+/g, " ")
    .trim()
    .replace(/\s+/g, " ")
    .replace(
      /^(?:ok |okay |hey |please )?(?:(?:can|could|would) (?:you|u) )?(?:(?:tell|give|show|say|fetch)(?: me)? |may i know )?/,
      "",
    );
  if (
    /^(?:(?:what is |whats |what |show )?(?:the )?(?:current |local |system )?(?:time|date|date and time|time and date)(?: is it)?(?: right now| now| today)?|todays date)(?: please)?$/.test(
      q,
    )
  )
    return "clock";
  if (
    /^(?:who is |whos |name )?(?:the )?(?:current )?(?:prime minister|pm) of india(?: now| today)?$/.test(
      q,
    )
  )
    return "pm";
}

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
  async function send(model: string, read?: api.GoogleRead, route?: Route) {
    const question = active.draft.trim();
    const remote =
      !read && !active.excerpt && route?.mode !== "Local" ? route : undefined;
    const tool = !read && utility(active);
    const introduction = !read && isIntroduction(active);
    if (
      busy ||
      !question ||
      (!model && !read && !remote && !introduction && !tool)
    )
      return;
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
      source:
        read?.label ??
        (tool === "haveloc"
          ? "Haveloc · local data"
          : active.excerpt
            ? "Document excerpt"
            : undefined),
      answer: "",
      model:
        read?.cloudModel ??
        remote?.id ??
        (read && !read.summary ? "Read only" : model),
      plan,
      time: new Date().toLocaleTimeString(),
      state: "streaming",
    };
    if (tool === "clock") {
      turn.model = "Device clock";
      turn.answer = new Intl.DateTimeFormat(undefined, {
        dateStyle: "full",
        timeStyle: "long",
      }).format(new Date());
      turn.state = "complete";
    } else if (tool === "haveloc") {
      turn.model = "Read only · Haveloc";
    } else if (tool === "pm") {
      turn.model = "PM India · Official source";
    } else if (introduction) {
      turn.model = "Built-in";
      turn.answer =
        "I’m SAN AI, your personal desktop assistant. I can help you plan tasks, explain code and summarize documents. With your approval, I can also check your connected Gmail and Calendar.";
      turn.state = "complete";
    }
    setActive({
      ...active,
      draft: "",
      excerpt: false,
      turns: [...turns, turn],
    });
    if (turn.state === "complete") return;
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
      if (tool === "pm") {
        const answer = await api
          .indiaPM()
          .catch(
            () =>
              "I couldn’t verify this live. Check https://www.pmindia.gov.in/en/ directly.",
          );
        update("complete", answer);
      } else if (tool === "haveloc") {
        try {
          update("complete", await api.havelocChat());
        } catch (e) {
          update(
            "complete",
            typeof e === "string"
              ? e
              : "Haveloc check unavailable. Open Integrations.",
          );
        }
      } else if (remote) {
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
        const mailRef = await api.read(model, read, append);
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
