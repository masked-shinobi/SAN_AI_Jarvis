// Isolated Windows runner only. Never open an existing profile.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as sleep } from "node:timers/promises";

assert.equal(process.platform, "win32");
assert.equal(process.env.GITHUB_ACTIONS, "true");
assert.equal(process.env.RUNNER_ENVIRONMENT, "github-hosted");
const folder = join(process.env.LOCALAPPDATA, "app.sanai.desktop");
assert.ok(!existsSync(folder), "Test requires a clean Windows profile");
mkdirSync(folder);
const db = new DatabaseSync(join(folder, "san.sqlite3"));
for (const migration of [
  "001_tasks",
  "002_memory",
  "003_schedules",
  "004_briefings",
]) {
  db.exec(readFileSync("migrations/" + migration + ".sql", "utf8"));
}
db.exec(`INSERT INTO schedules(title,cadence,next_min,approval,recover)
 VALUES ('Automatic check','once',unixepoch('now','localtime')/60-5,0,1),
        ('Approval check','once',unixepoch('now','localtime')/60-5,1,1),
        ('Launch check','launch',unixepoch('now','localtime')/60-5,0,1),
        ('Daily briefing','launch',unixepoch('now','localtime')/60-5,1,1);
        INSERT INTO briefing_schedules(schedule_id,sources) VALUES(4,'{"mail":"hiring","calendar":true}');`);
const exe = resolve("target/release/san-ai.exe");
const app = spawn(exe, ["--background"], { stdio: "inherit" });
try {
  db.exec("PRAGMA busy_timeout=2000");
  for (let tries = 0; tries < 90; tries++) {
    assert.equal(app.exitCode, null, "SAN AI exited before the scheduler ran");
    if (db.prepare("SELECT count(*) AS n FROM schedule_runs").get().n === 4)
      break;
    await sleep(500);
  }
  const outcomes = db
    .prepare("SELECT outcome FROM schedule_runs ORDER BY schedule_id")
    .all()
    .map((row) => row.outcome);
  assert.deepEqual(outcomes, ["created", "pending", "created", "pending"]);
  const titles = db
    .prepare("SELECT title FROM tasks ORDER BY title")
    .all()
    .map((row) => row.title);
  assert.deepEqual(titles, ["Automatic check", "Launch check"]);
  assert.equal(app.exitCode, null);
  console.log(
    "Background EXE recovered a missed task, ran the launch schedule and held task and briefing approvals.",
  );
} finally {
  db.close();
  if (app.exitCode === null) app.kill();
}
