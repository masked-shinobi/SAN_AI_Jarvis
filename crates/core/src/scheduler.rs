//! Local task schedules. Only this module converts a due occurrence into a task.
//! There is no command or model-generated action field in a schedule.
use crate::{google::briefing::Sources, valid_title, Tasks};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

const ERROR: &str = "Could not update the local scheduler.";
const STALE: &str = "This schedule or approval is no longer available.";
const DAY: i64 = 1440;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleInput {
    title: String,
    cadence: String,
    first: String,
    approval: bool,
    recover: bool,
    #[serde(default)]
    briefing: Option<Sources>,
}
#[derive(Serialize)]
pub struct Schedule {
    id: i64,
    title: String,
    cadence: String,
    next: Option<String>,
    approval: bool,
    recover: bool,
    enabled: bool,
    briefing: Option<Sources>,
}
#[derive(Serialize)]
pub struct Run {
    id: i64,
    schedule: i64,
    due: String,
    updated: String,
    outcome: String,
    late: bool,
    omitted: i64,
    briefing: Option<String>,
}
#[derive(Serialize)]
pub struct Board {
    schedules: Vec<Schedule>,
    runs: Vec<Run>,
    paused: bool,
}
pub struct Tick {
    pub changed: bool,
    pub timed: bool,
}

fn now(db: &Connection) -> Result<i64> {
    db.query_row("SELECT unixepoch('now','localtime')/60", [], |r| r.get(0))
        .map_err(|_| ERROR)
}
fn paused(db: &Connection) -> Result<bool> {
    db.query_row("SELECT paused FROM scheduler_control WHERE id=1", [], |r| {
        r.get(0)
    })
    .map_err(|_| ERROR)
}
fn parse(db: &Connection, first: &str) -> Result<i64> {
    let invalid = "Choose a valid local date and time.";
    let (canonical, minute): (Option<String>, Option<i64>) = db
        .query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M',?1,'+0 days'),unixepoch(?1)/60",
            [first],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| invalid)?;
    if canonical.as_deref() != Some(first) {
        return Err(invalid);
    }
    minute.ok_or(invalid)
}

