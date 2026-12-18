pub mod documents;
pub mod google;
pub mod haveloc;
pub mod memory;
pub mod notion;
pub mod ollama;
pub mod openrouter;
pub mod scheduler;
pub mod skills;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::{path::Path, sync::Mutex};

const ASSISTANT: &str = "You are SAN AI, the user’s personal Windows desktop assistant. \
    Speak as SAN AI in a friendly, direct voice. Your underlying model and provider are separate \
    from your assistant identity. Mention them only when asked and never guess their names. \
    Help with tasks, planning, coding and explanations. Private reads require approval in \
    Ask mode or Integrations. Never claim to have accessed data or taken actions in this turn. \
    Start with the answer. Never greet or introduce yourself unless asked for your identity. Do not repeat your name on ordinary turns. Use fenced code blocks for code and plain text for prose. For live facts you cannot verify, disclose uncertainty and avoid stale claims.";

pub struct Tasks(Mutex<Connection>);
#[derive(Debug, Serialize)]
pub struct Task {
    id: i64,
    title: String,
    done: bool,
    pinned: bool,
}

fn valid_title(title: &str) -> Result<&str, &'static str> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 240 || title.contains('\0') {
        return Err("Use a title between 1 and 240 characters.");
    }
    Ok(title)
}

impl Tasks {
    pub fn open(file: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open(file)?;
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        match db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? {
            0 => db.execute_batch(include_str!("../../../migrations/001_tasks.sql"))?,
            1 => (),
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        db.pragma_update(None, "foreign_keys", true)?;
        db.execute_batch(include_str!("../../../migrations/002_memory.sql"))?;
        db.execute_batch(include_str!("../../../migrations/003_schedules.sql"))?;
        db.execute_batch(include_str!("../../../migrations/004_briefings.sql"))?;
        db.execute_batch(include_str!("../../../migrations/005_skill_policies.sql"))?;
        Ok(Self(Mutex::new(db)))
    }
    fn db(&self) -> Result<std::sync::MutexGuard<'_, Connection>, &'static str> {
        self.0
            .lock()
            .map_err(|_| "Restart the app to reconnect to task storage.")
    }
    pub fn list(&self) -> Result<Vec<Task>, &'static str> {
        let db = self.db()?;
        let msg = "Could not read your local tasks.";
        let mut query = db
            .prepare(
                "SELECT id,title,done,task_id IS NOT NULL AS pinned
                  FROM tasks LEFT JOIN pinned_tasks ON id=task_id
                  ORDER BY done,pinned DESC,id DESC",
            )
            .map_err(|_| msg)?;
        let rows = query
            .query_map([], |row| {
                Ok(Task {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    done: row.get(2)?,
                    pinned: row.get(3)?,
                })
            })
            .map_err(|_| msg)?;
        rows.collect::<Result<_, _>>().map_err(|_| msg)
    }
    pub fn add(&self, title: &str) -> Result<(), &'static str> {
        let title = valid_title(title)?;
        self.db()?
            .execute("INSERT INTO tasks(title) VALUES (?)", [title])
            .map_err(|_| "Could not save the task.")?;
        Ok(())
    }
    pub fn edit_task(&self, id: i64, title: &str, pinned: bool) -> Result<(), &'static str> {
        let title = valid_title(title)?;
        let msg = "Could not update this task.";
        let mut db = self.db()?;
        let tx = db.transaction().map_err(|_| msg)?;
        if tx
            .execute("UPDATE tasks SET title=? WHERE id=?", params![title, id])
            .map_err(|_| msg)?
            != 1
        {
            return Err(msg);
        }
        let sql = if pinned {
            "INSERT OR IGNORE INTO pinned_tasks(task_id) VALUES (?)"
        } else {
            "DELETE FROM pinned_tasks WHERE task_id=?"
        };
        tx.execute(sql, [id]).map_err(|_| msg)?;
        tx.commit().map_err(|_| msg)
    }
    pub fn set_done(&self, id: i64, done: bool) -> Result<(), &'static str> {
        match self
            .db()?
            .execute("UPDATE tasks SET done=? WHERE id=?", params![done, id])
        {
            Ok(1) => Ok(()),
            _ => Err("Could not update that task."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_and_roundtrips() {
        let db = Tasks::open(Path::new(":memory:")).unwrap();
        assert!(db.add(" \n ").is_err());
        assert!(db.add(&"a".repeat(241)).is_err());
        assert!(db.set_done(42, true).is_err());
        db.add("  Review 'report'  ").unwrap();
        let tasks = db.list().unwrap();
        assert_eq!(tasks[0].title, "Review 'report'");
        db.set_done(tasks[0].id, true).unwrap();
        assert!(db.list().unwrap()[0].done);
    }
    #[test]
    fn survives_restart() {
        let path = std::env::temp_dir().join(format!(
            "san-test-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        Tasks::open(&path).unwrap().add("persist").unwrap();
        assert_eq!(
            Tasks::open(&path).unwrap().list().unwrap()[0].title,
            "persist"
        );
        std::fs::remove_file(path).unwrap();
    }
}
