import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { native, tasks, type Task } from "./bridge";
import "./scheduler.css";
import {
  BriefingOptions,
  BriefingView,
  describe,
  useBriefing,
  type BriefingProps,
  type Sources,
  type Session,
} from "./Briefing";

type Cadence = "once" | "daily" | "launch";
const names: Record<Cadence, string> = {
  once: "Once",
  daily: "Daily",
  launch: "On app launch",
};
type Schedule = {
  id: number;
  title: string;
  cadence: Cadence;
  next: string | null;
  enabled: boolean;
  approval: boolean;
  recover: boolean;
  briefing?: Sources | null;
};
const results = {
  pending: "Needs approval",
  created: "Task created",
  approved: "Approved · task created",
  rejected: "Rejected",
  skipped: "Skipped",
  cancelled: "Cancelled",
};
type Run = {
  id: number;
  schedule: number;
  due: string;
  updated: string;
  outcome: keyof typeof results;
  late: boolean;
  omitted: number;
  briefing?: "opened" | "ready" | "partial" | null;
};
type Board = { schedules: Schedule[]; runs: Run[]; paused: boolean };

export function useScheduler(setTasks: (tasks: Task[]) => void) {
  const [board, setBoard] = useState<Board>();
  const [failed, setFailed] = useState(false);
  const [error, setError] = useState("");
  const [working, setWorking] = useState(false);
  const sequence = useRef(0);
  const read = useCallback(
    async (changed = false) => {
      if (!native) return;
      const request = ++sequence.current;
      try {
        const [value, failed] =
          await invoke<[Board, boolean]>("schedule_board");
        if (request !== sequence.current) return;
        setBoard(value);
        setFailed(failed);
        if (changed) {
          const next = await tasks();
          if (request === sequence.current) setTasks(next);
        }
      } catch {
        if (request === sequence.current) setFailed(true);
      }
    },
    [setTasks],
  );
  useEffect(() => {
    if (!native) return;
    let stopped = false;
    const sync = () => {
      if (!stopped) void read(true);
    };
    const listening = listen("schedule-changed", sync)
      .then((off) => {
        if (stopped) off();
        else sync();
        return off;
      })
      .catch(() => undefined);
    void read();
    window.addEventListener("focus", sync);
    return () => {
      stopped = true;
      window.removeEventListener("focus", sync);
      void listening.then((off) => off?.());
    };
  }, [read]);
  async function perform(command: string, args: Record<string, unknown> = {}) {
    if (working) return false;
    setWorking(true);
    setError("");
    try {
      await invoke(command, args);
      if (command !== "hide_to_tray") await read(true);
      return true;
    } catch (e) {
      setError(
        typeof e === "string"
          ? e
          : "The desktop action failed. Check your schedule and try again.",
      );
      return false;
    } finally {
      setWorking(false);
    }
  }
  const pending = board?.runs.filter((r) => r.outcome === "pending") ?? [];
  const active =
    board?.schedules.filter((s) => s.enabled && s.next).length ?? 0;
  return { board, failed, working, error, perform, read, pending, active };
}
type Engine = ReturnType<typeof useScheduler>;