impl Tasks {
    pub fn board(&self) -> Result<Board> {
        let db = self.db()?;
        let mut stmt = db
            .prepare(
                "SELECT id,title,cadence,strftime('%Y-%m-%d %H:%M',next_min*60,'unixepoch'),
             approval,recover,enabled,(SELECT sources FROM briefing_schedules WHERE schedule_id=schedules.id) FROM schedules ORDER BY next_min IS NULL,next_min,id",
            )
            .map_err(|_| ERROR)?;
        let schedules = stmt
            .query_map([], |r| {
                Ok(Schedule {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    cadence: r.get(2)?,
                    next: r.get(3)?,
                    approval: r.get(4)?,
                    recover: r.get(5)?,
                    enabled: r.get(6)?,
                    briefing: r
                        .get::<_, Option<String>>(7)?
                        .map(|json| {
                            serde_json::from_str(&json).map_err(|_| rusqlite::Error::InvalidQuery)
                        })
                        .transpose()?,
                })
            })
            .map_err(|_| ERROR)?
            .collect::<rusqlite::Result<_>>()
            .map_err(|_| ERROR)?;
        let mut stmt=db.prepare(
            "SELECT id,schedule_id,strftime('%Y-%m-%d %H:%M',due*60,'unixepoch'),
             datetime(updated,'localtime'),outcome,late,omitted,(SELECT status FROM briefing_runs WHERE run_id=schedule_runs.id) FROM schedule_runs
             WHERE outcome='pending' OR id IN (SELECT id FROM schedule_runs ORDER BY id DESC LIMIT 100)
             ORDER BY id DESC"
        ).map_err(|_|ERROR)?;
        let runs = stmt
            .query_map([], |r| {
                Ok(Run {
                    id: r.get(0)?,
                    schedule: r.get(1)?,
                    due: r.get(2)?,
                    updated: r.get(3)?,
                    outcome: r.get(4)?,
                    late: r.get(5)?,
                    omitted: r.get(6)?,
                    briefing: r.get(7)?,
                })
            })
            .map_err(|_| ERROR)?
            .collect::<rusqlite::Result<_>>()
            .map_err(|_| ERROR)?;
        Ok(Board {
            schedules,
            runs,
            paused: paused(&db)?,
        })
    }
    pub fn schedule(&self, input: ScheduleInput) -> Result<()> {
        let db = self.db()?;
        let clock = now(&db)?;
        insert(&db, input, clock)
    }
    pub fn pause_all(&self, value: bool) -> Result<()> {
        self.db()?
            .execute("UPDATE scheduler_control SET paused=? WHERE id=1", [value])
            .map_err(|_| ERROR)?;
        Ok(())
    }
    pub fn change_schedule(&self, id: i64, action: &str) -> Result<()> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| ERROR)?;
        let sql = match action {
            "pause" => {
                "UPDATE schedules SET enabled=0 WHERE id=? AND enabled=1 AND next_min IS NOT NULL"
            }
            "resume" => "UPDATE schedules SET enabled=1 WHERE id=? AND enabled=0",
            "remove" => "DELETE FROM schedules WHERE id=?",
            _ => return Err(STALE),
        };
        if tx.execute(sql, [id]).map_err(|_| ERROR)? != 1 {
            return Err(STALE);
        }
        if action == "remove" {
            tx.execute("UPDATE schedule_runs SET outcome='cancelled',updated=CURRENT_TIMESTAMP WHERE schedule_id=? AND outcome='pending'",[id]).map_err(|_|ERROR)?;
        }
        tx.commit().map_err(|_| ERROR)
    }
    pub fn decide_run(&self, id: i64, approve: bool) -> Result<()> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| ERROR)?;
        let (title,enabled):(String,bool)=tx.query_row(
            "SELECT s.title,s.enabled FROM schedule_runs r JOIN schedules s ON r.schedule_id=s.id
             WHERE r.id=? AND r.outcome='pending' AND s.approval=1",
            [id],|r|Ok((r.get(0)?,r.get(1)?))
        ).optional().map_err(|_|ERROR)?.ok_or(STALE)?;
        if approve {
            let briefing: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM briefing_schedules b JOIN schedule_runs r ON r.schedule_id=b.schedule_id WHERE r.id=?)",[id],|r|r.get(0)).map_err(|_|ERROR)?;
            if briefing {
                return Err("Review the briefing sources before opening this run.");
            }
            if !enabled || paused(&tx)? {
                return Err("Resume scheduling before approving this run.");
            }
            tx.execute(
                "INSERT INTO tasks(title) VALUES (?)",
                [valid_title(&title)?],
            )
            .map_err(|_| ERROR)?;
        }
        let status = if approve { "approved" } else { "rejected" };
        if tx.execute("UPDATE schedule_runs SET outcome=?,updated=CURRENT_TIMESTAMP WHERE id=? AND outcome='pending'",params![status,id]).map_err(|_|ERROR)?!=1{return Err(STALE)}
        tx.commit().map_err(|_| ERROR)
    }
    pub fn tick(&self, launch: bool) -> Result<Tick> {
        let mut db = self.db()?;
        let clock = now(&db)?;
        process(&mut db, clock, launch)
    }
}

fn insert(db: &Connection, input: ScheduleInput, clock: i64) -> Result<()> {
    let first = match input.cadence.as_str() {
        "launch" => clock / DAY * DAY,
        "daily" | "once" => {
            let min = parse(db, &input.first)?;
            if min <= clock {
                return Err("Choose a future minute for the first run.");
            }
            min
        }
        _ => return Err("Unknown schedule type."),
    };
    if input.briefing.is_some() && !input.approval {
        return Err("Briefings require approval each time.");
    }
    let tx = db.unchecked_transaction().map_err(|_| ERROR)?;
    tx.execute(
        "INSERT INTO schedules(title,cadence,next_min,approval,recover) VALUES(?,?,?,?,?)",
        params![
            if input.briefing.is_some() {
                "Daily briefing"
            } else {
                valid_title(&input.title)?
            },
            input.cadence,
            first,
            input.approval,
            input.recover
        ],
    )
    .map_err(|_| ERROR)?;
    if let Some(sources) = input.briefing {
        let json = serde_json::to_string(&sources).map_err(|_| ERROR)?;
        tx.execute(
            "INSERT INTO briefing_schedules(schedule_id,sources) VALUES(?,?)",
            params![tx.last_insert_rowid(), json],
        )
        .map_err(|_| ERROR)?;
    }
    tx.commit().map_err(|_| ERROR)
}

