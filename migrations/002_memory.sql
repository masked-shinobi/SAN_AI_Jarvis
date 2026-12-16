-- Additive tables only. Keep the original tasks schema and user_version
-- readable by the v0.2 executable. Reapplying this extension is harmless.
BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS pinned_tasks (
    task_id INTEGER PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS memories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 1200),
    transcript TEXT,
    created TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
COMMIT;
