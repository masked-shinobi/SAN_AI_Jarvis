import { useEffect, useRef, useState, ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { listen } from "@tauri-apps/api/event";
import "@fontsource-variable/inter";
import "@fontsource/jetbrains-mono/latin-400.css";
import "./style.css";
import * as api from "./bridge";
import { TaskList, MemoryCentre } from "./Workspace";
import { History, Startup, Studio, useScheduler } from "./Scheduler";
import { Integrations } from "./Integrations";
import { Assistant } from "./Assistant";
import { Router, initialRoute, type Route } from "./Router";
import { Skills, requestedSkill, type Action } from "./Skills";
import { useChats, isIntroduction, utility } from "./useChats";
import type { Task, Metrics } from "./bridge";

const pages = [
  ["home", "Command Centre"],
  ["assistant", "AI Assistant"],
  ["tasks", "Tasks"],
  ["workflows", "Automation Studio"],
  ["integrations", "Integrations"],
  ["scripts", "Skills & Scripts"],
  ["memory", "Memory Centre"],
  ["logs", "Activity & Logs"],
  ["monitor", "System Monitor"],
  ["settings", "Settings"],
] as const;
const icon = (name: string) => <img src={"/assets/" + name + ".svg"} alt="" />;
const label = (key: string) => pages.find((p) => p[0] === key)?.[1] ?? key;
const gib = (n: number) => (n / 2 ** 30).toFixed(1);
function Dialog({
  title,
  close,
  children,
}: {
  title: string;
  close: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const node = ref.current!;
    node.showModal();
    node.querySelector("input")?.focus();
    return () => node.close();
  }, []);
  return (
    <dialog
      ref={ref}
      onCancel={close}
      aria-label={title}
      onClick={(e) => {
        if (e.target === ref.current) close();
      }}
    >
      <section>
        <header>
          <h2>{title}</h2>
          <button aria-label="Close dialog" onClick={close}>
            {icon("close")}
          </button>
        </header>
        {children}
      </section>
    </dialog>
  );
}
function App() {
  const [screen, setScreen] = useState("home"),
    [modal, setModal] = useState(""),
    [filter, setFilter] = useState("");
  const [collapsed, setCollapsed] = useState(
    localStorage.getItem("compact") === "true",
  );
  const [eco, setEco] = useState(localStorage.getItem("eco") === "true");
  const [name, setName] = useState(localStorage.getItem("name") || "");
  const [tasks, setTasks] = useState<Task[]>([]),
    [title, setTitle] = useState(""),
    [error, setError] = useState("");
  const [editing, setEditing] = useState<Task>();
  const [pinned, setPinned] = useState(false);
  const [copyName, setCopyName] = useState("");
  const [saving, setSaving] = useState(false);
  const [stats, setStats] = useState<Metrics>(),
    [time, setTime] = useState(new Date());
  const [events, setEvents] = useState<string[]>([]);
  const [models, setModels] = useState<string[]>([]),
    [model, setModel] = useState(""),
    [status, setStatus] = useState(
      api.native ? "Checking Ollama…" : "Browser preview",
    );
  const chats = useChats();
  const [skill, setSkill] = useState<Action>();
  const [route, setRoute] = useState<Route>(initialRoute);
  const cloud = route.mode !== "Local";
  const selected = cloud ? route.mode + " · OpenRouter" : model;
  const engine = useScheduler(setTasks);
  const [summarizing, setSummarizing] = useState(false);
  const [briefing, setBriefing] = useState(false);
  const [placementAlert, setPlacementAlert] = useState(0);
  useEffect(() => {
    if (!api.native) return;
    const off = listen("haveloc-changed", () => {
      void api
        .havelocStatus()
        .then((s) => {
          const r = s.report;
          setPlacementAlert(
            s.error
              ? 1
              : r
                ? r.new_notices.length +
                  r.new_jobs.length +
                  r.tracker_changes.length
                : 0,
          );
          setEvents((old) =>
            [
              new Date().toLocaleTimeString() +
                "   Haveloc check " +
                (s.error ? "needs attention" : "completed"),
              ...old,
            ].slice(0, 80),
          );
        })
        .catch(() => {});
    });
    return () => {
      void off.then((fn) => fn()).catch(() => {});
    };
  }, []);
  const [connector, setConnector] = useState<
    "local" | "google" | "notion" | "haveloc"
  >("local");
  const busy = chats.busy || summarizing;
  const {
    active: { draft: prompt, plan },
  } = chats;
  const setPrompt = (draft: string) => chats.edit({ draft });
  const setPlan = (plan: boolean) => chats.edit({ plan });
  const [panel, setPanel] = useState(false);
  const [live, setLive] = useState(() => window.innerWidth >= 1180);
  useEffect(() => {
    const wide = window.matchMedia("(min-width:1180px)");
    const resize = () => setLive(wide.matches);
    wide.addEventListener("change", resize);
    return () => wide.removeEventListener("change", resize);
  }, []);
  const inChat = screen === "assistant";
  const inspector = inChat ? live : panel;
  const setInspector = inChat ? setLive : setPanel;
  const input = useRef<HTMLTextAreaElement>(null);
  function focusComposer() {
    setError("");
    input.current?.focus();
  }
  const openCount = tasks.filter((t) => !t.done).length;
  const say = (event: string) =>
    setEvents((old) =>
      [new Date().toLocaleTimeString() + "   " + event, ...old].slice(0, 80),
    );
  const fail = (reason: unknown) =>
    setError(
      typeof reason === "string"
        ? reason
        : "Could not save this change locally.",
    );
  async function refresh() {
    if (!api.native) return;
    setStatus("Checking Ollama…");
    try {
      const found = await api.models();
      setModels(found);
      const prior = localStorage.getItem("model");
      setModel(found.find((m) => m === prior) || found[0] || "");
      setStatus(found.length ? "Ollama ready" : "No supported local models");
    } catch {
      setModels([]);
      setModel("");
      setStatus("Ollama offline");
    }
  }
  useEffect(() => {
    api.tasks().then(setTasks).catch(fail);
    refresh();
    const read = () => {
      if (!document.hidden) {
        setTime(new Date());
        if (api.native)
          api
            .metrics()
            .then(setStats)
            .catch(() => setStats(undefined));
      }
    };
    read();
    const id = setInterval(read, 5000);
    document.addEventListener("visibilitychange", read);
    const key = (e: KeyboardEvent) => {
      if (
        e.ctrlKey &&
        e.key.toLowerCase() === "k" &&
        !document.querySelector("dialog[open]")
      ) {
        e.preventDefault();
        setFilter("");
        setModal((old) => (old ? "" : "commands"));
      }
    };
    window.addEventListener("keydown", key);
    return () => {
      clearInterval(id);
      document.removeEventListener("visibilitychange", read);
      window.removeEventListener("keydown", key);
    };
  }, []);
  function navigate(key: string) {
    setModal("");
    setFilter("");
    if (key === "new") {
      setEditing(undefined);
      setError("");
      setTitle("");
      setModal("new");
      return;
    }
    setSkill(undefined);
    if (key === "briefing" || key === "workflows") {
      setBriefing(key === "briefing");
      key = "workflows";
    }
    if (key === "workflows" || key === "logs") void engine.read(true);
    setConnector("local");
    setScreen(key);
    if (key === "assistant") input.current?.focus();
  }
  function proposeTask(text: string) {
    setEditing(undefined);
    setError("");
    setTitle(
      text
        .trim()
        .replace(/\s+/g, " ")
        .slice(0, 240)
        .replace(/[\uD800-\uDBFF]$/, ""),
    );
    setModal("new");
  }
  async function change(task?: Task) {
    if (!task && !title.trim()) return;
    try {
      if (task) await api.toggle(task);
      else if (editing) await api.editTask(editing.id, title.trim(), pinned);
      else await api.add(title.trim());
      setEditing(undefined);
      setModal("");
      setTitle("");
      setError("");
      say(
        task
          ? task.done
            ? "Task reopened"
            : "Task completed"
          : "Task saved locally",
      );
      setTasks(await api.tasks());
    } catch (e) {
      fail(e);
    }
  }
  const routing = useRef(false);
  const [approval, setApproval] = useState<api.GoogleRead>();
  const draftNow = useRef(chats.active);
  draftNow.current = chats.active;
  function dismissRead() {
    if (approval) void api.discardRead(approval.id).catch(() => {});
    setApproval(undefined);
  }
  async function submit() {
    const draft = chats.active;
    if (!prompt.trim() || busy || routing.current || approval) return;
    setError("");
    routing.current = true;
    try {
      if (!draft.excerpt && !plan) {
        if (
          /(?:apply|application|resume)/i.test(prompt) &&
          /haveloc/i.test(prompt) &&
          !/(?:status|update|tracker)/i.test(prompt)
        ) {
          navigate("integrations");
          setConnector("haveloc");
          return;
        }
        const action = requestedSkill(prompt);
        if (action) {
          navigate("scripts");
          setSkill(action);
          return;
        }
      }
      if (api.native && !plan && !draft.excerpt && !utility(draft)) {
        const proposal = await api.route(
          prompt.trim(),
          draft.turns.at(-1)?.mailRef,
        );
        if (draftNow.current !== draft) {
          if (proposal?.kind === "google")
            void api.discardRead(proposal.id).catch(() => {});
          return;
        }
        if (proposal?.kind === "document" || proposal?.kind === "notion") {
          navigate("integrations");
          if (proposal.kind === "notion") setConnector("notion");
          return;
        }
        if (proposal?.kind === "google") {
          if (proposal.gmail) {
            setApproval({
              ...proposal,
              details: !proposal.preview,
              summary: cloud || (proposal.summary && !!model),
              cloudModel: cloud ? route.id : undefined,
            });
          } else if (proposal.summary && !model) {
            void api.discardRead(proposal.id).catch(() => {});
            setModal("models");
          } else setApproval(proposal);
          return;
        }
      }
      if (
        !model &&
        (!cloud || draft.excerpt) &&
        !isIntroduction(draft) &&
        !utility(draft)
      ) {
        setModal("models");
        return;
      }
      await respond();
    } catch (e) {
      fail(e);
    } finally {
      routing.current = false;
    }
  }
  async function respond(read?: api.GoogleRead) {
    setApproval(undefined);
    setScreen("assistant");
    say(
      read
        ? "Approved one Google read"
        : utility(chats.active)
          ? "Using a built-in skill"
          : isIntroduction(chats.active)
            ? "SAN AI introduction"
            : cloud && !chats.active.excerpt
              ? "Started OpenRouter reply"
              : "Started local reply · " + model,
    );
    try {
      await chats.send(model, read, route);
      say("Reply received");
    } catch (e) {
      fail(e);
      say("Reply interrupted");
    }
  }

  const commands = [
    ["new", "Create task"],
    ["briefing", "Daily briefing"],
    ...pages,
  ].filter((p) => p[1].toLowerCase().includes(filter.toLowerCase()));
  const date = time
    .toLocaleDateString("en-US", {
      weekday: "long",
      month: "short",
      day: "numeric",
      year: "numeric",
    })
    .replace(",", " ·");
  const greeting =
    time.getHours() < 12
      ? "Good morning"
      : time.getHours() < 18
        ? "Good afternoon"
        : "Good evening";
  const state = busy ? "Thinking" : eco ? "Eco" : "Standby";
  const activity = (
    <div className="activity">
      {events.length === 0 ? (
        <p>No activity this session.</p>
      ) : (
        events.map((e, i) => <p key={i}>{e}</p>)
      )}
    </div>
  );
  async function archive() {
    if (!copyName.trim() || saving || busy) return;
    const turns = chats.active.turns
      .filter((t) => t.state === "complete" && !t.source)
      .map(({ question, answer, time, model, plan }) => ({
        question,
        answer,
        time,
        model,
        plan,
      }));
    setSaving(true);
    try {
      await api.saveMemory(copyName.trim(), turns);
      setError("");
      say("Chat copy saved locally");
      setModal("");
      setScreen("memory");
    } catch (e) {
      fail(e);
    } finally {
      setSaving(false);
    }
  }
  const modelPanel = (
    <>
      {api.native && (
        <Router key={modal} route={route} change={setRoute} busy={busy} />
      )}
      <strong>Ollama · Local</strong>
      <p>
        {api.native
          ? status
          : "Local chat is available in the Windows desktop app."}
      </p>
      {models.map((m) => (
        <button
          className={"row " + (m === model ? "chosen" : "")}
          key={m}
          disabled={busy}
          onClick={() => {
            localStorage.setItem("model", m);
            setModel(m);
            setRoute({ ...route, mode: "Local" });
            setModal("");
          }}
        >
          {m}
          {m === model ? " ✓" : ""}
        </button>
      ))}
      {api.native && (
        <>
          <p>
            Start Ollama with a supported local Qwen, Gemma or Llama model
            installed.
          </p>
          <button className="action" disabled={busy} onClick={refresh}>
            Refresh models
          </button>
        </>
      )}
    </>
  );
  return (
    <div
      className={"app" + (collapsed ? " compact" : "") + (eco ? " eco" : "")}
    >
      <header className="bar" data-tauri-drag-region>
        <strong>
          <i /> SAN AI
        </strong>
        <code>v0.9.0</code>
        <span className="crumb">/　{label(screen)}</span>
        <button
          className="model"
          disabled={busy}
          onClick={() => setModal("models")}
        >
          <i />
          {selected || status}
        </button>
        <div className="drag" data-tauri-drag-region />
        <button
          className="quick"
          onClick={() => {
            setFilter("");
            setModal("commands");
          }}
        >
          {icon("search")}Quick command <kbd>Ctrl+K</kbd>
        </button>
        <code className="metrics">
          {stats
            ? "RAM " +
              gib(stats[0]) +
              "/" +
              Math.round(stats[1] / 2 ** 30) +
              " GB　CPU " +
              Math.round(stats[2]) +
              "%"
            : api.native
              ? "Reading system…"
              : "Preview"}
        </code>
        <button
          className="power"
          title="Toggle reduced animation"
          onClick={() => {
            localStorage.setItem("eco", String(!eco));
            setEco(!eco);
          }}
        >
          {eco ? "Eco" : "Balanced"}
        </button>
        <button
          aria-label="Toggle activity"
          aria-pressed={inspector}
          onClick={() => setInspector(!inspector)}
        >
          {icon("inspector")}
        </button>
        {api.native && (
          <div className="windows">
            {(["minimize", "toggleMaximize", "close"] as const).map((op, i) => (
              <button
                key={op}
                aria-label={op}
                onClick={() => api.windowAction(op).catch(fail)}
              >
                {icon(["minimize", "maximize", "close"][i])}
              </button>
            ))}
          </div>
        )}
      </header>
      <aside>
        <div className="collapse">
          <span>Workspace</span>
          <button
            aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            onClick={() => {
              localStorage.setItem("compact", String(!collapsed));
              setCollapsed(!collapsed);
            }}
          >
            {icon("collapse")}
          </button>
        </div>
        <nav>
          {pages.map(([id, text]) => (
            <button
              title={text}
              aria-label={text}
              key={id}
              aria-current={id === screen ? "page" : undefined}
              onClick={() => {
                navigate(id);
                if (id === "integrations" && placementAlert) {
                  setConnector("haveloc");
                  setPlacementAlert(0);
                }
              }}
            >
              {icon(id)}
              <span>{text}</span>
              {id === screen ? (
                <i />
              ) : id === "tasks" ? (
                <b>{openCount}</b>
              ) : id === "integrations" && placementAlert > 0 ? (
                <b title="Haveloc updates">{placementAlert}</b>
              ) : id === "workflows" && engine.pending.length > 0 ? (
                <b>{engine.pending.length}</b>
              ) : null}
            </button>
          ))}
        </nav>
        <footer>
          <button title="Profile settings" onClick={() => navigate("settings")}>
            <b>
              {name
                ? name
                    .split(/\s+/)
                    .slice(0, 2)
                    .map((s) => s[0])
                    .join("")
                    .toUpperCase()
                : "SA"}
            </b>
            <span>
              {name || "Local profile"}
              <code>{selected || status}</code>
            </span>
          </button>
          <code>
            <i />
            {api.native ? "Desktop online" : "Browser preview"}
          </code>
        </footer>
      </aside>
      <main
        key={screen}
        className={inChat ? "assistant" + (live ? " inspecting" : "") : ""}
      >
        {screen === "home" ? (
          <>
            <section className="intro">
              <div>
                <div className="date">
                  {date}
                  <span className={model ? "ready" : ""}>{status}</span>
                </div>
                <h1>
                  {greeting}
                  {name ? ", " + name : ""}
                </h1>
                <p>
                  {openCount
                    ? openCount +
                      " open " +
                      (openCount === 1 ? "task" : "tasks") +
                      " on this device."
                    : "Your task queue is clear."}{" "}
                  {cloud
                    ? "Cloud chat sends your current message to OpenRouter."
                    : model
                      ? "Start a private conversation or draft a plan."
                      : api.native
                        ? "Check your model connection to start a chat."
                        : "Open the desktop app for local AI and system monitoring."}
                </p>
              </div>
              <div className="actions">
                <button className="primary" onClick={() => navigate("new")}>
                  {icon("create")}Create task
                </button>
                <button onClick={() => navigate("workflows")}>
                  {icon("play")}Start automation
                </button>
                <button onClick={() => navigate("integrations")}>
                  {icon("connect")}Connect app
                </button>
                <button onClick={() => navigate("assistant")}>
                  {icon("open")}Open AI Assistant
                </button>
              </div>
            </section>
            <section className="core">
              <article>
                <label>
                  Local runtime
                  <i />
                </label>
                <h3>{api.native ? "SAN AI · Desktop" : "Design preview"}</h3>
                <code>
                  {api.native ? "SQLite · Local tasks" : "Browser storage"}
                </code>
                <hr />
                <label>Execution status{icon("bolt")}</label>
                <h3>
                  {busy ? "Generating a reply" : "Standby · Ready for commands"}
                </h3>
                <code>{events.length} session events</code>
              </article>
              <div className="center">
                <button
                  className={"sphere " + (busy ? "thinking" : "")}
                  onClick={() => navigate("assistant")}
                  aria-label="Open assistant"
                >
                  <span>
                    <img src="/assets/sphere.png" alt="" />
                  </span>
                </button>
                <div className="states">
                  {[
                    "Standby",
                    "Listening",
                    "Thinking",
                    "Executing",
                    "Approval",
                    "Eco",
                  ].map((s) => (
                    <span key={s} className={s === state ? "chosen" : ""}>
                      {s}
                    </span>
                  ))}
                </div>
              </div>
              <article>
                <label>
                  Selected AI model
                  <button onClick={() => setModal("models")}>
                    {cloud ? "OpenRouter" : "Ollama"}
                  </button>
                </label>
                <h3>
                  <code style={{ overflowWrap: "anywhere" }}>
                    {cloud ? route.id : model || "No model selected"}
                  </code>
                </h3>
                <code>{status}</code>
                <hr />
                <label>Task queue</label>
                <button className="queue" onClick={() => navigate("tasks")}>
                  {[
                    ["Active", busy ? 1 : 0],
                    ["Open", openCount],
                    ["Done", tasks.length - openCount],
                    ["Wait", engine.pending.length],
                  ].map(([n, v]) => (
                    <span key={n}>
                      <b>{v}</b>
                      {n}
                    </span>
                  ))}
                </button>
              </article>
              <div className="tiles">
                <article>
                  <h3>Local tasks</h3>
                  <p>
                    {tasks.find((t) => !t.done)?.title || "No pending tasks"}
                  </p>
                  <button onClick={() => navigate("tasks")}>
                    View tasks →
                  </button>
                </article>
                <article>
                  <h3>Email & Calendar</h3>
                  <p>On demand · Reviewed changes</p>
                  <button
                    onClick={() => {
                      navigate("integrations");
                      setConnector("google");
                    }}
                  >
                    {icon("queue")}Open Google
                  </button>
                </article>
                <article>
                  <h3>Automations & Apps</h3>
                  <p>
                    {engine.failed
                      ? "Check scheduler"
                      : engine.board?.paused
                        ? "Scheduler paused"
                        : engine.pending.length
                          ? engine.pending.length + " awaiting approval"
                          : engine.active
                            ? engine.active + " active schedules"
                            : "No active schedules"}
                  </p>
                  <button onClick={() => navigate("workflows")}>
                    Open Studio →
                  </button>
                </article>
              </div>
            </section>
          </>
        ) : inChat ? (
          <Assistant
            chats={chats}
            model={selected}
            cloud={cloud}
            status={status}
            tasks={tasks}
            focus={focusComposer}
            models={() => setModal("models")}
            archive={() => {
              setCopyName(
                chats.active.turns
                  .find((t) => t.state === "complete" && !t.source)!
                  .question.replace(/\s+/g, " ")
                  .slice(0, 80)
                  .replace(/[\uD800-\uDBFF]$/, ""),
              );
              setError("");
              setModal("archive");
            }}
            forget={() => setModal("forget")}
            save={proposeTask}
          />
        ) : (
          <section className="page">
            <header>
              <h1>{label(screen)}</h1>
              {screen === "tasks" && (
                <button className="primary" onClick={() => navigate("new")}>
                  Create task
                </button>
              )}
            </header>
            {screen === "scripts" && (
              <Skills key={skill} initial={skill} busy={busy} say={say} />
            )}
            {screen === "tasks" && (
              <TaskList
                tasks={tasks}
                toggle={change}
                edit={(task) => {
                  setEditing(task);
                  setPinned(!!task.pinned);
                  setTitle(task.title);
                  setError("");
                  setModal("new");
                }}
              />
            )}
            {screen === "memory" && (
              <MemoryCentre
                chats={chats}
                assistant={() => {
                  setError("");
                  navigate("assistant");
                }}
                say={say}
              />
            )}
            {screen === "integrations" && (
              <Integrations
                cloudModel={cloud ? route.id : undefined}
                connector={connector}
                setConnector={setConnector}
                proposeTask={proposeTask}
                model={model}
                setSummarizing={setSummarizing}
                draft={prompt}
                busy={busy}
                say={say}
                sendToDraft={(value) => {
                  chats.edit({ draft: value, excerpt: true });
                  setError("");
                  say("Document excerpt added to draft");
                  navigate("assistant");
                }}
              />
            )}
            {screen === "workflows" && (
              <Studio
                model={model}
                busy={busy}
                proposeTask={proposeTask}
                setSummarizing={setSummarizing}
                brief={briefing}
                setBrief={setBriefing}
                engine={engine}
                settings={() => navigate("settings")}
                logs={() => navigate("logs")}
              />
            )}
            {screen === "logs" && (
              <>
                <History engine={engine} />
                <h2>Session activity</h2>
                <p>
                  Activity for this session only. Message and task contents are
                  excluded.
                </p>
                {activity}
              </>
            )}
            {screen === "monitor" && (
              <>
                <p>
                  {stats
                    ? "RAM " +
                      gib(stats[0]) +
                      " of " +
                      gib(stats[1]) +
                      " GiB in use · CPU " +
                      Math.round(stats[2]) +
                      "%"
                    : api.native
                      ? "Waiting for a sample…"
                      : "Hardware metrics require the Windows app."}
                </p>
                {modelPanel}
              </>
            )}
            {screen === "settings" && (
              <>
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    const value = String(
                      new FormData(e.currentTarget).get("name"),
                    ).trim();
                    localStorage.setItem("name", value);
                    setName(value);
                    navigate("home");
                  }}
                >
                  <label>
                    Display name
                    <input
                      name="name"
                      defaultValue={name}
                      maxLength={32}
                      placeholder="Your name"
                    />
                  </label>
                  <button className="primary">Save profile</button>
                </form>
                <h2>Background agent</h2>
                <Startup />
                <h2>AI models</h2>
                {modelPanel}
              </>
            )}
          </section>
        )}
      </main>
      {inspector && (
        <section className={inChat ? "inspector live" : "inspector"}>
          <header>
            <h2>{inChat ? "Live Inspector" : "Live activity"}</h2>
            <button
              onClick={() => setInspector(false)}
              aria-label="Close activity"
            >
              {icon("close")}
            </button>
          </header>
          {activity}
          {inChat && (
            <article className="hardware">
              <h3>Hardware load</h3>
              {stats ? (
                <>
                  <header>
                    RAM{" "}
                    <code>
                      {gib(stats[0])} / {gib(stats[1])} GiB
                    </code>
                  </header>
                  <meter aria-label="RAM use" value={stats[0]} max={stats[1]} />
                  <header>
                    CPU <code>{Math.round(stats[2])}%</code>
                  </header>
                  <meter aria-label="CPU use" value={stats[2]} max={100} />
                </>
              ) : (
                <p>
                  {api.native ? "Waiting for sample…" : "Desktop app required"}
                </p>
              )}
            </article>
          )}
        </section>
      )}
      <div className="dock">
        <section className="composer">
          {error && !modal && (
            <button className="error" role="alert" onClick={() => setError("")}>
              {error} ×
            </button>
          )}
          <div className="modes">
            <button
              className={!plan ? "chosen" : ""}
              onClick={() => setPlan(false)}
            >
              Ask
            </button>
            <button
              className={plan ? "chosen" : ""}
              onClick={() => setPlan(true)}
            >
              Plan
            </button>
            <button disabled title="Planned">
              Act
            </button>
            <button onClick={() => navigate("workflows")}>Automate</button>
            <div className="drag" />
            {["Plan my day", "Help me prioritize"].map((t) => (
              <button
                key={t}
                disabled={!!prompt}
                onClick={() => {
                  setPrompt(t);
                  input.current?.focus();
                }}
              >
                {t}
              </button>
            ))}
          </div>
          <div className="input">
            <button
              title="Read a local document"
              aria-label="Attach document"
              onClick={() => navigate("integrations")}
            >
              {icon("attach")}
            </button>
            <textarea
              className={
                prompt.includes("\n") || prompt.length > 75 ? "multiline" : ""
              }
              ref={input}
              aria-label="Message"
              placeholder="Ask SAN AI a question or draft a plan…"
              rows={1}
              maxLength={2800}
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              onKeyDown={(e) => {
                if (
                  e.key === "Enter" &&
                  !e.shiftKey &&
                  !e.nativeEvent.isComposing
                ) {
                  e.preventDefault();
                  submit();
                }
              }}
            />
            <button disabled={busy} onClick={() => setModal("models")}>
              {chats.active.excerpt ? model || "Local" : selected || "Models"}
            </button>
            <button
              aria-label="Toggle conversation"
              onClick={() =>
                navigate(screen === "assistant" ? "home" : "assistant")
              }
            >
              {icon("expand")}
            </button>
            <button disabled title="Voice planned" aria-label="Microphone">
              {icon("mic")}
            </button>
            <button
              className="primary"
              aria-label={busy ? "Stop reply" : "Send"}
              onClick={() => (busy ? api.stop().catch(fail) : submit())}
            >
              {busy ? "■" : icon("send")}
            </button>
          </div>
        </section>
      </div>
      {approval && (
        <Dialog title="Allow one Google read?" close={dismissRead}>
          <p style={{ overflowWrap: "anywhere" }}>{approval.label}</p>
          <p>
            {approval.preview
              ? "Read the timestamp and up to 2,400 characters of plain text or a snippet."
              : approval.gmail
                ? "Read senders and subjects."
                : "Read event titles and start times."}
          </p>
          {approval.gmail && !approval.preview && (
            <label className="pin-option">
              <input
                type="checkbox"
                checked={approval.details}
                onChange={(e) =>
                  setApproval({ ...approval, details: e.target.checked })
                }
              />
              Include timestamps and previews (up to 900 characters each)
            </label>
          )}
          {approval.gmail && cloud && (
            <label className="pin-option">
              <input
                type="checkbox"
                checked={!!approval.cloudModel}
                onChange={(e) =>
                  setApproval({
                    ...approval,
                    summary: e.target.checked,
                    cloudModel: e.target.checked ? route.id : undefined,
                  })
                }
              />
              Share these Gmail results with OpenRouter and its provider for one
              summary
            </label>
          )}
          {model && !approval.cloudModel && (
            <label className="pin-option">
              <input
                type="checkbox"
                checked={approval.summary}
                onChange={(e) =>
                  setApproval({ ...approval, summary: e.target.checked })
                }
              />
              Explain with {model} locally (first 2,000 bytes)
            </label>
          )}
          <p>
            {approval.cloudModel
              ? "Cloud model · " +
                approval.cloudModel +
                ". Provider retention policies apply."
              : approval.summary
                ? "No data goes to OpenRouter."
                : "No data goes to Ollama. No data goes to OpenRouter."}{" "}
            This read stays out of saved chats and future prompts. Attachments
            are excluded.
          </p>
          <button className="action" onClick={dismissRead}>
            Cancel
          </button>
          <button className="primary" onClick={() => void respond(approval)}>
            {approval.cloudModel ? "Read and share once" : "Allow one read"}
          </button>
        </Dialog>
      )}
      {modal && (
        <Dialog
          title={
            modal === "commands"
              ? "Quick command"
              : modal === "new"
                ? editing
                  ? "Edit task"
                  : "Create task"
                : modal === "archive"
                  ? "Save a chat copy"
                  : modal === "models"
                    ? "AI models"
                    : modal === "forget"
                      ? "Delete chat?"
                      : label(modal)
          }
          close={() => setModal("")}
        >
          {modal === "commands" ? (
            <>
              <input
                aria-label="Search commands"
                placeholder="Find an action…"
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && commands.length)
                    navigate(commands[0][0]);
                }}
              />
              {commands.map(([id, text]) => (
                <button className="row" key={id} onClick={() => navigate(id)}>
                  {text}
                </button>
              ))}
              {!commands.length && <p>No matches</p>}
            </>
          ) : modal === "archive" ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void archive();
              }}
            >
              <p>
                Save completed exchanges in Memory Centre until you delete the
                copy. Private reads, drafts, interrupted replies and future
                messages stay out of this copy.
              </p>
              <p>Stored unencrypted on this device. Avoid saving secrets.</p>
              <label>
                Chat name
                <input
                  required
                  maxLength={120}
                  value={copyName}
                  onChange={(e) => setCopyName(e.target.value)}
                />
              </label>
              <button className="primary" disabled={saving || !copyName.trim()}>
                Save copy
              </button>
            </form>
          ) : modal === "forget" ? (
            <>
              <p>
                This removes the current session and draft. Saved copies in
                Memory Centre and tasks will remain.
              </p>
              <button className="action" onClick={() => setModal("")}>
                Cancel
              </button>
              <button
                className="primary"
                onClick={() => {
                  chats.remove();
                  setModal("");
                  focusComposer();
                }}
              >
                Delete chat
              </button>
            </>
          ) : modal === "new" ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                change();
              }}
            >
              <input
                aria-label="Task title"
                placeholder="What needs doing?"
                required
                maxLength={240}
                value={title}
                onChange={(e) => setTitle(e.target.value)}
              />
              {editing && (
                <label className="pin-option">
                  <input
                    type="checkbox"
                    checked={pinned}
                    onChange={(e) => setPinned(e.target.checked)}
                  />
                  Pin to top of open tasks
                </label>
              )}
              <button className="primary" disabled={!title.trim()}>
                Save task
              </button>
            </form>
          ) : modal === "models" ? (
            modelPanel
          ) : null}
          {error && <p role="alert">{error}</p>}
        </Dialog>
      )}
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