fn process(db: &mut Connection, clock: i64, launch: bool) -> Result<Tick> {
    if paused(db)? {
        return Ok(Tick {
            changed: false,
            timed: false,
        });
    }
    let mut tick = Tick {
        changed: false,
        timed: false,
    };
    // Avoid materializing titles of future schedules on every timer wake.
    tick.timed = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schedules
        WHERE enabled=1 AND next_min > ? AND cadence!='launch')",
            [clock],
            |r| r.get(0),
        )
        .map_err(|_| ERROR)?;
    let mut stmt = db
        .prepare(
            "SELECT id,title,cadence,next_min,approval,recover,EXISTS(SELECT 1 FROM briefing_schedules WHERE schedule_id=schedules.id) FROM schedules
         WHERE enabled=1 AND next_min<=?2 AND (cadence!='launch' OR ?1)",
        )
        .map_err(|_| ERROR)?;
    let candidates = stmt
        .query_map(params![launch, clock], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, bool>(4)?,
                r.get::<_, bool>(5)?,
                r.get::<_, bool>(6)?,
            ))
        })
        .map_err(|_| ERROR)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| ERROR)?;
    drop(stmt);
    for (id, title, cadence, first, approval, recover, briefing) in candidates {
        let startup = cadence == "launch";
        let omitted = if cadence == "daily" {
            (clock - first) / DAY
        } else {
            0
        };
        let due = if startup {
            clock
        } else {
            first + omitted * DAY
        };
        let late = clock > due;
        let next = match cadence.as_str() {
            "once" => None,
            "daily" => {
                tick.timed = true;
                Some(due + DAY)
            }
            "launch" => Some((clock / DAY + 1) * DAY),
            _ => return Err(ERROR),
        };
        let status = if late && !recover {
            "skipped"
        } else if approval || briefing {
            "pending"
        } else {
            "created"
        };
        // The cursor, unique occurrence and task commit together. A crash rolls
        // back all three. A competing worker must still own the old cursor.
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| ERROR)?;
        if paused(&tx)?
            || tx
                .execute(
                    "UPDATE schedules SET next_min=? WHERE id=? AND next_min=? AND enabled=1",
                    params![next, id, first],
                )
                .map_err(|_| ERROR)?
                != 1
        {
            continue;
        }
        // Briefings show current data at review time. Keep only one waiting per schedule.
        if briefing && status == "pending" {
            tx.execute("UPDATE schedule_runs SET outcome='skipped', updated=CURRENT_TIMESTAMP WHERE schedule_id=? AND outcome='pending'",[id]).map_err(|_|ERROR)?;
        }
        tx.execute(
            "INSERT INTO schedule_runs(schedule_id,due,outcome,late,omitted) VALUES (?,?,?,?,?)",
            params![id, due, status, late, omitted],
        )
        .map_err(|_| ERROR)?;
        if status == "created" {
            tx.execute(
                "INSERT INTO tasks(title) VALUES (?)",
                [valid_title(&title)?],
            )
            .map_err(|_| ERROR)?;
        }
        tx.commit().map_err(|_| ERROR)?;
        tick.changed = true;
    }
    Ok(tick)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    fn store() -> Tasks {
        Tasks::open(Path::new(":memory:")).unwrap()
    }
    fn input(cadence: &str, approval: bool, recover: bool) -> ScheduleInput {
        ScheduleInput {
            title: "Review notes".into(),
            cadence: cadence.into(),
            first: "2030-05-04T09:15".into(),
            approval,
            recover,
            briefing: None,
        }
    }
    fn add(db: &Tasks, cadence: &str, approval: bool, recover: bool) -> i64 {
        let conn = db.db().unwrap();
        let draft = input(cadence, approval, recover);
        let due = parse(&conn, &draft.first).unwrap();
        insert(&conn, draft, due - 1).unwrap();
        due
    }
    fn run(db: &Tasks, clock: i64, launch: bool) -> Tick {
        process(&mut db.db().unwrap(), clock, launch).unwrap()
    }

    #[test]
    fn validates_schedule_and_ignores_future_jobs() {
        let db = store();
        assert!(db.schedule(input("shell", false, true)).is_err());
        for date in [
            "2020-01-01T00:00",
            "2032-02-31T09:10",
            "bad",
            "2030-03-01T25:01",
        ] {
            let mut item = input("once", true, true);
            item.first = date.into();
            assert!(db.schedule(item).is_err());
        }
        let due = add(&db, "once", false, true);
        assert!(run(&db, due - 1, false).timed);
        assert!(db.list().unwrap().is_empty());
        assert!(run(&db, due, false).changed);
        assert!(!run(&db, due + 1, true).timed);
        assert_eq!(db.list().unwrap().len(), 1);
        let board = db.board().unwrap();
        assert!(board.schedules[0].next.is_none());
        assert_eq!(board.runs.len(), 1);
        assert_eq!(board.runs[0].outcome, "created");
        assert!(!serde_json::to_string(&board.runs)
            .unwrap()
            .contains("Review notes"));
    }
    #[test]
    fn daily_latest_or_skip_and_clock_rollback() {
        let db = store();
        let due = add(&db, "daily", false, true);
        add(&db, "daily", false, false);
        run(&db, due + 3 * DAY + 2, true);
        let board = db.board().unwrap();
        assert_eq!(board.runs.len(), 2);
        assert!(board.runs.iter().all(|r| r.omitted == 3 && r.late));
        assert!(board.runs.iter().any(|r| r.outcome == "skipped"));
        assert_eq!(board.schedules[0].next.as_deref(), Some("2030-05-08 09:15"));
        assert!(!run(&db, due, true).changed);
        assert_eq!(db.list().unwrap().len(), 1);
        run(&db, due + 4 * DAY, false);
        assert_eq!(db.list().unwrap().len(), 3);
    }
    #[test]
    fn startup_only_once_per_local_day() {
        let db = store();
        let due = add(&db, "launch", false, true);
        assert!(!run(&db, due, false).timed);
        assert!(run(&db, due, true).changed);
        assert!(!run(&db, due + 2, true).changed);
        assert!(!run(&db, due + DAY, false).changed);
        assert!(run(&db, due + DAY, true).changed);
        assert_eq!(db.list().unwrap().len(), 2);
    }
    #[test]
    fn pauses_approvals_and_cancellation_are_enforced_by_rust() {
        let db = store();
        let due = add(&db, "daily", true, true);
        db.pause_all(true).unwrap();
        assert!(!run(&db, due, true).changed);
        db.pause_all(false).unwrap();
        run(&db, due + 2, false);
        assert!(db.list().unwrap().is_empty());
        assert_eq!(db.board().unwrap().runs[0].outcome, "pending");
        db.change_schedule(1, "pause").unwrap();
        assert!(db.decide_run(1, true).is_err());
        db.change_schedule(1, "resume").unwrap();
        db.pause_all(true).unwrap();
        assert!(db.decide_run(1, true).is_err());
        db.pause_all(false).unwrap();
        db.decide_run(1, true).unwrap();
        assert!(db.decide_run(1, true).is_err());
        run(&db, due + DAY, false);
        db.decide_run(2, false).unwrap();
        assert!(db.decide_run(2, true).is_err());
        run(&db, due + 2 * DAY, false);
        db.change_schedule(1, "remove").unwrap();
        assert!(db.decide_run(3, true).is_err());
        assert_eq!(db.board().unwrap().runs[0].outcome, "cancelled");
        assert_eq!(db.list().unwrap().len(), 1);
    }
    #[test]
    fn a_failed_write_rolls_back_the_occurrence_and_cursor() {
        let db = store();
        let due = add(&db, "once", false, true);
        db.db().unwrap().execute_batch("CREATE TRIGGER simulate_failure BEFORE INSERT ON tasks BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        assert!(process(&mut db.db().unwrap(), due, false).is_err());
        assert!(db.board().unwrap().runs.is_empty());
        db.db()
            .unwrap()
            .execute_batch("DROP TRIGGER simulate_failure")
            .unwrap();
        assert!(run(&db, due + 1, false).changed);
        assert_eq!(db.list().unwrap().len(), 1);
    }
    #[test]
    fn pending_approval_survives_restart_and_cannot_replay() {
        let path = std::env::temp_dir().join(format!(
            "san-schedule-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let due = {
            let db = Tasks::open(&path).unwrap();
            let due = add(&db, "once", true, true);
            run(&db, due, false);
            due
        };
        {
            let db = Tasks::open(&path).unwrap();
            assert!(!run(&db, due + 1, true).changed);
            db.decide_run(1, true).unwrap();
        }
        {
            let db = Tasks::open(&path).unwrap();
            assert!(db.decide_run(1, true).is_err());
            assert_eq!(db.list().unwrap().len(), 1);
        }
        std::fs::remove_file(path).unwrap();
    }
}
