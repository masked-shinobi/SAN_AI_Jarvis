//! Fixed, metadata-only sources. No mailbox message IDs leave this module.
use super::{
    chat::{line, Filter},
    conversation::topics,
    tools::{run, Read},
    Account, Event, Mail,
};
use crate::Tasks;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Inbox {
    Off,
    Unread,
    Hiring,
}

#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Sources {
    pub mail: Inbox,
    pub calendar: bool,
}

#[derive(Serialize)]
pub struct Headline {
    sender: String,
    subject: String,
}

#[derive(Serialize)]
pub struct Report {
    date: String,
    tasks: Vec<String>,
    total: usize,
    mail: Vec<Headline>,
    events: Vec<Event>,
    #[serde(rename = "mailError")]
    mail_error: Option<String>,
    #[serde(rename = "calendarError")]
    calendar_error: Option<String>,
}

const DB: &str = "Could not open the briefing. Refresh Automation Studio.";
const STALE: &str =
    "This briefing has changed, is paused or is no longer waiting. Refresh Automation Studio.";

impl Sources {
    pub fn needs_google(self) -> bool {
        self.mail != Inbox::Off || self.calendar
    }
    fn mail_filter(self) -> Option<Filter> {
        let query = match self.mail {
            Inbox::Off => return None,
            Inbox::Unread => String::new(),
            Inbox::Hiring => format!("newer_than:7d {}", topics(&["interview", "assessment"])?),
        };
        Some(Filter::Mail {
            query,
            unread: self.mail == Inbox::Unread,
            inbox: true,
            limit: 5,
        })
    }
}

