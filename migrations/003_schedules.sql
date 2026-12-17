-- Local calendar minutes use UTC arithmetic on wall-clock components. A day
-- always advances to the same clock time, even when the UTC offset changes.
BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS schedules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL CHECK(length(trim(title)) BETWEEN 1 AND 240),
    cadence TEXT NOT NULL CHECK(cadence IN ('once','daily','launch')),
    next_min INTEGER,
    approval INTEGER NOT NULL CHECK(approval IN (0,1)),
    recover INTEGER NOT NULL CHECK(recover IN (0,1)),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1))
);
CREATE TABLE IF NOT EXISTS schedule_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    schedule_id INTEGER NOT NULL,
    due INTEGER NOT NULL,
    updated TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    outcome TEXT NOT NULL CHECK(outcome IN ('pending','created','approved','skipped','rejected','cancelled')),
    late INTEGER NOT NULL,
    omitted INTEGER NOT NULL,
    UNIQUE(schedule_id,due)
);
-- Runs retain only the schedule number when a schedule is deleted.
CREATE INDEX IF NOT EXISTS schedule_outcomes ON schedule_runs(outcome,id);
CREATE TABLE IF NOT EXISTS scheduler_control (
    id INTEGER PRIMARY KEY CHECK(id=1),
    paused INTEGER NOT NULL DEFAULT 0
);
INSERT OR IGNORE INTO scheduler_control(id) VALUES(1);
COMMIT;
