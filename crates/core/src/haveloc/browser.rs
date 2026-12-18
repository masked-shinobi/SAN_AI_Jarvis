//! Fixed WebDriver actions against the placement portal. No cookies, tokens,
//! credentials, arbitrary URLs or script text are accepted from the renderer.
use reqwest::{Client, Method};
use serde_json::{json, Value};
use std::{
    net::{Ipv4Addr, TcpListener},
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};

pub const ORIGIN: &str = "https://placements.haveloc.com";
pub const JOBS: &str = "/jobs?sort=jobApplyBy%2Cdesc&jobView=eligible";
pub const OPEN: &str =
    "/jobs?sort=jobApplyBy%2Cdesc&jobStatus=OPEN_FOR_APPLICATIONS&jobView=eligibleNotApplied";
const ERROR: &str = "Haveloc browser unavailable. Check Edge WebDriver and try again.";
pub const SIGN_IN: &str = "Haveloc needs sign-in or human verification. Open the sign-in browser.";
pub type Result<T> = std::result::Result<T, String>;

pub struct Driver {
    child: Child,
    http: Client,
    base: String,
    session: String,
}

impl Driver {
    pub async fn start(exe: &Path, profile: &Path, visible: bool) -> Result<Self> {
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|s| s.local_addr())
            .map_err(|_| ERROR)?
            .port();
        let mut command = Command::new(exe);
        command
            .arg(format!("--port={port}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let http = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|_| ERROR)?;
        let child = command.spawn().map_err(|_| ERROR)?;
        let mut driver = Self {
            child,
            http,
            base: format!("http://127.0.0.1:{port}"),
            session: String::new(),
        };
        let mut ready = false;
        for _ in 0..40 {
            if driver.child.try_wait().map_err(|_| ERROR)?.is_some() {
                return Err(ERROR.into());
            }
            if driver
                .http
                .get(format!("{}/status", driver.base))
                .timeout(Duration::from_millis(300))
                .send()
                .await
                .is_ok()
            {
                ready = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        if !ready {
            return Err(ERROR.into());
        }
        let mut args = vec![
            format!("--user-data-dir={}", profile.display()),
            "--no-first-run".into(),
        ];
        if !visible {
            args.push("--headless=new".into());
        }
        let response = driver
            .request(
                Method::POST,
                "/session",
                Some(json!({"capabilities":{"alwaysMatch":{
                    "browserName":"MicrosoftEdge","ms:edgeOptions":{"args":args},
                    "timeouts":{"pageLoad":20000,"script":10000,"implicit":0}
                }}})),
            )
            .await?;
        let id = response["sessionId"].as_str().ok_or(ERROR)?;
        if id.is_empty()
            || id.len() > 128
            || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err(ERROR.into());
        }
        driver.session = id.to_owned();
        Ok(driver)
    }
    async fn request(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        let mut request = self.http.request(method, format!("{}{path}", self.base));
        if let Some(body) = body {
            request = request.json(&body);
        }
        let mut response = request.send().await.map_err(|_| ERROR)?;
        if !response.status().is_success() {
            return Err(ERROR.into());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| ERROR)? {
            if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
                return Err(ERROR.into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| ERROR)?;
        Ok(value["value"].clone())
    }
    async fn command(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        self.request(method, &format!("/session/{}{path}", self.session), body)
            .await
    }
    pub async fn navigate(&self, path: &'static str) -> Result<()> {
        self.command(
            Method::POST,
            "/url",
            Some(json!({"url":format!("{ORIGIN}{path}")})),
        )
        .await?;
        Ok(())
    }
    pub async fn script(&self, script: &'static str, args: Value) -> Result<Value> {
        self.command(
            Method::POST,
            "/execute/sync",
            Some(json!({"script":format!("if(location.origin!==\"{ORIGIN}\") return null;\n{script}"),"args":args})),
        )
        .await
    }
    // The same-origin guard always runs before extracting page data or clicking.
    pub async fn portal(&self) -> Result<bool> {
        let url = self.command(Method::GET, "/url", None).await?;
        let url = url.as_str().unwrap_or("");
        let parsed = reqwest::Url::parse(url).map_err(|_| SIGN_IN)?;
        if parsed.origin().ascii_serialization() != ORIGIN {
            return Err(SIGN_IN.into());
        }
        if ["captcha", "login", "signin", "sign-in"]
            .iter()
            .any(|part| parsed.path().to_lowercase().contains(part))
        {
            return Err(SIGN_IN.into());
        }
        let value = self.script("return [...document.querySelectorAll('button')].some(b=>(b.getAttribute('aria-label')||b.innerText).trim()==='Notice') && [...document.querySelectorAll('button')].some(b=>(b.getAttribute('aria-label')||b.innerText).trim()==='Tracker');", json!([])).await?;
        Ok(value == true)
    }
    pub async fn wait_portal(&self) -> Result<()> {
        for _ in 0..50 {
            if self.portal().await? {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Err("Haveloc did not show the signed-in navigation.".into())
    }
    pub async fn wait(&self, script: &'static str, args: Value) -> Result<Value> {
        for _ in 0..50 {
            self.wait_portal().await?;
            let result = self.script(script, args.clone()).await?;
            if !result.is_null() {
                return Ok(result);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        Err("Haveloc's page did not finish loading or its layout changed.".into())
    }
    pub async fn close(self) {
        if !self.session.is_empty() {
            let _ = self.command(Method::DELETE, "", None).await;
        }
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
