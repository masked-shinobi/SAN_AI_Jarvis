//! Extract only the visible job, notice and tracker fields confirmed in Haveloc.
use super::browser::{Driver, Result, JOBS, OPEN};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Job {
    pub company: String,
    pub title: String,
    pub salary: String,
    #[serde(default)]
    pub priority: u8,
    pub kind: String,
    pub stipend: String,
    pub deadline: String,
    pub visit: String,
    pub status: String,
    pub posted: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub sender: String,
    pub category: String,
    pub time: String,
    pub body: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tracker {
    pub company: String,
    pub title: String,
    pub applied: String,
    pub status: String,
    pub rounds: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub open: Vec<Job>,
    pub jobs: Vec<Job>,
    pub notices: Vec<Notice>,
    pub tracker: Vec<Tracker>,
    pub limitations: Vec<String>,
    pub open_ok: bool,
    pub jobs_ok: bool,
    pub notices_ok: bool,
    pub tracker_ok: bool,
}

const JOB_TABLE: &str = r#"
if(arguments[1] && ![...document.querySelectorAll('button[aria-pressed="true"]')].some(b=>(b.getAttribute('aria-label')||b.innerText).trim()===arguments[1]))return null;
if(arguments[1]==='Eligible But Not Applied Jobs' && ![...document.querySelectorAll('button')].some(b=>(b.getAttribute('aria-label')||b.innerText).trim()==='Open For Applications'))return null;
const table = document.querySelector('[aria-label="Jobs"] table') || [...document.querySelectorAll('table')].find(t=>t.tHead?.innerText.includes('Apply Before'));
if(!table || !table.tBodies.length) return null;
const rows = [...table.tBodies[0].rows]; if (!rows.length) return null;
const next = document.querySelector('button[aria-label="Next page"]');
const jobs = [];
const txt = e => (e?.innerText||'').trim().slice(0,1000);
for(const r of rows) {
  const c=r.cells;
  if(c.length===1 && /no jobs found/i.test(txt(c[0]))) continue;
  if(c.length!==8 || !c[0].querySelector('.company-text') || !c[0].querySelector('.title-text')) return null;
  const salary=c[1].innerText.split('\n').map(x=>x.trim()).filter(Boolean);
  jobs.push({company:txt(c[0].querySelector('.company-text')),title:txt(c[0].querySelector('.title-text')),salary:salary[0]||'',kind:salary[1]||'',stipend:txt(c[2]),deadline:txt(c[3]),visit:txt(c[4]),status:txt(c[5]),posted:txt(c[7])});
}
const key=JSON.stringify(jobs);
if(arguments[0]===key) return null;
return {jobs,next:!!next&&!next.disabled,key};
"#;

const NEXT: &str = r#"const b=document.querySelector('button[aria-label="Next page"]'); if(!b||b.disabled)return false;b.click();return true;"#;
const NAV: &str = r#"const b=[...document.querySelectorAll('button')].find(e=>(e.getAttribute('aria-label')||e.innerText).trim()===arguments[0] && e.getClientRects().length); if(!b)return null;b.click();return true;"#;
const TRACKER: &str = r#"
const t=[...document.querySelectorAll('table')].find(t=>t.tHead?.innerText.includes('Company & Role'));
if(!t||!t.tBodies.length)return null;
const rows=[...t.tBodies[0].rows], result=[];
const txt=e=>(e?.innerText||'').trim().slice(0,1000);
for(const row of rows){const c=row.cells;if(c.length===1&&/no/i.test(txt(c[0])))continue;
if(c.length<3||!c[0].querySelector('.sjtg-company__name'))return null;
result.push({company:txt(c[0].querySelector('.sjtg-company__name')),title:txt(c[0].querySelector('.sjtg-company__role')),applied:txt(c[1]),status:txt(c[2]),rounds:[...c].slice(3).map(txt).filter(x=>x!=='–'&&x!=='—'&&x)});}
if(arguments[0]!==null && result.length<=arguments[0])return null;
const more=[...document.querySelectorAll('button')].find(b=>b.innerText.trim()==='Load more'&&b.getClientRects().length);
return {rows:result,more:!!more&&!more.disabled};
"#;
const NOTICE_LIST: &str = r#"
const items=[...document.querySelectorAll('.notice-item')];
if(arguments[0]!==null&&items.length<=arguments[0])return null;
if(!items.length && ![...document.querySelectorAll('main *')].some(e=>e.children.length===0 && /^(no notices found|no notices available)$/i.test(e.innerText?.trim()||''))) return null;
const txt=e=>(e?.innerText||'').trim().slice(0,1000);
const more=[...document.querySelectorAll('button')].find(b=>(b.getAttribute('aria-label')||b.innerText).trim()==='Load more'&&b.getClientRects().length);
return {rows:items.slice(0,60).map(e=>({title:txt(e.querySelector('.notice-item-title')),sender:txt(e.querySelector('.sender-name')),category:txt(e.querySelector('.notice-category-badge')),time:txt(e.querySelector('.notice-item-time')),body:''})),more:!!more&&!more.disabled};
"#;
const NOTICE_SELECT: &str = r#"const e=document.querySelectorAll('.notice-item')[arguments[0]]; if(!e || e.querySelector('.notice-item-title')?.innerText.trim()!==arguments[1])return false;e.click();return true;"#;
const NOTICE_BODY: &str = r#"
const e=document.querySelectorAll('.notice-item')[arguments[0]], title=document.querySelector('.notice-content-title'), body=document.querySelector('.notice-content-body');
if(!e?.classList.contains('active') || title?.innerText.trim()!==arguments[1] || !body)return null;
return body.innerText.trim().slice(0,4000);
"#;

fn parse<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|_| "Haveloc returned an unexpected layout.".into())
}