impl Tasks {
    // Consume an approval in the same transaction as the local snapshot. No database
    // lock is held during Google calls. A crash cannot replay the user's consent.
    fn snapshot(
        &self,
        id: Option<i64>,
        sources: Sources,
    ) -> Result<(Report, (i64, i64)), &'static str> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| DB)?;
        if let Some(id) = id {
            let saved: String = tx
                .query_row(
                    "SELECT b.sources FROM schedule_runs r
                 JOIN schedules s ON s.id=r.schedule_id
                 JOIN briefing_schedules b ON b.schedule_id=s.id
                 WHERE r.id=? AND r.outcome='pending' AND s.enabled=1 AND s.approval=1
                 AND (SELECT paused FROM scheduler_control WHERE id=1)=0",
                    [id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| DB)?
                .ok_or(STALE)?;
            if serde_json::from_str::<Sources>(&saved).map_err(|_| STALE)? != sources {
                return Err(STALE);
            }
            if tx
                .execute(
                    "UPDATE schedule_runs SET outcome='approved',updated=CURRENT_TIMESTAMP
                WHERE id=? AND outcome='pending'",
                    [id],
                )
                .map_err(|_| DB)?
                != 1
            {
                return Err(STALE);
            }
            tx.execute(
                "INSERT INTO briefing_runs(run_id,status) VALUES(?,'opened')",
                [id],
            )
            .map_err(|_| DB)?;
        }
        let (date, start, end, total) = tx
            .query_row(
                "SELECT date('now','localtime'),
             unixepoch('now','localtime','start of day','utc'),
             unixepoch('now','localtime','start of day','+1 day','utc'),
             (SELECT count(*) FROM tasks WHERE done=0)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(|_| DB)?;
        let tasks = tx
            .prepare(
                "SELECT title FROM tasks LEFT JOIN pinned_tasks ON task_id=id
            WHERE done=0 ORDER BY task_id IS NOT NULL DESC,id DESC LIMIT 10",
            )
            .map_err(|_| DB)?
            .query_map([], |r| r.get(0))
            .map_err(|_| DB)?
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(|_| DB)?;
        tx.commit().map_err(|_| DB)?;
        Ok((
            Report {
                date,
                tasks,
                total,
                mail: vec![],
                events: vec![],
                mail_error: None,
                calendar_error: None,
            },
            (start, end),
        ))
    }

    pub async fn briefing(
        &self,
        id: Option<i64>,
        sources: Sources,
        account: impl Fn() -> Result<Account, String>,
    ) -> Result<Report, String> {
        let (mut report, day) = self.snapshot(id, sources)?;
        // Independent results let a disconnected service fail without losing local work.
        if let Some(filter) = sources.mail_filter() {
            let result: Result<Vec<Mail>, String> = match account() {
                Ok(a) => run(a, Read::List(filter)).await,
                Err(e) => Err(e),
            };
            match result {
                Ok(items) => {
                    report.mail = items
                        .iter()
                        .map(|m| Headline {
                            sender: line(&m.sender),
                            subject: line(&m.subject),
                        })
                        .collect()
                }
                Err(e) => report.mail_error = Some(e),
            }
        }
        if sources.calendar {
            let filter = Filter::Calendar {
                day: Some(day),
                limit: 10,
            };
            let result = match account() {
                Ok(a) => run(a, Read::List(filter)).await,
                Err(e) => Err(e),
            };
            match result {
                Ok(items) => report.events = items,
                Err(e) => report.calendar_error = Some(e),
            }
        }
        if let Some(id) = id {
            let status = if report.mail_error.is_some() || report.calendar_error.is_some() {
                "partial"
            } else {
                "ready"
            };
            self.db()?
                .execute(
                    "UPDATE briefing_runs SET status=? WHERE run_id=?",
                    params![status, id],
                )
                .map_err(|_| DB)?;
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    const LOCAL: Sources = Sources {
        mail: Inbox::Off,
        calendar: false,
    };
    const BOTH: Sources = Sources {
        mail: Inbox::Hiring,
        calendar: true,
    };
    fn store() -> Tasks {
        Tasks::open(Path::new(":memory:")).unwrap()
    }
    fn unavailable() -> Result<Account, String> {
        Err("offline".into())
    }
    fn schedule(db: &Tasks, approval: bool) -> Result<(), &'static str> {
        db.schedule(
            serde_json::from_value(serde_json::json!({
                "cadence":"launch","title":"ignore this","approval":approval,
                "first":"","recover":true,"briefing":BOTH
            }))
            .unwrap(),
        )
    }
    #[tokio::test]
    async fn local_only_is_bounded_pinned_first_and_does_not_open_credentials() {
        let db = store();
        for n in 1..=13 {
            db.add(&n.to_string()).unwrap();
        }
        db.edit_task(1, "First", true).unwrap();
        db.set_done(13, true).unwrap();
        let report = db
            .briefing(None, LOCAL, || panic!("credential read"))
            .await
            .unwrap();
        assert_eq!((report.total, report.tasks.len()), (12, 10));
        assert_eq!(&report.tasks[..2], ["First", "12"]);
        let (_, (start, end)) = db.snapshot(None, LOCAL).unwrap();
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        assert!(start <= now && now < end);
    }
    #[tokio::test]
    async fn scheduled_briefing_checks_scope_and_pause_and_consumes_once() {
        let db = store();
        assert!(schedule(&db, false).is_err());
        schedule(&db, true).unwrap();
        db.tick(true).unwrap();
        assert!(db.decide_run(1, true).is_err());
        assert!(db.snapshot(Some(1), LOCAL).is_err());
        db.pause_all(true).unwrap();
        assert!(db.snapshot(Some(1), BOTH).is_err());
        db.pause_all(false).unwrap();
        db.change_schedule(1, "pause").unwrap();
        assert!(db.snapshot(Some(1), BOTH).is_err());
        db.change_schedule(1, "resume").unwrap();
        db.add("Private local item").unwrap();
        let report = db.briefing(Some(1), BOTH, unavailable).await.unwrap();
        assert_eq!(report.tasks, ["Private local item"]);
        assert_eq!(report.mail_error.as_deref(), Some("offline"));
        assert_eq!(report.calendar_error.as_deref(), Some("offline"));
        assert!(db.snapshot(Some(1), BOTH).is_err());
        assert_eq!(db.list().unwrap().len(), 1);
        db.change_schedule(1, "remove").unwrap();
        let board = serde_json::to_string(&db.board().unwrap()).unwrap();
        assert!(
            board.contains("partial") && !board.contains("Private") && !board.contains("offline")
        );
    }
    #[test]
    fn reject_remove_and_catch_up_do_not_replay_stale_grants() {
        let db = store();
        schedule(&db, true).unwrap();
        db.tick(true).unwrap();
        db.db()
            .unwrap()
            .execute("UPDATE schedules SET next_min=0", [])
            .unwrap();
        db.db()
            .unwrap()
            .execute("UPDATE schedule_runs SET due=due-1440", [])
            .unwrap();
        db.tick(true).unwrap();
        assert!(db.snapshot(Some(1), BOTH).is_err());
        db.decide_run(2, false).unwrap();
        assert!(db.snapshot(Some(2), BOTH).is_err());
        schedule(&db, true).unwrap();
        db.tick(true).unwrap();
        db.change_schedule(2, "remove").unwrap();
        assert!(db.snapshot(Some(3), BOTH).is_err());
        assert!(db.list().unwrap().is_empty());
    }
    #[test]
    fn filters_are_fixed_and_cannot_request_message_bodies() {
        assert_eq!(LOCAL.mail_filter(), None);
        assert_eq!(
            Sources {
                mail: Inbox::Unread,
                calendar: false
            }
            .mail_filter(),
            Some(Filter::Mail {
                query: String::new(),
                unread: true,
                inbox: true,
                limit: 5
            })
        );
        let Some(Filter::Mail {
            query,
            inbox: true,
            unread: false,
            limit: 5,
        }) = BOTH.mail_filter()
        else {
            panic!()
        };
        assert!(
            query.starts_with("newer_than:7d {")
                && query.contains("interview")
                && query.contains("assessment")
        );
        assert!(serde_json::from_str::<Sources>(r#"{"mail":"all","calendar":true}"#).is_err());
        assert!(
            serde_json::from_str::<Sources>(r#"{"mail":"off","calendar":true,"query":"x"}"#)
                .is_err()
        );
    }
}
