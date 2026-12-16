import { useState, useEffect } from "react";
import * as api from "./bridge";
import type { Chats } from "./useChats";
import "./workspace.css";

function Filters({
  choices,
  selected,
  choose,
  query,
  search,
  placeholder,
}: {
  choices: string[];
  selected: string;
  choose: (s: string) => void;
  query: string;
  search: (s: string) => void;
  placeholder: string;
}) {
  return (
    <div className="filters">
      <input
        type="search"
        placeholder={placeholder}
        aria-label={placeholder}
        value={query}
        onChange={(e) => search(e.target.value)}
      />
      <div>
        {choices.map((choice) => (
          <button
            key={choice}
            aria-pressed={choice === selected}
            onClick={() => choose(choice)}
          >
            {choice}
          </button>
        ))}
      </div>
    </div>
  );
}

export function TaskList({
  tasks,
  toggle,
  edit,
}: {
  tasks: api.Task[];
  toggle: (t: api.Task) => void;
  edit: (t: api.Task) => void;
}) {
  const [filter, setFilter] = useState("All");
  const [query, setQuery] = useState("");
  const visible = tasks.filter(
    (t) =>
      t.title.toLowerCase().includes(query.trim().toLowerCase()) &&
      (filter === "All" ||
        (filter === "Pinned" ? t.pinned : (filter === "Done") === t.done)),
  );
  const open = tasks.filter((t) => !t.done);
  return (
    <>
      <p>
        {open.length} open · {tasks.length - open.length} done · Pin a task to
        put it first in your daily plan.
      </p>
      <Filters
        choices={["All", "Open", "Pinned", "Done"]}
        selected={filter}
        choose={setFilter}
        query={query}
        search={setQuery}
        placeholder="Search tasks"
      />
      <section className="list">
        {!visible.length && (
          <p>
            {!tasks.length
              ? "Use Create task to add your first item."
              : "No matching tasks."}
          </p>
        )}
        {visible.map((t) => (
          <div className="task-item" key={t.id}>
            <label>
              <input
                type="checkbox"
                checked={t.done}
                onChange={() => toggle(t)}
              />
              <span>{t.title}</span>
            </label>
            {t.pinned && <code>Pinned</code>}
            <button onClick={() => edit(t)} aria-label={"Edit " + t.title}>
              Edit
            </button>
          </div>
        ))}
      </section>
    </>
  );
}