async fn click(driver: &Driver, script: &'static str, args: Value) -> Result<()> {
    driver.wait_portal().await?;
    if driver.wait(script, args).await? != true {
        return Err("Expected Haveloc control was unavailable.".into());
    }
    Ok(())
}
async fn jobs(driver: &Driver, path: &'static str, limit: usize) -> Result<(Vec<Job>, bool)> {
    driver.navigate(path).await?;
    let expected = if path == OPEN {
        "Eligible But Not Applied Jobs"
    } else {
        "Eligible Jobs"
    };
    let mut out = vec![];
    let mut previous = Value::Null;
    for _ in 0..limit {
        let mut v = driver.wait(JOB_TABLE, json!([previous, expected])).await?;
        out.extend(parse::<Vec<Job>>(v["jobs"].take())?);
        if v["next"] != true {
            return Ok((out, false));
        }
        previous = v["key"].take();
        if out.len() >= limit * 20 {
            break;
        }
        click(driver, NEXT, json!([])).await?;
    }
    Ok((out, true))
}
fn failed(result: &mut Snapshot, section: &str, err: String) -> Result<()> {
    if err == super::browser::SIGN_IN {
        return Err(err);
    }
    result
        .limitations
        .push(format!("{section} unavailable: {err}"));
    Ok(())
}

