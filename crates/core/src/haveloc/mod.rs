//! Haveloc connector: native fixed-scope browser checks and private MCP grant.
//! Portal text is never interpreted as an instruction or sent to a cloud model.
mod browser;
mod scan;
use browser::{Driver, Result, JOBS};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::RequestContext,
    ErrorData, RoleServer, ServerHandler, ServiceExt,
};
pub use scan::{Job, Notice, Snapshot, Tracker};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const TOOL: &str = "haveloc_check";
const BUSY: &str = "Another Haveloc operation is running.";
const NOT_CONFIGURED: &str = "Connect Haveloc in Integrations first.";
const CONFIG_ERROR: &str = "Could not update the local Haveloc settings.";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    driver: Option<PathBuf>,
    enabled: bool,
    confirmed: bool,
    last_slot: Option<i64>,
    seen: BTreeMap<String, String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub checked_at: u64,
    pub first_check: bool,
    pub snapshot: Snapshot,
    pub new_jobs: Vec<Job>,
    pub new_notices: Vec<Notice>,
    pub tracker_changes: Vec<Tracker>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Status {
    pub configured: bool,
    pub confirmed: bool,
    pub enabled: bool,
    pub browser_open: bool,
    pub checking: bool,
    pub resume: Option<String>,
    pub error: Option<String>,
    pub report: Option<Report>,
}

struct Local {
    config: Config,
    report: Option<Report>,
    error: Option<String>,
    resume: Option<PathBuf>,
}
pub struct Haveloc {
    root: PathBuf,
    local: Mutex<Local>,
    operation: tokio::sync::Mutex<Option<Driver>>,
}
fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Twice per day in IST, independent of Windows display timezone. Each value
// uniquely identifies the latest due occurrence, including after sleep.
pub fn slot_at(unix: u64) -> i64 {
    let local = (unix as i64) + 19800;
    let day = local.div_euclid(86400);
    let secs = local.rem_euclid(86400);
    if secs >= 18 * 3600 {
        day * 2 + 1
    } else if secs >= 9 * 3600 {
        day * 2
    } else {
        day * 2 - 1
    }
}

fn priority(salary: &str) -> u8 {
    let s = salary.to_ascii_lowercase().replace(',', "");
    let s = s.trim();
    // The table uses L, LPA, Lakh, ranges and plus. Keep unknowns visible.
    let numbers: Vec<f64> = s
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter_map(|x| x.parse().ok())
        .collect();
    if !(s.contains('l') || s.contains('₹')) || numbers.is_empty() {
        return 0;
    }
    let values: Vec<f64> = numbers
        .into_iter()
        .map(|n| if n >= 100000.0 { n / 100000.0 } else { n })
        .collect();
    let low = values[0];
    let high = values.iter().copied().fold(low, f64::max);
    if low > 10.0 {
        3
    } else if high > 10.0 || (low >= 10.0 && s.contains('+')) {
        2
    } else {
        1
    }
}
impl Job {
    pub fn priority(&self) -> u8 {
        priority(&self.salary)
    }
}

