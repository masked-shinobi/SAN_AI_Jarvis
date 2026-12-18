import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import * as api from "./bridge";
import "./haveloc.css";

export function HavelocPanel({
  busy,
  say,
}: {
  busy: boolean;
  say: (event: string) => void;
}) {
  const [state, setState] = useState<api.PlacementStatus>();
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  const [review, setReview] = useState<{ index: number; checkedAt: number }>();
  const dialog = useRef<HTMLDialogElement>(null);
  const lock = useRef(false);
  const refresh = () => api.havelocStatus().then(setState);
  useEffect(() => {
    if (!api.native) return;
    let mounted = true;
    const read = () =>
      api
        .havelocStatus()
        .then((s) => {
          if (mounted) setState(s);
        })
        .catch(() => {
          if (mounted) setError("Haveloc unavailable.");
        });
    void read();
    const unsubscribe = listen("haveloc-changed", read);
    return () => {
      mounted = false;
      void unsubscribe.then((fn) => fn());
    };
  }, []);
  async function run(fn: () => Promise<unknown>) {
    if (lock.current || busy) return;
    lock.current = true;
    setWorking(true);
    setError("");
    try {
      await fn();
      await refresh();
    } catch (e) {
      setError(typeof e === "string" ? e : "Haveloc operation unavailable.");
      await refresh().catch(() => {});
    } finally {
      lock.current = false;
      setWorking(false);
    }
  }
  const report = state?.report;
  const target =
    review === undefined || report?.checked_at !== review.checkedAt
      ? undefined
      : report?.snapshot.open[review.index];
  return (
    <section className="placement-panel">
      <div className="connector-heading">
        <div>
          <h2>Haveloc placements</h2>
          <code>MCP · Local browser · Read only</code>
        </div>
      </div>
      {!api.native ? (
        <p>Open the Windows desktop app to connect Haveloc.</p>
      ) : (
        <>
          <p>
            Check eligible jobs, notices and tracker updates. Your browser
            session stays on this PC.
          </p>
          <fieldset disabled={working || busy || !state || state.checking}>
            <div className="placement-actions">
              <button
                className="action"
                disabled={state?.browser_open}
                onClick={() => run(api.havelocDriver)}
              >
                {state?.configured
                  ? "Change Edge WebDriver"
                  : "Choose Edge WebDriver"}
              </button>
              <button
                className="primary"
                disabled={!state?.configured || state.browser_open}
                onClick={() => run(api.havelocLogin)}
              >
                Open sign-in browser
              </button>
              {state?.browser_open && (
                <>
                  <button
                    className="primary"
                    onClick={() => run(() => api.havelocFinish(true))}
                  >
                    Finish sign-in
                  </button>
                  <button
                    className="action"
                    onClick={() => run(() => api.havelocFinish(false))}
                  >
                    Close browser
                  </button>
                </>
              )}
            </div>
            <p role="status">
              {!state
                ? "Checking setup…"
                : state.checking
                  ? "A Haveloc check is running."
                  : state.browser_open
                    ? "Browser active. Complete sign-in or application review there."
                    : state.confirmed
                      ? "Last sign-in verified."
                      : "Sign in to verify your session."}
            </p>
            <p className="placement-muted">
              One-time setup requires the official matching Microsoft Edge
              WebDriver executable. Sign in yourself, including any
              verification. No password is entered into SAN AI.
            </p>
            <div className="placement-actions">
              <button
                className="primary"
                disabled={!state?.configured || state.browser_open}
                onClick={() =>
                  run(async () => {
                    await api.havelocCheck();
                    say("Haveloc placement check completed");
                  })
                }
              >
                Check now
              </button>
              <label>
                <input
                  type="checkbox"
                  checked={!!state?.enabled}
                  disabled={!state?.confirmed || state.browser_open}
                  onChange={(e) =>
                    run(() => api.havelocSchedule(e.target.checked))
                  }
                />{" "}
                Check daily at 9 AM &amp; 6 PM IST
              </label>
            </div>
            <p className="placement-muted">
              Keep SAN AI running or in the tray. If a scheduled check is
              missed, the latest occurrence runs after restart. Checks pause
              when login expires.
            </p>
            <div className="placement-actions">
              <button className="action" onClick={() => run(api.havelocResume)}>
                Choose latest PDF resume
              </button>
              <span>{state?.resume ?? "No resume selected"}</span>
            </div>
            <p className="placement-muted">
              Resume selection is local for this app session. Review opens the
              actual job in Edge. Upload and submission are completed there by
              you.
            </p>
          </fieldset>
          {(error || state?.error) && (
            <p role="alert">{error || state?.error}</p>
          )}
          {report && (
            <>
              <div className="placement-summary">
                <strong>
                  Last checked{" "}
                  {new Date(report.checked_at * 1000).toLocaleString()}
                </strong>
                <span>
                  {report.snapshot.open_ok
                    ? report.snapshot.open.length + " open"
                    : "Open jobs unavailable"}{" "}
                  ·{" "}
                  {report.snapshot.jobs_ok
                    ? report.new_jobs.length + " unreviewed job updates"
                    : "Jobs unavailable"}{" "}
                  ·{" "}
                  {report.snapshot.notices_ok
                    ? report.new_notices.length + " unreviewed notices"
                    : "Notices unavailable"}{" "}
                  ·{" "}
                  {report.snapshot.tracker_ok
                    ? report.tracker_changes.length +
                      " unreviewed tracker changes"
                    : "Tracker unavailable"}
                </span>
              </div>
              <button
                className="action"
                disabled={working || busy || state?.checking}
                onClick={() => run(api.havelocAcknowledge)}
              >
                Mark updates reviewed
              </button>
              {report.first_check && (
                <p>
                  Initial baseline recorded. Future checks will show changes.
                  Recent notices are shown below.
                </p>
              )}
              <h3>Open eligible jobs</h3>
              {!report.snapshot.open_ok ? (
                <p>Open jobs could not be verified.</p>
              ) : (
                !report.snapshot.open.length && (
                  <p>No eligible unapplied jobs open at the last check.</p>
                )
              )}
              {report.snapshot.open.map((job, i) => (
                <article key={i} className="placement-item">
                  <strong>
                    {job.priority >= 2 && (
                      <span className="placement-priority">
                        High priority ·{" "}
                      </span>
                    )}
                    {job.company} — {job.title}
                  </strong>
                  <span>
                    {job.salary} · {job.kind} · {job.stipend}
                  </span>
                  <span>Deadline {job.deadline}</span>
                  <button
                    className="action"
                    disabled={
                      working ||
                      busy ||
                      state?.checking ||
                      state?.browser_open ||
                      !state?.resume
                    }
                    onClick={() => {
                      setReview({ index: i, checkedAt: report.checked_at });
                      dialog.current?.showModal();
                    }}
                  >
                    Review application
                  </button>
                </article>
              ))}
              <h3>
                {report.first_check
                  ? "Recent eligible jobs"
                  : "New or changed eligible jobs"}
              </h3>
              {(report.first_check
                ? report.snapshot.jobs
                : report.new_jobs
              ).map((j, i) => (
                <article className="placement-item" key={i}>
                  <strong>
                    {j.priority >= 2 && (
                      <span className="placement-priority">
                        High priority ·{" "}
                      </span>
                    )}
                    {j.company} — {j.title}
                  </strong>
                  <span>
                    {j.salary} · {j.status} · {j.deadline}
                  </span>
                </article>
              ))}
              <h3>Notices</h3>
              {[
                ...report.new_notices,
                ...report.snapshot.notices.filter(
                  (n) =>
                    !report.new_notices.some(
                      (x) =>
                        x.title === n.title &&
                        x.sender === n.sender &&
                        x.body === n.body,
                    ),
                ),
              ].map((n, i) => (
                <details className="placement-item" key={i}>
                  <summary>
                    {n.title}{" "}
                    {report.new_notices.some(
                      (x) => x.title === n.title && x.body === n.body,
                    )
                      ? " · New"
                      : ""}
                  </summary>
                  <small>
                    {n.sender} · {n.category} · {n.time}
                  </small>
                  <p>{n.body}</p>
                </details>
              ))}
              <h3>Job tracker</h3>
              {!report.snapshot.tracker_ok ? (
                <p>Tracker could not be verified.</p>
              ) : (
                !report.tracker_changes.length && (
                  <p>No unreviewed tracker changes in this check.</p>
                )
              )}
              {report.tracker_changes.map((t, i) => (
                <article className="placement-item" key={i}>
                  <strong>
                    {t.company} — {t.title}
                  </strong>
                  <span>{t.status}</span>
                  <span>{t.rounds.join(" · ")}</span>
                </article>
              ))}
              <details>
                <summary>
                  All captured tracker applications (
                  {report.snapshot.tracker.length})
                </summary>
                {report.snapshot.tracker.map((t, i) => (
                  <article className="placement-item" key={i}>
                    <strong>
                      {t.company} — {t.title}
                    </strong>
                    <span>
                      {t.status} · {t.applied}
                    </span>
                    <span>{t.rounds.join(" · ")}</span>
                  </article>
                ))}
              </details>
              {report.snapshot.limitations.map((text, i) => (
                <p className="placement-muted" key={i}>
                  {text}
                </p>
              ))}
            </>
          )}
          <dialog ref={dialog} aria-label="Review Haveloc application">
            <section>
              <h2>Review application</h2>
              {target && (
                <>
                  <p>
                    {target.company} — {target.title}
                  </p>
                  <p>Selected resume: {state?.resume}</p>
                  <p>
                    Open the verified job and review the requirements in Edge.
                    SAN AI will not submit a form or upload your PDF
                    automatically in this preview.
                  </p>
                </>
              )}
              <button
                className="action"
                onClick={() => dialog.current?.close()}
              >
                Cancel
              </button>
              <button
                className="primary"
                disabled={working || !target || review === undefined}
                onClick={() => {
                  dialog.current?.close();
                  if (review !== undefined)
                    void run(() =>
                      api.havelocReview(review.index, review.checkedAt),
                    );
                }}
              >
                Open job for review
              </button>
            </section>
          </dialog>
        </>
      )}
    </section>
  );
}