async fn notices(driver: &Driver) -> Result<Vec<Notice>> {
    driver.navigate("/notice").await?;
    let mut notices: Vec<Notice> = vec![];
    let mut min = Value::Null;
    for i in 0..3 {
        let mut v = driver.wait(NOTICE_LIST, json!([min])).await?;
        notices = parse(v["rows"].take())?;
        if v["more"] != true || notices.len() >= 60 || i == 2 {
            break;
        }
        min = json!(notices.len());
        click(driver, NAV, json!(["Load more"])).await?;
    }
    // Reading may change the portal's unread marker; never follow notice links.
    for (i, n) in notices.iter_mut().enumerate() {
        click(driver, NOTICE_SELECT, json!([i, n.title])).await?;
        n.body = parse(driver.wait(NOTICE_BODY, json!([i, n.title])).await?)?;
    }
    Ok(notices)
}
async fn tracker(driver: &Driver) -> Result<(Vec<Tracker>, bool)> {
    click(driver, NAV, json!(["Tracker"])).await?;
    click(driver, NAV, json!(["Table"])).await?;
    let mut min = Value::Null;
    for i in 0..12 {
        let mut v = driver.wait(TRACKER, json!([min])).await?;
        let rows: Vec<Tracker> = parse(v["rows"].take())?;
        if v["more"] != true {
            return Ok((rows, false));
        }
        if i == 11 {
            return Ok((rows, true));
        }
        min = json!(rows.len());
        click(driver, NAV, json!(["Load more"])).await?;
    }
    unreachable!()
}
pub async fn snapshot(driver: &Driver) -> Result<Snapshot> {
    let mut result = Snapshot::default();
    match jobs(driver, OPEN, 20).await {
        Ok((open, partial)) if open.iter().all(|j| j.status == "Open For Applications") => {
            result.open = open;
            result.open_ok = true;
            if partial {
                result
                    .limitations
                    .push("Open jobs exceeded the scan limit.".into())
            }
        }
        Ok(_) => failed(
            &mut result,
            "Open jobs",
            "The filter returned unexpected application statuses.".into(),
        )?,
        Err(e) => failed(&mut result, "Open jobs", e)?,
    }
    match jobs(driver, JOBS, 20).await {
        Ok((jobs, partial)) => {
            result.jobs = jobs;
            result.jobs_ok = true;
            if partial {
                result
                    .limitations
                    .push("Eligible job history exceeded the 20-page limit.".into())
            }
        }
        Err(e) => failed(&mut result, "Eligible jobs", e)?,
    }
    match notices(driver).await {
        Ok(n) => {
            result.notices = n;
            result.notices_ok = true;
            result.limitations.push(
                "Notices are limited to the newest 60 across up to three loaded pages; bodies are capped at 4,000 characters and attachments are excluded.".into(),
            )
        }
        Err(e) => failed(&mut result, "Notices", e)?,
    }
    match tracker(driver).await {
        Ok((t, partial)) => {
            result.tracker = t;
            result.tracker_ok = true;
            if partial {
                result
                    .limitations
                    .push("Tracker exceeded the scan limit.".into())
            }
        }
        Err(e) => failed(&mut result, "Tracker", e)?,
    }
    if !(result.open_ok || result.jobs_ok || result.notices_ok || result.tracker_ok) {
        return Err("None of the Haveloc sections could be read.".into());
    }
    Ok(result)
}

pub async fn open_job(driver: &Driver, job: &Job) -> Result<()> {
    const FIND: &str = r#"
const t=[...document.querySelectorAll('table')].find(t=>t.tHead?.innerText.includes('Apply Before'));
if(!t)return false;
const r=[...t.querySelectorAll('tbody tr')].filter(r=>r.querySelector('.company-text')?.innerText.trim()===arguments[0]&&r.querySelector('.title-text')?.innerText.trim()===arguments[1]&&r.cells[7]?.innerText.trim()===arguments[2]&&r.cells[5]?.innerText.trim()==='Open For Applications');
if(r.length!==1)return false;r[0].click();return true;"#;
    driver.navigate(OPEN).await?;
    let mut previous = Value::Null;
    for _ in 0..20 {
        let mut v = driver
            .wait(
                JOB_TABLE,
                json!([previous, "Eligible But Not Applied Jobs"]),
            )
            .await?;
        if driver
            .script(FIND, json!([job.company, job.title, job.posted]))
            .await?
            == true
        {
            driver.wait(r#"const r=document.querySelector('[aria-label^="Job details:"]');return r?.querySelector("h1")?.innerText.trim()===arguments[0] ? true : null;"#,json!([job.title])).await?;
            return Ok(());
        }
        if v["next"] != true {
            break;
        }
        previous = v["key"].take();
        click(driver, NEXT, json!([])).await?;
    }
    Err("This job is no longer open, or its listing changed. Refresh first.".into())
}