fn digest(v: impl Serialize) -> String {
    Sha256::digest(serde_json::to_vec(&v).unwrap_or_default())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn job_key(j: &Job) -> String {
    format!("job:{}", digest((&j.company, &j.title, &j.posted)))
}
fn tracker_key(t: &Tracker) -> String {
    format!("tracker:{}", digest((&t.company, &t.title, &t.applied)))
}

fn report(mut data: Snapshot, seen: &mut BTreeMap<String, String>, now: u64) -> Report {
    let first = seen.is_empty();
    for j in data.open.iter_mut().chain(data.jobs.iter_mut()) {
        j.priority = priority(&j.salary);
    }
    data.open.sort_by_key(|j| std::cmp::Reverse(j.priority()));
    data.jobs.sort_by_key(|j| std::cmp::Reverse(j.priority()));
    let mut new_jobs = vec![];
    let mut new_notices = vec![];
    let mut tracker_changes = vec![];
    let mut jobs = BTreeMap::new();
    for j in data.jobs.iter().chain(&data.open) {
        jobs.insert(job_key(j), j);
    }
    for (key, j) in jobs {
        let signature = digest(j);
        if !first
            && seen.insert(key.clone(), signature.clone()).as_deref() != Some(signature.as_str())
        {
            new_jobs.push(j.clone())
        } else if first {
            seen.insert(key, signature);
        }
    }
    for n in &data.notices {
        // Ignore relative times ("1 hour ago" -> "2 hours ago").
        let key = format!(
            "notice:{}",
            digest((&n.title, &n.sender, &n.category, &n.body))
        );
        if seen.insert(key, "seen".into()).is_none() {
            new_notices.push(n.clone())
        }
    }
    for t in &data.tracker {
        let signature = digest(t);
        let previous = seen.insert(tracker_key(t), signature.clone());
        if !first && previous.as_deref() != Some(signature.as_str()) {
            tracker_changes.push(t.clone())
        }
    }
    if first {
        new_jobs.extend(data.open.iter().cloned());
    }
    new_jobs.sort_by_key(|j| std::cmp::Reverse(j.priority()));
    Report {
        checked_at: now,
        first_check: first,
        snapshot: data,
        new_jobs,
        new_notices,
        tracker_changes,
    }
}

fn merge_pending(current: &mut Report, prior: &Report) {
    let mut jobs: BTreeMap<String, Job> = prior
        .new_jobs
        .iter()
        .cloned()
        .map(|j| (job_key(&j), j))
        .collect();
    for j in current.new_jobs.drain(..) {
        jobs.insert(job_key(&j), j);
    }
    current.new_jobs = jobs.into_values().collect();
    current
        .new_jobs
        .sort_by_key(|j| std::cmp::Reverse(j.priority()));
    current.new_jobs.truncate(400);
    let mut notices = current.new_notices.clone();
    for n in &prior.new_notices {
        if !notices.iter().any(|x| {
            x.title == n.title
                && x.sender == n.sender
                && x.body == n.body
                && x.category == n.category
        }) {
            notices.push(n.clone());
        }
    }
    notices.truncate(100);
    current.new_notices = notices;
    let mut tracker: BTreeMap<String, Tracker> = prior
        .tracker_changes
        .iter()
        .cloned()
        .map(|t| (tracker_key(&t), t))
        .collect();
    for t in current.tracker_changes.drain(..) {
        tracker.insert(tracker_key(&t), t);
    }
    current.tracker_changes = tracker.into_values().collect();
    current.tracker_changes.truncate(400);
}

impl Report {
    pub fn answer(&self) -> String {
        let mut parts = vec![if self.snapshot.open_ok {
            format!(
                "Haveloc checked: {} eligible jobs open for applications.",
                self.snapshot.open.len()
            )
        } else {
            "Open jobs unavailable in this check.".into()
        }];
        for j in self.snapshot.open.iter().take(20) {
            let mark = if j.priority() >= 2 {
                "HIGH PRIORITY · "
            } else {
                ""
            };
            parts.push(format!(
                "{mark}{} — {} | {} | Apply before {}",
                j.company,
                j.title,
                j.salary,
                j.deadline.replace('\n', " ")
            ));
        }
        if self.snapshot.open.len() > 20 {
            parts.push("More open jobs in Integrations → Haveloc.".into())
        }
        let job_updates = if self.first_check {
            &self.snapshot.jobs
        } else {
            &self.new_jobs
        };
        parts.push(format!(
            "{} {}.",
            job_updates.len(),
            if self.first_check {
                "recent eligible jobs in the initial baseline"
            } else {
                "new or changed eligible postings"
            }
        ));
        for j in job_updates.iter().take(10) {
            parts.push(format!(
                "{} — {} | {} | {}",
                j.company, j.title, j.salary, j.status
            ))
        }
        parts.push(if self.snapshot.notices_ok {
            format!("{} new notices.", self.new_notices.len())
        } else {
            "Notices unavailable.".into()
        });
        let notices = if self.new_notices.is_empty() {
            &self.snapshot.notices
        } else {
            &self.new_notices
        };
        if self.new_notices.is_empty() && !notices.is_empty() {
            parts.push("Recent notices:".into());
        }
        for n in notices.iter().take(8) {
            parts.push(format!(
                "{} ({})\n{}",
                n.title,
                n.time,
                n.body.chars().take(600).collect::<String>()
            ))
        }
        parts.push(if !self.snapshot.tracker_ok {
            "Tracker unavailable.".into()
        } else {
            format!(
                "{} tracker changes{}.",
                self.tracker_changes.len(),
                if self.first_check {
                    " (initial baseline saved)"
                } else {
                    ""
                }
            )
        });
        for t in self.tracker_changes.iter().take(10) {
            parts.push(format!(
                "{} — {}: {} | {}",
                t.company,
                t.title,
                t.status,
                t.rounds.join("; ")
            ))
        }
        parts.push(
            "Open Integrations → Haveloc for the full captured results and application review."
                .into(),
        );
        parts.extend(self.snapshot.limitations.iter().cloned());
        parts.join("\n")
    }
}

impl Haveloc {
    pub fn new(root: PathBuf) -> Self {
        let config = fs::read(root.join("settings.json"))
            .ok()
            .filter(|b| b.len() <= 2 * 1024 * 1024)
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            root,
            local: Mutex::new(Local {
                config,
                report: None,
                error: None,
                resume: None,
            }),
            operation: tokio::sync::Mutex::new(None),
        }
    }
    fn save(&self, c: &Config) -> Result<()> {
        fs::create_dir_all(&self.root).map_err(|_| CONFIG_ERROR)?;
        let temp = self.root.join("settings.tmp");
        fs::write(&temp, serde_json::to_vec(c).map_err(|_| CONFIG_ERROR)?)
            .map_err(|_| CONFIG_ERROR)?;
        fs::rename(temp, self.root.join("settings.json")).map_err(|_| CONFIG_ERROR)?;
        Ok(())
    }
    fn local(&self) -> Result<std::sync::MutexGuard<'_, Local>> {
        self.local.lock().map_err(|_| CONFIG_ERROR.into())
    }
    pub fn status(&self) -> Result<Status> {
        let local = self.local()?;
        let op = self.operation.try_lock();
        let checking = op.is_err();
        let browser_open = op.as_ref().map(|g| g.is_some()).unwrap_or(false);
        Ok(Status {
            configured: local.config.driver.is_some(),
            confirmed: local.config.confirmed,
            enabled: local.config.enabled,
            browser_open,
            checking,
            resume: local
                .resume
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned()),
            error: local.error.clone(),
            report: local.report.clone(),
        })
    }
    pub fn configure(&self, path: &Path) -> Result<()> {
        let _op = self.operation.try_lock().map_err(|_| BUSY)?;
        if _op.is_some() {
            return Err("Close the Haveloc browser first.".into());
        }
        if !path.is_absolute()
            || path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case("msedgedriver.exe"))
                != Some(true)
            || !fs::symlink_metadata(path)
                .map(|m| m.is_file() && !m.file_type().is_symlink())
                .unwrap_or(false)
        {
            return Err("Choose the official msedgedriver.exe file.".into());
        }
        let mut local = self.local()?;
        let mut config = local.config.clone();
        config.driver = Some(path.to_owned());
        config.confirmed = false;
        config.enabled = false;
        self.save(&config)?;
        local.config = config;
        local.error = None;
        Ok(())
    }
    pub fn choose_resume(&self, path: &Path) -> Result<String> {
        let metadata =
            fs::symlink_metadata(path).map_err(|_| "Could not read the selected resume.")?;
        if !metadata.is_file()
            || metadata.file_type().is_symlink()
            || metadata.len() > 20 * 1024 * 1024
            || path
                .extension()
                .and_then(|x| x.to_str())
                .map(|s| s.eq_ignore_ascii_case("pdf"))
                != Some(true)
        {
            return Err("Choose a regular PDF resume up to 20 MiB.".into());
        }
        let mut header = [0; 5];
        fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut header))
            .map_err(|_| "Could not read the selected PDF.")?;
        if &header != b"%PDF-" {
            return Err("The selected file is not a PDF.".into());
        }
        self.local()?.resume = Some(path.to_owned());
        Ok(path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned())
    }
    fn driver_path(&self) -> Result<PathBuf> {
        self.local()?
            .config
            .driver
            .clone()
            .ok_or_else(|| NOT_CONFIGURED.into())
    }
    pub async fn login(&self) -> Result<()> {
        let mut op = self.operation.try_lock().map_err(|_| BUSY)?;
        if op.is_some() {
            return Err("A Haveloc browser is already open.".into());
        }
        let driver =
            Driver::start(&self.driver_path()?, &self.root.join("edge-profile"), true).await?;
        driver.navigate(JOBS).await?;
        *op = Some(driver);
        Ok(())
    }
    pub async fn finish_browser(&self, confirm: bool) -> Result<()> {
        let mut op = self.operation.try_lock().map_err(|_| BUSY)?;
        if confirm {
            op.as_ref()
                .ok_or("Open the sign-in browser first.")?
                .wait_portal()
                .await?;
        }
        if let Some(driver) = op.take() {
            driver.close().await
        }
        if confirm {
            let mut local = self.local()?;
            let mut config = local.config.clone();
            config.confirmed = true;
            self.save(&config)?;
            local.config = config;
            local.error = None;
        }
        Ok(())
    }
    pub fn enable(&self, enabled: bool) -> Result<()> {
        let mut local = self.local()?;
        if enabled && !local.config.confirmed {
            return Err("Finish signing in before enabling scheduled checks.".into());
        }
        let mut config = local.config.clone();
        if enabled && !config.enabled {
            config.last_slot = Some(slot_at(timestamp()))
        }
        config.enabled = enabled;
        self.save(&config)?;
        local.config = config;
        Ok(())
    }
    pub fn acknowledge(&self) -> Result<()> {
        let mut local = self.local()?;
        if let Some(r) = local.report.as_mut() {
            r.new_jobs.clear();
            r.new_notices.clear();
            r.tracker_changes.clear();
        }
        Ok(())
    }
    pub fn timed(&self) -> bool {
        self.local().map(|l| l.config.enabled).unwrap_or(false)
    }
    // Called only by native scheduler. Claim before network I/O; no repeated
    // retry in the same slot. Missed occurrences catch up once.
    pub fn claim_due(&self) -> bool {
        let Ok(mut l) = self.local() else {
            return false;
        };
        let current = slot_at(timestamp());
        if !l.config.enabled || l.config.last_slot.is_some_and(|last| last >= current) {
            return false;
        }
        if self
            .operation
            .try_lock()
            .map(|op| op.is_some())
            .unwrap_or(true)
        {
            return false;
        }
        let mut c = l.config.clone();
        c.last_slot = Some(current);
        if self.save(&c).is_err() {
            return false;
        }
        l.config = c;
        true
    }
    pub async fn check(&self) -> Result<Report> {
        let op = self.operation.try_lock().map_err(|_| BUSY)?;
        if op.is_some() {
            return Err("Finish or close the sign-in/application browser first.".into());
        }
        let path = self.driver_path()?;
        let result = run_mcp(path, self.root.join("edge-profile")).await;
        let mut local = self.local()?;
        match result {
            Ok(data) => {
                let mut c = local.config.clone();
                let mut report = report(data, &mut c.seen, timestamp());
                if let Some(prior) = &local.report {
                    merge_pending(&mut report, prior);
                }
                // Keep only fingerprints on disk; text remains in memory.
                if c.seen.len() > 12000 {
                    c.seen.clear();
                }
                c.confirmed = true;
                self.save(&c)?;
                local.config = c;
                local.report = Some(report.clone());
                local.error = None;
                Ok(report)
            }
            Err(msg) => {
                if msg == browser::SIGN_IN {
                    local.config.confirmed = false;
                    local.config.enabled = false;
                    self.save(&local.config)?
                }
                local.error = Some(msg.clone());
                Err(msg)
            }
        }
    }
    pub async fn review_job(&self, index: usize, checked_at: u64) -> Result<()> {
        let mut op = self.operation.try_lock().map_err(|_| BUSY)?;
        if op.is_some() {
            return Err("Close the active Haveloc browser first.".into());
        }
        let job = {
            let local = self.local()?;
            if local.resume.as_ref().is_none_or(|p| !p.is_file()) {
                return Err("Select your latest PDF resume first.".into());
            }
            local
                .report
                .as_ref()
                .filter(|r| r.checked_at == checked_at)
                .and_then(|r| r.snapshot.open.get(index))
                .cloned()
                .ok_or("Refresh the open jobs first.")?
        };
        let driver =
            Driver::start(&self.driver_path()?, &self.root.join("edge-profile"), true).await?;
        match scan::open_job(&driver, &job).await {
            Ok(()) => {
                *op = Some(driver);
                Ok(())
            }
            Err(err) => {
                driver.close().await;
                Err(err)
            }
        }
    }
}

