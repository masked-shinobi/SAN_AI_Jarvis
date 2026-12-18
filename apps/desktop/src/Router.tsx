import { useEffect, useRef, useState } from "react";
import * as api from "./bridge";

export type Mode = "Local" | "Cloud" | "Auto";
export type Route = { mode: Mode; id: string };
export const initialRoute: Route = { mode: "Local", id: "openrouter/free" };

export function Router({
  route,
  change,
  busy,
}: {
  route: Route;
  change: (r: Route) => void;
  busy: boolean;
}) {
  const [ready, setReady] = useState<boolean>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [ids, setIds] = useState<string[]>([]);
  const key = useRef<HTMLInputElement>(null);
  const fail = (e: unknown) =>
    setError(typeof e === "string" ? e : "OpenRouter connection unavailable.");
  useEffect(() => {
    api.routerStatus().then(setReady).catch(fail);
  }, []);
  async function run(action: () => Promise<void>) {
    setLoading(true);
    setError("");
    try {
      await action();
    } catch (e) {
      fail(e);
    } finally {
      setLoading(false);
    }
  }
  async function discover() {
    setIds(await api.routerModels());
  }
  return (
    <fieldset className="router" disabled={busy || loading}>
      <legend>OpenRouter · Free models</legend>
      {ready === false && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            const input = key.current!;
            const value = input.value.trim();
            input.value = "";
            void run(async () => {
              await api.routerConnect(value);
              setReady(true);
              await discover();
            });
          }}
        >
          <label>
            OpenRouter API key
            <input
              ref={key}
              type="password"
              autoComplete="off"
              required
              maxLength={512}
              placeholder="sk-or-…"
            />
          </label>
          <small>
            SAN AI verifies the key with OpenRouter before saving it in Windows
            Credential Manager.
          </small>
          <button className="primary">Verify and save key</button>
        </form>
      )}
      {ready && (
        <>
          <small>Key saved on this PC. Local is the startup default.</small>
          <label>
            Chat mode
            <select
              value={route.mode}
              onChange={(e) =>
                change({ ...route, mode: e.target.value as Mode })
              }
            >
              <option>Local</option>
              <option>Cloud</option>
              <option>Auto</option>
            </select>
          </label>
          <label>
            Free model
            <select
              value={route.id}
              onChange={(e) => change({ ...route, id: e.target.value })}
            >
              <option value="openrouter/free">
                Free Router · automatic selection
              </option>
              {[...new Set([...ids, route.id])]
                .filter((id) => id !== initialRoute.id)
                .map((id) => (
                  <option key={id}>{id}</option>
                ))}
            </select>
          </label>
          <small>
            Cloud and Auto send your current message directly to OpenRouter and
            its provider. Keep secrets out of chat. Auto retries locally on
            service or quota errors.
          </small>
          <div>
            <button className="action" onClick={() => run(discover)}>
              Refresh free models
            </button>
            <button
              className="action"
              onClick={() =>
                run(async () => {
                  await api.routerClear();
                  change(initialRoute);
                  setReady(false);
                  setIds([]);
                })
              }
            >
              Remove key
            </button>
          </div>
        </>
      )}
      {loading && <small role="status">Checking OpenRouter…</small>}
      {error && <small role="alert">{error}</small>}
    </fieldset>
  );
}