function inFiveMinutes() {
  const d = new Date(Date.now() + 300000);
  return new Date(d.getTime() - d.getTimezoneOffset() * 60000)
    .toISOString()
    .slice(0, 16);
}
function ScheduleForm({
  engine,
  session,
  brief,
  setBrief,
}: {
  engine: Engine;
  session: Session;
  brief: boolean;
  setBrief: (value: boolean) => void;
}) {
  const [title, setTitle] = useState("");
  const [cadence, setCadence] = useState<Cadence>("daily");
  const [first, setFirst] = useState(inFiveMinutes);
  const [approval, setApproval] = useState(true);
  const [recover, setRecover] = useState(true);
  const [saved, setSaved] = useState(false);
  const blocked = engine.working || session.loading;
  const locked = (!brief && !title.trim()) || blocked || !engine.board;
  return (
    <form
      className="schedule-form"
      onChange={() => setSaved(false)}
      onSubmit={async (e) => {
        e.preventDefault();
        if (locked) return;
        const ok = await engine.perform("add_schedule", {
          input: {
            title: brief ? "Daily briefing" : title.trim(),
            ...(brief ? { briefing: session.sources } : {}),
            cadence,
            first: cadence === "launch" ? "" : first,
            approval: brief || approval,
            recover,
          },
        });
        if (ok) {
          setSaved(true);
          if (!brief) {
            setTitle("");
            setApproval(true);
          }
        }
      }}
    >
      <div className="cadence" role="group" aria-label="Workflow type">
        <button
          type="button"
          aria-pressed={!brief}
          disabled={blocked}
          onClick={() => {
            setSaved(false);
            setBrief(false);
          }}
        >
          Local task
        </button>
        <button
          type="button"
          aria-pressed={brief}
          disabled={blocked}
          onClick={() => {
            setSaved(false);
            setBrief(true);
          }}
        >
          Daily briefing
        </button>
      </div>
      <div className="schedule-source">
        <header>
          <h2>{brief ? "Choose sources" : "Schedule a task"}</h2>
          <code>Local time</code>
        </header>
        {brief ? (
          <BriefingOptions session={session} blocked={blocked} />
        ) : (
          <label>
            Task title
            <input
              required
              value={title}
              maxLength={240}
              placeholder="Review project notes"
              onChange={(e) => setTitle(e.target.value)}
            />
          </label>
        )}
      </div>
      <div className="schedule-timing">
        {brief && <h2>Schedule for later</h2>}
        <div className="cadence" role="group" aria-label="Repeat">
          {(Object.keys(names) as Cadence[]).map((value) => (
            <button
              type="button"
              key={value}
              aria-pressed={value === cadence}
              onClick={() => {
                setCadence(value);
                setSaved(false);
              }}
            >
              {names[value]}
            </button>
          ))}
        </div>
        {cadence !== "launch" ? (
          <>
            <label>
              First run
              <input
                type="datetime-local"
                required
                value={first}
                onChange={(e) => setFirst(e.target.value)}
              />
            </label>
            <label>
              Missed runs
              <select
                value={recover ? "latest" : "skip"}
                onChange={(e) => setRecover(e.target.value === "latest")}
              >
                <option value="latest">Catch up once with the latest</option>
                <option value="skip">Skip missed runs</option>
              </select>
            </label>
          </>
        ) : (
          <p>
            Runs on the next SAN AI process start, at most once per local day.
            Restoring from the tray keeps the same process.
          </p>
        )}
        {brief ? (
          <p>
            Each run waits in the approval queue. Google is read only when you
            approve. A new request replaces an older waiting one.
          </p>
        ) : (
          <>
            <label className="check-row">
              <input
                type="checkbox"
                checked={approval}
                onChange={(e) => setApproval(e.target.checked)}
              />
              Ask before creating each task
            </label>
            <p>
              {approval
                ? "Review each occurrence in the approval queue."
                : "This schedule will add tasks automatically, even while SAN AI is in the tray."}
            </p>
          </>
        )}
        <button className="primary" disabled={locked}>
          {brief
            ? "Schedule briefing"
            : approval
              ? "Save schedule"
              : "Allow automatic tasks"}
        </button>
        {saved && <p role="status">Schedule saved on this device.</p>}
      </div>
    </form>
  );
}
export function Startup() {
  const [enabled, setEnabled] = useState<boolean>();
  const [error, setError] = useState("");
  const [changing, setChanging] = useState(false);
  async function check(value: boolean | null) {
    setChanging(true);
    setError("");
    try {
      setEnabled(await invoke<boolean>("startup", { enabled: value }));
    } catch {
      setError("Could not check or change Windows startup.");
    } finally {
      setChanging(false);
    }
  }
  useEffect(() => {
    if (native) void check(null);
  }, []);
  if (!native) return <p>Startup settings require the Windows app.</p>;
  return (
    <article className="startup">
      <label className="check-row">
        <input
          type="checkbox"
          checked={enabled === true}
          disabled={changing || enabled === undefined}
          onChange={(e) => check(e.target.checked)}
        />
        Start SAN AI in the tray at Windows sign-in
      </label>
      <p>
        Keep this EXE in a permanent folder. Turn startup off before moving it.
        Open SAN AI from the tray or launch it again.
      </p>
      {error && (
        <p role="alert">
          {error} <button onClick={() => check(null)}>Retry</button>
        </p>
      )}
    </article>
  );
}
export function Studio({
  engine,
  settings,
  logs,
  brief,
  setBrief,
  ...actions
}: BriefingProps & {
  brief: boolean;
  setBrief: (v: boolean) => void;
  engine: Engine;
  settings: () => void;
  logs: () => void;
}) {
  const { board, failed, pending, working, perform } = engine;
  const [remove, setRemove] = useState<number>();
  const session = useBriefing();
  const locked = working || session.loading;
  async function review(sources: Sources, id: number) {
    setBrief(true);
    await session.open(sources, id);
    await engine.read();
  }
  if (!native)
    return (
      <article>
        <h2>Local task scheduling</h2>
        <p>
          Open the Windows app to schedule tasks, review approvals and run SAN
          AI in the tray.
        </p>
      </article>
    );
  return (
    <>
      <div className="engine-strip">
        <h3>
          <i />
          {failed
            ? "Check scheduler"
            : !board
              ? "Connecting…"
              : board.paused
                ? "Paused"
                : engine.active + " active · " + pending.length + " waiting"}
        </h3>
        <div>
          <button onClick={settings}>Startup settings</button>
          <button onClick={logs}>Run history</button>
          <button
            className="action"
            disabled={working}
            onClick={() => perform("hide_to_tray")}
          >
            Send to tray
          </button>
          {board && (
            <button
              className="action"
              disabled={working}
              onClick={() => perform("pause_all", { paused: !board.paused })}
            >
              {board.paused ? "Resume all" : "Pause all"}
            </button>
          )}
        </div>
      </div>
      <p>
        Send to tray to keep schedules running. Closing the app stops the
        worker. Timed schedules check for missed runs on restart or wake.
      </p>
      {board?.paused && (
        <p className="schedule-warning">
          All schedules are paused. On resume, each timed schedule follows its
          missed-run setting. Individually paused schedules stay paused.
        </p>
      )}
      {failed && (
        <p role="alert">
          Scheduler unavailable or retrying.{" "}
          <button className="action" onClick={() => engine.read(true)}>
            Refresh
          </button>
        </p>
      )}
      {engine.error && <p role="alert">{engine.error}</p>}
      {(session.current || session.loading || session.problem) && (
        <div ref={session.anchor}>
          {session.loading && <p role="status">Preparing your briefing…</p>}
          {session.problem && <p role="alert">{session.problem}</p>}
          {session.current && <BriefingView session={session} {...actions} />}
        </div>
      )}
      {pending.length > 0 && (
        <section className="approval-queue">
          <h2>Approval queue</h2>
          {pending.map((run) => {
            const item = board?.schedules.find((s) => s.id === run.schedule);
            return (
              <article key={run.id}>
                <div>
                  <code>
                    #{run.schedule} · {run.due} {run.late ? "· Recovered" : ""}
                  </code>
                  {item?.briefing ? (
                    <>
                      <h3>Daily briefing · Current data</h3>
                      <p>Allow once · Up to {describe(item.briefing)}.</p>
                    </>
                  ) : (
                    <h3>Create task · {item?.title}</h3>
                  )}
                </div>
                <div>
                  <button
                    disabled={locked}
                    onClick={() =>
                      perform("decide_run", { id: run.id, approve: false })
                    }
                  >
                    Reject
                  </button>
                  <button
                    className="primary"
                    disabled={!item?.enabled || board?.paused || locked}
                    onClick={() =>
                      item?.briefing
                        ? review(item.briefing, run.id)
                        : perform("decide_run", { id: run.id, approve: true })
                    }
                  >
                    {item?.briefing ? "Approve & open" : "Approve"}
                  </button>
                </div>
              </article>
            );
          })}
        </section>
      )}
      <div className={brief ? "studio-grid studio-brief" : "studio-grid"}>
        <ScheduleForm
          engine={engine}
          session={session}
          brief={brief}
          setBrief={setBrief}
        />
        <section className="schedules">
          <header>
            <h2>Schedules</h2>
            <code>{board?.schedules.length ?? 0} total</code>
          </header>
          {board && !board.schedules.length && (
            <p>
              No schedules yet. Choose a local task or a daily briefing to get
              started.
            </p>
          )}
          {board?.schedules.map((s) => (
            <article key={s.id}>
              <header>
                <code>
                  #{s.id} · {names[s.cadence]}
                </code>
                <strong>
                  {!s.next
                    ? "Finished"
                    : !s.enabled || board.paused
                      ? "Paused"
                      : s.approval
                        ? "Approval required"
                        : "Automatic"}
                </strong>
              </header>
              <h3>{s.title}</h3>
              {s.briefing && <p>Up to {describe(s.briefing)}.</p>}
              {s.next && (
                <p>
                  {s.cadence === "launch"
                    ? "Next launch from " + s.next.slice(0, 10)
                    : "Next · " +
                      s.next +
                      " · " +
                      (s.recover ? "Catch up" : "Skip missed")}
                </p>
              )}
              {remove === s.id ? (
                <div>
                  <p>
                    Remove this schedule and cancel its pending approvals?
                    Created tasks will stay.
                  </p>
                  <button onClick={() => setRemove(undefined)}>Cancel</button>
                  <button
                    className="action"
                    disabled={working}
                    onClick={() =>
                      perform("change_schedule", { id: s.id, action: "remove" })
                    }
                  >
                    Confirm removal
                  </button>
                </div>
              ) : (
                <div>
                  {s.next && (
                    <button
                      className="action"
                      disabled={working}
                      onClick={() =>
                        perform("change_schedule", {
                          id: s.id,
                          action: s.enabled ? "pause" : "resume",
                        })
                      }
                    >
                      {s.enabled ? "Pause" : "Resume"}
                    </button>
                  )}
                  <button disabled={working} onClick={() => setRemove(s.id)}>
                    Remove
                  </button>
                </div>
              )}
            </article>
          ))}
        </section>
      </div>
    </>
  );
}
export function History({ engine }: { engine: Engine }) {
  if (!native) return null;
  return (
    <section className="run-list">
      <h2>Schedule history</h2>
      <p>
        The latest 100 occurrences and all pending approvals. Times follow the
        laptop clock. Task titles are excluded.
      </p>
      {engine.failed && <p role="alert">Could not refresh scheduler status.</p>}
      {engine.board?.runs.length === 0 && <p>No scheduled runs yet.</p>}
      {engine.board?.runs.map((run) => (
        <article key={run.id}>
          <header>
            <h3>
              Schedule #{run.schedule} ·{" "}
              {run.briefing
                ? {
                    opened: "Briefing opened",
                    ready: "Briefing ready",
                    partial: "Partial briefing",
                  }[run.briefing]
                : results[run.outcome]}
            </h3>
            <code>Updated {run.updated}</code>
          </header>
          <p>
            Due {run.due}
            {run.late ? " · Late" : ""}
            {run.omitted
              ? " · " + run.omitted + " older occurrences skipped"
              : ""}
          </p>
        </article>
      ))}
    </section>
  );
}