struct PortalTool(Mutex<Option<(PathBuf, PathBuf)>>);
impl ServerHandler for PortalTool {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, ErrorData> {
        let schema = json!({"type":"object","properties":{},"additionalProperties":false});
        Ok(ListToolsResult::with_all_items(vec![Tool::new(
            TOOL,
            "Read eligible jobs, notices and application tracker.",
            schema.as_object().unwrap().clone(),
        )
        .with_annotations(
            ToolAnnotations::new()
                .read_only(true)
                .destructive(false)
                .open_world(true),
        )]))
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        if request.name != TOOL || request.arguments.as_ref().is_some_and(|a| !a.is_empty()) {
            return Err(ErrorData::invalid_params(
                "Unsupported tool or arguments",
                None,
            ));
        }
        let (exe, profile) = self
            .0
            .lock()
            .ok()
            .and_then(|mut x| x.take())
            .ok_or_else(|| ErrorData::invalid_params("Read expired", None))?;
        let result = async {
            let driver = Driver::start(&exe, &profile, false).await?;
            let value =
                tokio::time::timeout(Duration::from_secs(150), scan::snapshot(&driver)).await;
            driver.close().await;
            let value = value.map_err(|_| "Haveloc check timed out.")??;
            serde_json::to_string(&value).map_err(|_| "Could not encode Haveloc result.".to_owned())
        }
        .await;
        Ok(match result {
            Ok(t) => CallToolResult::success(vec![ContentBlock::text(t)]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]),
        }
        .into())
    }
}
async fn run_mcp(exe: PathBuf, profile: PathBuf) -> Result<Snapshot> {
    let server = PortalTool(Mutex::new(Some((exe, profile))));
    tokio::time::timeout(Duration::from_secs(180), async {
        let (a, b) = tokio::io::duplex(16384);
        let (client, server) = tokio::join!(().serve(a), server.serve(b));
        let client = client.map_err(|_| "Haveloc MCP connection failed.")?;
        let _server = server.map_err(|_| "Haveloc MCP connection failed.")?;
        let reply = client
            .call_tool(CallToolRequestParams::new(TOOL))
            .await
            .map_err(|_| "Haveloc MCP read failed.")?;
        let t = &reply
            .content
            .first()
            .and_then(|v| v.as_text())
            .ok_or("Haveloc MCP returned no data.")?
            .text;
        if reply.is_error == Some(true) {
            return Err(t.clone());
        }
        serde_json::from_str(t).map_err(|_| "Haveloc MCP returned unexpected data.".into())
    })
    .await
    .map_err(|_| "Haveloc check timed out.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn due_slot_is_claimed_once_and_persists() {
        let root = std::env::temp_dir().join(format!(
            "san-haveloc-test-{}-{}",
            std::process::id(),
            timestamp()
        ));
        let portal = Haveloc::new(root.clone());
        {
            let mut l = portal.local().unwrap();
            l.config.enabled = true;
            l.config.confirmed = true;
            l.config.last_slot = Some(slot_at(timestamp()) - 1);
        }
        assert!(portal.claim_due());
        assert!(!portal.claim_due());
        drop(portal);
        let portal = Haveloc::new(root.clone());
        assert!(!portal.claim_due());
        portal.enable(false).unwrap();
        assert!(!portal.timed());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn changed_jobs_are_only_counted_once_and_unreviewed_updates_survive_a_check() {
        let mut seen = BTreeMap::new();
        let mut data = Snapshot::default();
        let j = Job {
            company: "Example".into(),
            title: "Engineer".into(),
            salary: "12L".into(),
            priority: 0,
            kind: "Full time".into(),
            stipend: "—".into(),
            deadline: "Today".into(),
            visit: "—".into(),
            status: "Open For Applications".into(),
            posted: "Today".into(),
        };
        data.jobs.push(j.clone());
        data.open.push(j);
        let first = report(data.clone(), &mut seen, 1);
        assert_eq!(first.new_jobs.len(), 1);
        assert_eq!(first.snapshot.open[0].priority, 3);
        let mut second = report(data.clone(), &mut seen, 2);
        assert!(second.new_jobs.is_empty());
        merge_pending(&mut second, &first);
        assert_eq!(second.new_jobs.len(), 1);
        data.jobs[0].status = "Closed For Applications".into();
        data.open.clear();
        let third = report(data, &mut seen, 3);
        assert_eq!(third.new_jobs.len(), 1);
        assert_eq!(third.new_jobs[0].status, "Closed For Applications");
    }

    #[test]
    fn salary_threshold() {
        assert_eq!(priority("10L"), 1);
        assert_eq!(priority("10L+"), 2);
        assert_eq!(priority("8L – 12L"), 2);
        assert_eq!(priority("12.1L"), 3);
        assert_eq!(priority("₹15,00,000"), 3);
        assert_eq!(priority("—"), 0);
        assert_eq!(priority("35K"), 0);
    }
    #[test]
    fn ist_schedule() {
        // 03:30 UTC = 09:00 IST; 12:30 UTC = 18:00 IST.
        assert_eq!(slot_at(12599), -1);
        assert_eq!(slot_at(12600), 0);
        assert_eq!(slot_at(44999), 0);
        assert_eq!(slot_at(45000), 1);
        assert_eq!(slot_at(86400 + 12600), 2);
    }
    #[test]
    fn notice_age_does_not_repeat() {
        let mut seen = BTreeMap::new();
        let mut data = Snapshot::default();
        data.notices.push(Notice {
            title: "Interview".into(),
            sender: "Centre".into(),
            category: "Reminder".into(),
            time: "1 hour ago".into(),
            body: "Bring ID".into(),
        });
        assert_eq!(report(data.clone(), &mut seen, 1).new_notices.len(), 1);
        data.notices[0].time = "2 hours ago".into();
        assert!(report(data.clone(), &mut seen, 2).new_notices.is_empty());
        data.notices[0].body = "Time changed".into();
        assert_eq!(report(data, &mut seen, 3).new_notices.len(), 1);
    }
}
