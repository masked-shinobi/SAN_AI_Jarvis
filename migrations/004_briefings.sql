-- Source choices only. Never store a briefing, message ID or model response.
BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS briefing_schedules (
    schedule_id INTEGER PRIMARY KEY REFERENCES schedules(id) ON DELETE CASCADE,
    sources TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS briefing_runs (
    run_id INTEGER PRIMARY KEY REFERENCES schedule_runs(id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK(status IN ('opened','ready','partial'))
);
COMMIT;
