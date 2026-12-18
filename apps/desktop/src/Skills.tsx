import { useState, useRef, useEffect } from "react";
import * as api from "./bridge";
import "./skills.css";

const actions = {
  draft: "Save an unsent draft",
  mark_read: "Mark as read",
  mark_unread: "Mark as unread",
  star: "Star message",
  unstar: "Remove star",
  append: "Append a paragraph",
  todo: "Add a to-do",
  rename: "Rename a page",
} as const;
export type Action = keyof typeof actions;
const notion = (action: Action) =>
  ["append", "todo", "rename"].includes(action);
const all = Object.keys(actions) as Action[];
const service = (action: Action) => (notion(action) ? "Notion" : "Gmail");

// Only user-entered requests open the editor. No free-form text becomes a command.
export function requestedSkill(prompt: string): Action | undefined {
  const q = prompt.trim().toLowerCase();
  if (/\bnotion\b/.test(q)) {
    if (/\b(rename|retitle)\b/.test(q)) return "rename";
    if (/\b(add|create|append|insert|write|modify|update|edit)\b/.test(q))
      return /\b(task|todo|to-do)\b/.test(q) ? "todo" : "append";
  }
  if (/\b(gmail|mail|email|message|inbox)\b|#\d/.test(q)) {
    if (/\bmark\b/.test(q) && /\bunread\b/.test(q)) return "mark_unread";
    if (/\bmark\b/.test(q) && /\bread\b/.test(q)) return "mark_read";
    if (/\bunstar\b/.test(q)) return "unstar";
    if (/\bstar\b/.test(q)) return "star";
    if (/\bgmail\b/.test(q) && /\bdraft\b/.test(q)) return "draft";
  }
}
type Revision = { version: number; enabled: boolean };
export function Skills({
  initial,
  busy,
  say,
}: {
  initial?: Action;
  busy: boolean;
  say: (event: string) => void;
}) {
  const [action, choose] = useState<Action>(initial ?? "draft");
  const [versions, setVersions] = useState<Revision[]>([]);
  const current = versions.at(-1);
  const [enabled, setEnabled] = useState(true);
  const [error, fail] = useState("");
  useEffect(() => {
    let stale = false;
    if (!api.native) {
      setVersions([{ version: 1, enabled: true }]);
      return;
    }
    api
      .skillHistory(action)
      .then((items) => {
        if (!stale) {
          setVersions(items);
          setEnabled(items.at(-1)!.enabled);
        }
      })
      .catch(() => {
        if (!stale) fail("Cannot load script policy. Reopen Skills & Scripts.");
      });
    return () => {
      stale = true;
    };
  }, [action]);
  async function save() {
    if (!current || working || !api.native) return;
    setWorking(true);
    try {
      await api.skillSave(action, current.version, enabled);
      setVersions(await api.skillHistory(action));
      fail("");
    } catch {
      fail("Could not save this policy. Reopen Skills & Scripts.");
    } finally {
      setWorking(false);
    }
  }
  const [working, setWorking] = useState(false);
  return (
    <section className="skills">
      <aside>
        {["Gmail", "Notion"].map((s) => (
          <section key={s}>
            <h3>{s}</h3>
            {all
              .filter((a) => service(a) === s)
              .map((a) => (
                <button
                  key={a}
                  disabled={working}
                  aria-pressed={a === action}
                  onClick={() => {
                    if (action !== a) {
                      setVersions([]);
                      choose(a);
                      fail("");
                    }
                  }}
                >
                  {actions[a]}
                </button>
              ))}
          </section>
        ))}
      </aside>
      <div>
        {!current ? (
          <p>{error || "Loading policy…"}</p>
        ) : (
          <article>
            <code>
              {service(action)} · Script v{current.version}
            </code>
            <h2>{actions[action]}</h2>
            <p>
              {notion(action)
                ? "Search shared pages and select one result. Changes require the corresponding Notion capability."
                : "Enable Gmail changes when connecting Google. This script cannot send or delete messages."}
            </p>
            <details>
              <summary>Review script and policy</summary>
              <pre>
                {JSON.stringify(
                  {
                    service: service(action),
                    action,
                    policy: enabled ? "confirm_once" : "blocked",
                    targets: 1,
                    retries: 0,
                  },
                  null,
                  2,
                )}
              </pre>
              <label>
                <input
                  disabled={working}
                  type="checkbox"
                  checked={enabled}
                  onChange={(e) => setEnabled(e.target.checked)}
                />{" "}
                Allow manual runs with confirmation
              </label>
              <button
                className="action"
                disabled={!api.native || working || enabled === current.enabled}
                onClick={save}
              >
                Save new version
              </button>
              <h3>Version history</h3>
              {versions
                .slice()
                .reverse()
                .map((v) => (
                  <div key={v.version}>
                    v{v.version} · {v.enabled ? "Confirm once" : "Blocked"}{" "}
                    <button
                      className="action"
                      disabled={working || enabled === v.enabled}
                      onClick={() => setEnabled(v.enabled)}
                    >
                      Load v{v.version}
                    </button>
                  </div>
                ))}
              <p>
                Save a loaded version to restore it. The last 20 revisions stay
                on this device. Targets and message text are never saved here.
              </p>
            </details>
            {error && <p role="alert">{error}</p>}
            {enabled !== current.enabled ? (
              <p>Save or undo your policy change before running.</p>
            ) : current.enabled ? (
              <Runner
                key={action}
                version={current.version}
                action={action}
                busy={busy}
                working={working}
                setWorking={setWorking}
                say={say}
              />
            ) : (
              <p>This script is blocked by your policy.</p>
            )}
          </article>
        )}
      </div>
    </section>
  );
}

