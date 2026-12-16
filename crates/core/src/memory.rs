// Saved copies are independent of in-memory sessions. List queries deliberately
// omit transcripts so opening Memory Centre does not load every conversation.
use super::Tasks;
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct Entry {
    id: i64,
    title: String,
    created: String,
    chat: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedTurn {
    question: String,
    answer: String,
    model: String,
    time: String,
    plan: bool,
}

const INVALID: &str = "Invalid conversation. Save up to 100 completed turns and 1 MiB per copy.";
const WRITE: &str = "Could not save this item on this device.";
const READ: &str = "Could not read local memory.";

fn validate(turns: &[SavedTurn]) -> Result<(), &'static str> {
    if turns.is_empty()
        || turns.len() > 100
        || turns.iter().any(|t| {
            t.question.trim().is_empty()
                || t.question.len() > 12000
                || t.answer.trim().is_empty()
                || t.answer.len() > 131072
                || t.model.len() > 80
                || t.time.len() > 100
        })
    {
        return Err(INVALID);
    }
    Ok(())
}

impl Tasks {
    pub fn save_memory(
        &self,
        title: &str,
        turns: Option<Vec<SavedTurn>>,
    ) -> Result<(), &'static str> {
        let title = title.trim();
        let limit = if turns.is_some() { 120 } else { 1200 };
        if title.is_empty() || title.contains('\0') || title.chars().count() > limit {
            return Err("Check the length of the note or chat name.");
        }
        let transcript = match turns {
            None => None,
            Some(items) => {
                validate(&items)?;
                let data = serde_json::to_string(&items).map_err(|_| INVALID)?;
                if data.len() > 1024 * 1024 {
                    return Err(INVALID);
                }
                Some(data)
            }
        };
        self.db()?
            .execute(
                "INSERT INTO memories(title,transcript) VALUES (?,?)",
                params![title, transcript],
            )
            .map_err(|_| WRITE)?;
        Ok(())
    }
    pub fn memories(&self) -> Result<Vec<Entry>, &'static str> {
        let db = self.db()?;
        let mut stmt = db
            .prepare(
                "SELECT id,title,created,transcript IS NOT NULL FROM memories ORDER BY id DESC",
            )
            .map_err(|_| READ)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Entry {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    created: r.get(2)?,
                    chat: r.get(3)?,
                })
            })
            .map_err(|_| READ)?;
        rows.collect::<Result<_, _>>().map_err(|_| READ)
    }
    pub fn read_chat(&self, id: i64) -> Result<Vec<SavedTurn>, &'static str> {
        let data: String = self
            .db()?
            .query_row(
                "SELECT transcript FROM memories WHERE id=? AND transcript IS NOT NULL",
                [id],
                |r| r.get(0),
            )
            .map_err(|_| READ)?;
        if data.len() > 1024 * 1024 {
            return Err(INVALID);
        }
        let turns: Vec<SavedTurn> = serde_json::from_str(&data).map_err(|_| INVALID)?;
        validate(&turns)?;
        Ok(turns)
    }
    pub fn delete_memory(&self, id: i64) -> Result<(), &'static str> {
        match self.db()?.execute("DELETE FROM memories WHERE id=?", [id]) {
            Ok(1) => Ok(()),
            _ => Err("Could not delete this item. Reopen Memory Centre and try again."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    fn example() -> SavedTurn {
        SavedTurn {
            question: "Hello".into(),
            answer: "Hi".into(),
            model: "test".into(),
            plan: false,
            time: "1:12".into(),
        }
    }
    #[test]
    fn validates_and_deletes_independent_copies() {
        let db = Tasks::open(Path::new(":memory:")).unwrap();
        assert!(db.save_memory("  ", None).is_err());
        assert!(db.save_memory(&"a".repeat(1201), None).is_err());
        assert!(db.save_memory("chat", Some(vec![])).is_err());
        assert!(db
            .save_memory("chat", Some((0..101).map(|_| example()).collect()))
            .is_err());
        db.save_memory("Note 'a'", None).unwrap();
        db.save_memory("Copy", Some(vec![example()])).unwrap();
        let entries = db.memories().unwrap();
        assert!(entries[0].chat);
        assert!(!entries[1].chat);
        assert!(db.read_chat(entries[1].id).is_err());
        assert_eq!(db.read_chat(entries[0].id).unwrap()[0].answer, "Hi");
        db.delete_memory(entries[0].id).unwrap();
        assert!(db.read_chat(entries[0].id).is_err());
        assert!(db.delete_memory(entries[0].id).is_err());
        assert_eq!(db.memories().unwrap()[0].title, "Note 'a'");
    }
    #[test]
    fn upgrade_keeps_old_tasks_and_persists_changes() {
        let path = std::env::temp_dir().join(format!(
            "san-memory-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(include_str!("../../../migrations/001_tasks.sql"))
                .unwrap();
            db.execute("INSERT INTO tasks(title) VALUES ('Existing')", [])
                .unwrap();
        }
        {
            let db = Tasks::open(&path).unwrap();
            assert_eq!(db.list().unwrap()[0].title, "Existing");
            db.add("Other").unwrap();
            assert!(db.edit_task(1, " ", true).is_err());
            assert!(db.edit_task(77, "Wrong", true).is_err());
            db.edit_task(1, "Urgent", true).unwrap();
            db.save_memory("Chat", Some(vec![example()])).unwrap();
            db.save_memory("Local note", None).unwrap();
        }
        {
            let db = Tasks::open(&path).unwrap();
            let tasks = db.list().unwrap();
            assert!(tasks[0].pinned);
            assert_eq!(tasks[0].title, "Urgent");
            assert_eq!(db.read_chat(1).unwrap()[0].question, "Hello");
            assert_eq!(db.memories().unwrap().len(), 2);
            db.set_done(1, true).unwrap();
            assert_eq!(db.list().unwrap()[0].title, "Other");
            db.edit_task(1, "Urgent", false).unwrap();
            assert!(!db.list().unwrap()[1].pinned);
            let version: i64 = db
                .db()
                .unwrap()
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(version, 1);
        }
        std::fs::remove_file(path).unwrap();
    }
}