function ChatReview({
  entry,
  open,
  busy,
}: {
  entry: api.Entry;
  open: (turns: api.SavedTurn[]) => void;
  busy: boolean;
}) {
  const [turns, setTurns] = useState<api.SavedTurn[]>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    api
      .readChat(entry.id)
      .then(setTurns)
      .catch(() => setFailed(true));
  }, [entry.id]);
  if (failed) return <p role="alert">Could not open this local copy.</p>;
  if (!turns) return <p>Loading conversation…</p>;
  return (
    <>
      <section className="review" tabIndex={0} aria-label="Saved conversation">
        {turns.map((turn, i) => (
          <div key={i}>
            <code>You · {turn.time}</code>
            <p>{turn.question}</p>
            <code>
              {turn.model} · {turn.plan ? "Plan" : "Ask"}
            </code>
            <p>{turn.answer}</p>
          </div>
        ))}
      </section>
      <p>Continue in a new session. The saved copy stays unchanged.</p>
      <button className="primary" disabled={busy} onClick={() => open(turns)}>
        Continue chat
      </button>
    </>
  );
}
export function MemoryCentre({
  chats,
  assistant,
  say,
}: {
  chats: Chats;
  assistant: () => void;
  say: (s: string) => void;
}) {
  const [entries, setEntries] = useState<api.Entry[]>();
  const [error, setError] = useState("");
  const [query, search] = useState("");
  const [filter, choose] = useState("All");
  const [note, setNote] = useState("");
  const [review, setReview] = useState<number>();
  const [confirm, setConfirm] = useState<number>();
  const [working, setWorking] = useState(false);
  function failure(e: unknown) {
    setError(
      typeof e === "string" ? e : "Could not access memory on this device.",
    );
  }
  function load() {
    return api.listMemories().then(setEntries).catch(failure);
  }
  useEffect(() => {
    void load();
  }, []);
  async function update(id?: number) {
    if (working) return;
    setError("");
    setWorking(true);
    try {
      if (id !== undefined) {
        await api.deleteMemory(id);
        say("Local copy deleted");
        setConfirm(undefined);
        setReview(undefined);
        setEntries((old) => old?.filter((e) => e.id !== id));
      } else {
        await api.saveMemory(note.trim(), null);
        setNote("");
        search("");
        choose("All");
        say("Note saved locally");
        await load();
      }
    } catch (e) {
      failure(e);
    } finally {
      setWorking(false);
    }
  }
  const visible = entries?.filter(
    (e) =>
      e.title.toLowerCase().includes(query.trim().toLowerCase()) &&
      (filter === "All" || e.chat === (filter === "Chats")),
  );
  const append = (text: string) =>
    [chats.active.draft, text].filter(Boolean).join("\n\n");
  return (
    <>
      <article className="note-editor">
        <header>
          <h3>Remember a note</h3>
          <code>On this device</code>
        </header>
        <p>
          Saved notes and chat copies are unencrypted. Notes reach Ollama only
          when you include them in a message and send it.
        </p>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void update();
          }}
        >
          <textarea
            required
            rows={3}
            maxLength={1200}
            aria-label="New memory"
            placeholder="A preference, project detail or reminder…"
            value={note}
            onChange={(e) => setNote(e.target.value)}
          />
          <header>
            <code>{note.length} / 1200</code>
            <button className="primary" disabled={working || !note.trim()}>
              Save note
            </button>
          </header>
        </form>
      </article>
      {error && <p role="alert">{error}</p>}
      <Filters
        choices={["All", "Chats", "Notes"]}
        selected={filter}
        choose={(v) => {
          setConfirm(undefined);
          choose(v);
        }}
        query={query}
        search={(v) => {
          setConfirm(undefined);
          search(v);
        }}
        placeholder="Search notes and chat names"
      />
      {!entries && !error && <p>Loading local memory…</p>}
      {visible?.length === 0 && (
        <p>
          {entries?.length
            ? "No matches."
            : "Save a note here or use Save chat in AI Assistant."}
        </p>
      )}
      {visible?.map((entry) => (
        <article key={entry.id} className="saved">
          <header>
            <code>
              {entry.chat ? "Saved chat" : "Note"} ·{" "}
              {new Date(entry.created).toLocaleString()}
            </code>
            <button onClick={() => setConfirm(entry.id)}>Delete</button>
          </header>
          <div className="entry-title">{entry.title}</div>
          {confirm === entry.id ? (
            <div className="delete-confirm">
              <p>
                Delete this saved {entry.chat ? "chat" : "note"} from this
                device? Open sessions and drafts will remain.
              </p>
              <button disabled={working} onClick={() => setConfirm(undefined)}>
                Cancel
              </button>
              <button
                className="action"
                disabled={working}
                onClick={() => update(entry.id)}
              >
                Confirm delete
              </button>
            </div>
          ) : entry.chat ? (
            <>
              <button
                className="action"
                aria-expanded={review === entry.id}
                onClick={() =>
                  setReview(review === entry.id ? undefined : entry.id)
                }
              >
                {review === entry.id ? "Hide conversation" : "Review chat"}
              </button>
              {review === entry.id && (
                <ChatReview
                  entry={entry}
                  busy={chats.busy}
                  open={(turns) => {
                    chats.restore(turns);
                    assistant();
                  }}
                />
              )}
            </>
          ) : append(entry.title).length > 2800 ? (
            <p>Shorten your current draft to make room for this note.</p>
          ) : (
            <button
              className="action"
              disabled={chats.busy}
              onClick={() => {
                chats.edit({ draft: append(entry.title) });
                assistant();
              }}
            >
              Add to draft
            </button>
          )}
        </article>
      ))}
    </>
  );
}