function Runner({
  version,
  action,
  busy,
  working,
  setWorking,
  say,
}: {
  version: number;
  action: Action;
  busy: boolean;
  working: boolean;
  setWorking: (b: boolean) => void;
  say: (e: string) => void;
}) {
  const [query, setQuery] = useState(""),
    [value, setValue] = useState(""),
    [status, setStatus] = useState("");
  const [targets, setTargets] = useState<
    { id: string | number; label: string }[]
  >([]);
  const [index, setIndex] = useState(-1);
  const target = targets[index];
  const page = notion(action),
    draft = action === "draft";
  const dialog = useRef<HTMLDialogElement>(null);
  const lock = useRef(false);
  useEffect(
    () => () => {
      if (page && api.native) void api.notionClear().catch(() => {});
    },
    [page],
  );
  async function run(task: () => Promise<void>) {
    if (lock.current || busy || working) return;
    setStatus("");
    lock.current = true;
    setWorking(true);
    try {
      await task();
    } catch (e) {
      setStatus(
        typeof e === "string"
          ? e
          : "Could not confirm the operation. Check the service before retrying.",
      );
    } finally {
      lock.current = false;
      setWorking(false);
    }
  }
  async function search() {
    setTargets([]);
    setIndex(-1);
    const hits = page
      ? (await api.notionSearch(query)).map((p) => ({
          id: p.key,
          label: p.title,
        }))
      : (await api.skillInbox()).map((m) => ({
          id: m.id,
          label: m.subject + " — " + m.sender,
        }));
    setTargets(hits);
    if (!hits.length) setStatus("No results found.");
  }
  async function execute() {
    dialog.current?.close();
    if (draft) await api.skillDraft(version, query.trim(), value);
    else {
      if (!target) return;
      setTargets([]);
      setIndex(-1);
      if (page) await api.skillPage(version, Number(target.id), action, value);
      else await api.skillLabel(version, String(target.id), action);
    }
    setQuery("");
    setValue("");
    setStatus(
      draft
        ? "Saved in Gmail Drafts. Nothing was sent."
        : "Change confirmed by " + service(action) + ".",
    );
    say(service(action) + " · " + actions[action] + " completed");
  }
  if (!api.native) return <p>Open the Windows app to run this script.</p>;
  return (
    <>
      <fieldset disabled={working || busy}>
        {(page || draft) && (
          <label>
            {draft ? "Subject" : "Page title to search"}
            <input
              value={query}
              maxLength={draft ? 160 : 100}
              onChange={(e) => {
                setQuery(e.target.value);
                setIndex(-1);
                setTargets([]);
              }}
            />
          </label>
        )}
        {!draft && (
          <button
            className="action"
            disabled={page && !query.trim()}
            onClick={() => run(search)}
          >
            {page ? "Search shared pages" : "Load five recent emails"}
          </button>
        )}
        {targets.map((t, i) => (
          <button
            key={t.id}
            aria-pressed={index === i}
            onClick={() => setIndex(i)}
          >
            <bdi>{t.label}</bdi>
          </button>
        ))}
        {(draft || page) && (
          <label>
            {draft
              ? "Draft body"
              : action === "rename"
                ? "New title"
                : "Text to add"}
            <textarea
              rows={5}
              value={value}
              maxLength={draft ? 12000 : action === "rename" ? 160 : 1800}
              onChange={(e) => setValue(e.target.value)}
            />
          </label>
        )}
        <button
          className="primary"
          disabled={
            (draft ? !query.trim() : !target) ||
            ((draft || page) && !value.trim())
          }
          onClick={() => dialog.current?.showModal()}
        >
          Review change
        </button>
      </fieldset>
      <dialog ref={dialog} aria-label="Review change">
        <section>
          <h2>
            {service(action)} · {actions[action]}
          </h2>
          <strong>
            <bdi>{draft ? query : target?.label}</bdi>
          </strong>
          {value && <pre>{value}</pre>}
          <p>Run once. No automatic retries.</p>
          <button className="action" onClick={() => dialog.current?.close()}>
            Cancel
          </button>
          <button
            className="primary"
            disabled={busy || working}
            onClick={() => run(execute)}
          >
            Confirm and run
          </button>
        </section>
      </dialog>
      <p role="status">{working ? "Working…" : status}</p>
    </>
  );
}
