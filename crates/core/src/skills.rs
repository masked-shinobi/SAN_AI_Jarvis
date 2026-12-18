//! Fixed public lookup. Never accept a URL or action from chat output.
use std::time::Duration;
const PM: &str = "https://www.pmindia.gov.in/en/";
const UNVERIFIED: &str =
    "I couldn't verify the current Prime Minister. Check https://www.pmindia.gov.in/en/ directly.";

fn profile(html: &str) -> Option<String> {
    let section = html
        .split_once("<h4>PM's Profile</h4>")?
        .1
        .split_once("<p>")?
        .1
        .trim_start();
    let (name, _) = section.split_once(" was sworn-in as India’s Prime Minister")?;
    let name = name.strip_prefix("Shri ").unwrap_or(name);
    if !(3..=80).contains(&name.len())
        || !name.chars().all(|c| c.is_alphabetic() || " .-".contains(c))
    {
        return None;
    }
    Some(format!(
        "{name} is the Prime Minister of India.\nSource: Prime Minister’s Office · {PM}"
    ))
}

pub async fn india_pm() -> Result<String, &'static str> {
    let mut res = reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| UNVERIFIED)?
        .get(PM)
        .send()
        .await
        .map_err(|_| UNVERIFIED)?
        .error_for_status()
        .map_err(|_| UNVERIFIED)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| UNVERIFIED)? {
        if bytes.len() + chunk.len() > 1024 * 1024 {
            return Err(UNVERIFIED);
        }
        bytes.extend_from_slice(&chunk);
    }
    profile(std::str::from_utf8(&bytes).map_err(|_| UNVERIFIED)?).ok_or(UNVERIFIED)
}

pub(crate) fn direct_answer(text: &str) -> String {
    let original = text.trim();
    let mut rest = original;
    for prefixes in [
        &[
            "Hi there!",
            "Hello!",
            "Hi!",
            "Hey!",
            "Hi,",
            "Hello,",
            "Hey,",
            "Hi.",
            "Hello.",
        ][..],
        &[
            "I'm SAN AI.",
            "I’m SAN AI.",
            "I am SAN AI.",
            "I'm SAN AI, your personal Windows desktop assistant.",
            "I’m SAN AI, your personal Windows desktop assistant.",
        ][..],
    ] {
        if let Some(tail) = prefixes.iter().find_map(|s| rest.strip_prefix(s)) {
            rest = tail.trim_start();
        }
    }
    if rest.is_empty() {
        original.into()
    } else {
        rest.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_profile_and_greeting() {
        assert!(profile("News only").is_none());
        assert!(profile(
            "<h4>PM's Profile</h4><p>Shri Test Person was sworn-in as India’s Prime Minister"
        )
        .unwrap()
        .starts_with("Test Person"));
        assert_eq!(
            direct_answer("Hi, I'm SAN AI. Here is the code."),
            "Here is the code."
        );
        assert_eq!(
            direct_answer("Higher order functions"),
            "Higher order functions"
        );
        assert_eq!(direct_answer("Hello!"), "Hello!");
    }
}

#[derive(serde::Serialize)]
pub struct Revision {
    pub version: i64,
    pub enabled: bool,
}
const POLICY: &str = "Could not load the script policy. Reopen Skills & Scripts.";
impl crate::Tasks {
    pub fn revisions(&self, action: &str) -> Result<Vec<Revision>, &'static str> {
        let db = self.db()?;
        let mut q = db
            .prepare(
                "SELECT version,enabled FROM skill_policy
              WHERE action=? ORDER BY version DESC LIMIT 20",
            )
            .map_err(|_| POLICY)?;
        let mut rows = q
            .query_map([action], |r| {
                Ok(Revision {
                    version: r.get(0)?,
                    enabled: r.get(1)?,
                })
            })
            .map_err(|_| POLICY)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| POLICY)?;
        if rows.is_empty() {
            return Err(POLICY);
        }
        rows.reverse();
        Ok(rows)
    }
    pub fn revise(&self, action: &str, version: i64, enabled: bool) -> Result<(), &'static str> {
        let mut db = self.db()?;
        let tx = db.transaction().map_err(|_| POLICY)?;
        let changed = tx
            .execute(
                "INSERT INTO skill_policy SELECT action,version+1,?3 FROM skill_policy
              WHERE action=?1 AND version=?2
              AND version=(SELECT max(version) FROM skill_policy WHERE action=?1)",
                rusqlite::params![action, version, enabled],
            )
            .map_err(|_| POLICY)?;
        if changed != 1 {
            return Err(POLICY);
        }
        tx.execute(
            "DELETE FROM skill_policy WHERE action=? AND version<=?",
            rusqlite::params![action, version - 19],
        )
        .map_err(|_| POLICY)?;
        tx.commit().map_err(|_| POLICY)
    }
    pub fn allow_skill(&self, action: &str, version: i64) -> Result<(), &'static str> {
        if self
            .revisions(action)?
            .last()
            .is_some_and(|r| r.enabled && r.version == version)
        {
            Ok(())
        } else {
            Err("Script disabled or version changed. Review the latest policy.")
        }
    }
}

#[test]
fn stale_or_disabled_scripts_cannot_run() {
    let tasks = crate::Tasks::open(std::path::Path::new(":memory:")).unwrap();
    assert!(tasks.allow_skill("send", 1).is_err());
    assert!(tasks.revise("send", 1, true).is_err());
    tasks.allow_skill("star", 1).unwrap();
    tasks.revise("star", 1, false).unwrap();
    assert!(tasks.allow_skill("star", 1).is_err());
    assert!(tasks.allow_skill("star", 2).is_err());
    assert!(tasks.revise("star", 1, true).is_err());
    tasks.revise("star", 2, true).unwrap();
    tasks.allow_skill("star", 3).unwrap();
}
