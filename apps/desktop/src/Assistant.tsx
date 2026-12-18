import { useLayoutEffect, useRef, useState } from "react";
import { sessionName, type Chats, type Turn } from "./useChats";
import type { Task } from "./bridge";
import "./assistant.css";

function Reply({
  turn,
  save,
  restore,
}: {
  turn: Turn;
  save: (text: string) => void;
  restore?: () => void;
}) {
  const [copy, setCopy] = useState("Copy");
  async function copyAnswer() {
    try {
      await navigator.clipboard.writeText(turn.answer);
      setCopy("Copied");
    } catch {
      setCopy("Select text to copy");
    }
  }
  return (
    <>
      <article className="message question">{turn.question}</article>
      <code className="sent">{turn.time}</code>
      <article className="message reply">
        <header>
          <h3>SAN AI</h3>
          <code>
            {turn.model} · {turn.plan ? "Plan" : "Ask"}
          </code>
        </header>
        {turn.source && <code>{turn.source} · Session only</code>}
        <div>
          {turn.answer && !turn.source
            ? turn.answer
                .split(/```/)
                .map((part, i) =>
                  i % 2 ? (
                    <pre key={i}>
                      {part.replace(/^[a-zA-Z0-9+#.-]*\r?\n/, "")}
                    </pre>
                  ) : (
                    part
                  ),
                )
            : turn.answer ||
              (turn.state === "interrupted"
                ? "No reply received."
                : "Thinking…")}
        </div>
        {turn.state === "interrupted" && (
          <p>Interrupted · Excluded from later prompts</p>
        )}
        {turn.state !== "streaming" && (
          <div className="reply-actions">
            {turn.answer && <button onClick={copyAnswer}>{copy}</button>}
            {!turn.source &&
              (turn.state === "complete" ? (
                <button onClick={() => save(turn.answer)}>Create task</button>
              ) : (
                <button disabled={!restore} onClick={restore}>
                  Reuse prompt
                </button>
              ))}
          </div>
        )}
      </article>
    </>
  );
}

type Props = {
  chats: Chats;
  model: string;
  cloud: boolean;
  status: string;
  tasks: Task[];
  focus: () => void;
  models: () => void;
  archive: () => void;
  forget: () => void;
  save: (text: string) => void;
};
export function Assistant({
  chats,
  model,
  cloud,
  status,
  tasks,
  focus,
  models,
  archive,
  forget,
  save,
}: Props) {
  const { active, busy, sessions } = chats;
  const [query, setQuery] = useState("");
  const [away, setAway] = useState(false);
  const feed = useRef<HTMLDivElement>(null);
  const following = useRef(true);
  function end() {
    const el = feed.current!;
    following.current = true;
    setAway(false);
    el.scrollTop = el.scrollHeight;
  }
  useLayoutEffect(() => {
    const resize = new ResizeObserver(() => {
      if (following.current && feed.current) end();
    });
    resize.observe(feed.current!);
    return () => resize.disconnect();
  }, []);
  useLayoutEffect(end, [active.id, active.turns.length]);
  useLayoutEffect(() => {
    if (following.current) end();
  }, [active.turns]);
  function open(id?: number) {
    chats.open(id);
    setQuery("");
    focus();
  }
  function draft(text: string, plan: boolean) {
    chats.edit({ draft: text, plan });
    focus();
  }
  const search = query.trim().toLowerCase();
  const visible = sessions.filter(
    (s) =>
      !search ||
      s.draft.toLowerCase().includes(search) ||
      s.turns.some(
        (t) =>
          t.question.toLowerCase().includes(search) ||
          t.answer.toLowerCase().includes(search),
      ),
  );
  const openTasks = tasks.filter((t) => !t.done);
  const selected: string[] = [];
  let length = 0;
  for (const task of openTasks.slice(0, 10)) {
    length += task.title.length + 14;
    if (length > 2700) break;
    selected.push((task.pinned ? "- [Priority] " : "- ") + task.title);
  }
  const count = selected.length;
  return (
    <>
      <section className="sessions" aria-label="Sessions">
        <header>
          <h2>Sessions</h2>
          <button className="primary" disabled={busy} onClick={() => open()}>
            New chat
          </button>
        </header>
        <input
          type="search"
          aria-label="Filter sessions"
          placeholder="Filter sessions…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <div className="history">
          {visible.map((s) => (
            <button
              key={s.id}
              disabled={busy && s.id !== active.id}
              aria-current={s.id === active.id ? "true" : undefined}
              onClick={() => open(s.id)}
            >
              <span>{sessionName(s)}</span>
              <code>
                {s.turns.length
                  ? s.turns.length +
                    " " +
                    (s.turns.length === 1 ? "turn" : "turns")
                  : "Draft"}
                {s.turns.length && s.draft.trim() ? " · Draft" : ""}
              </code>
            </button>
          ))}
          {!visible.length && <p>No matching chats</p>}
        </div>
        <div className="save-copy">
          <p>Saved copies exclude private reads.</p>
          <button
            className="action"
            disabled={
              busy ||
              !active.turns.some((t) => t.state === "complete" && !t.source)
            }
            onClick={archive}
          >
            Save chat
          </button>
        </div>
        <button
          className="action"
          disabled={busy || (!active.turns.length && !active.draft)}
          onClick={forget}
        >
          Delete chat
        </button>
      </section>
      <section className="conversation" aria-label="AI Assistant">
        <div
          className="feed"
          ref={feed}
          onScroll={(e) => {
            const el = e.currentTarget;
            following.current =
              el.scrollHeight - el.scrollTop - el.clientHeight < 32;
            setAway(!following.current);
          }}
        >
          <article className="session-status">
            <div
              className={"sphere" + (busy ? " thinking" : "")}
              aria-hidden="true"
            >
              <span>
                <img src="/assets/sphere.png" alt="" />
              </span>
            </div>
            <div>
              <h3>
                {busy
                  ? "Generating a reply"
                  : model
                    ? cloud
                      ? "SAN AI · Cloud chat"
                      : "Local assistant ready"
                    : status}
              </h3>
              <code>
                {model || "No model selected"} · Private reads need approval
              </code>
            </div>
            <b>{active.plan ? "Plan" : "Ask"} mode</b>
          </article>
          {!active.turns.length && (
            <div className="welcome">
              <h1>{model ? "What can I help with?" : "Connect to Ollama"}</h1>
              <p>
                {cloud
                  ? "Cloud chat sends your current message. Gmail and Notion summaries require approval."
                  : model
                    ? "Try “Show my unread emails”, “List my meetings today” or “Read my document”."
                    : "Start Ollama on your PC, then check the installed models in the desktop app."}
              </p>
              {!model ? (
                <button className="primary" onClick={models}>
                  Local models
                </button>
              ) : (
                <div>
                  {count > 0 && (
                    <button
                      className="action"
                      disabled={!!active.draft}
                      onClick={() =>
                        draft(
                          "Prioritize these open tasks and draft a plan for today.\n" +
                            selected.join("\n"),
                          true,
                        )
                      }
                    >
                      Plan {count} open {count === 1 ? "task" : "tasks"}
                    </button>
                  )}
                  <button
                    className="action"
                    disabled={!!active.draft}
                    onClick={() =>
                      draft(
                        "Break this goal into practical steps with time estimates.\n",
                        true,
                      )
                    }
                  >
                    Break down a goal
                  </button>
                  <button
                    className="action"
                    disabled={!!active.draft}
                    onClick={() =>
                      draft(
                        "Summarize these notes and list action items.\n",
                        false,
                      )
                    }
                  >
                    Summarize notes
                  </button>
                </div>
              )}
            </div>
          )}
          <div role="log" aria-label="Conversation">
            {active.turns.map((turn, i) => (
              <Reply
                key={active.id + "-" + i}
                turn={turn}
                save={save}
                restore={
                  busy || active.draft
                    ? undefined
                    : () => draft(turn.question, turn.plan)
                }
              />
            ))}
          </div>
        </div>
        {away && (
          <button className="action latest" onClick={end}>
            ↓ Latest
          </button>
        )}
      </section>
    </>
  );
}
