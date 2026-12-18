//! Only the app's main window can invoke these typed Haveloc actions.
use san_core::haveloc::{Haveloc, Status};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn haveloc_status(portal: State<'_, Haveloc>) -> Result<Status, String> {
    portal.status()
}
#[tauri::command]
pub async fn haveloc_driver(portal: State<'_, Haveloc>) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let file = rfd::AsyncFileDialog::new()
            .set_title("Choose official Microsoft Edge WebDriver")
            .add_filter("Microsoft Edge WebDriver", &["exe"])
            .pick_file()
            .await;
        if let Some(file) = file {
            portal.configure(file.path())?;
            return Ok(true);
        }
        Ok(false)
    }
    #[cfg(not(windows))]
    {
        let _ = portal;
        Err("Haveloc setup requires Windows.".into())
    }
}
#[tauri::command]
pub async fn haveloc_resume(portal: State<'_, Haveloc>) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        let file = rfd::AsyncFileDialog::new()
            .set_title("Choose your latest resume PDF")
            .add_filter("PDF", &["pdf"])
            .pick_file()
            .await;
        file.map(|f| portal.choose_resume(f.path())).transpose()
    }
    #[cfg(not(windows))]
    {
        let _ = portal;
        Err("Resume selection requires Windows.".into())
    }
}
#[tauri::command]
pub async fn haveloc_login(portal: State<'_, Haveloc>) -> Result<(), String> {
    portal.login().await
}
#[tauri::command]
pub async fn haveloc_finish(portal: State<'_, Haveloc>, confirm: bool) -> Result<(), String> {
    portal.finish_browser(confirm).await
}
#[tauri::command]
pub fn haveloc_schedule(
    portal: State<'_, Haveloc>,
    worker: State<'_, crate::agent::Worker>,
    enabled: bool,
) -> Result<(), String> {
    portal.enable(enabled)?;
    worker.wake();
    Ok(())
}
#[tauri::command]
pub fn haveloc_acknowledge(app: AppHandle, portal: State<'_, Haveloc>) -> Result<(), String> {
    portal.acknowledge()?;
    if let Some(tray) = app.tray_by_id("san-tray") {
        let _ = tray.set_tooltip(Some("SAN AI · Local scheduler"));
    }
    let _ = app.emit("haveloc-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn haveloc_check(app: AppHandle, portal: State<'_, Haveloc>) -> Result<Status, String> {
    let result = portal.check().await;
    let _ = app.emit("haveloc-changed", ());
    result?;
    portal.status()
}
#[tauri::command]
pub async fn haveloc_chat(app: AppHandle, portal: State<'_, Haveloc>) -> Result<String, String> {
    let result = portal.check().await;
    let _ = app.emit("haveloc-changed", ());
    result.map(|r| r.answer())
}
#[tauri::command]
pub async fn haveloc_review(
    portal: State<'_, Haveloc>,
    index: usize,
    checked_at: u64,
) -> Result<(), String> {
    portal.review_job(index, checked_at).await
}
pub fn tick(app: &AppHandle) -> bool {
    let portal = app.state::<Haveloc>();
    if portal.claim_due() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let portal = app.state::<Haveloc>();
            let message = match portal.check().await {
                Ok(report) => format!(
                    "Haveloc: {} open, {} new notices, {} job updates, {} tracker changes",
                    report.snapshot.open.len(),
                    report.new_notices.len(),
                    report.new_jobs.len(),
                    report.tracker_changes.len()
                ),
                Err(_) => "Haveloc check needs attention. Open Integrations.".into(),
            };
            if let Some(tray) = app.tray_by_id("san-tray") {
                let _ = tray.set_tooltip(Some(message));
            }
            let _ = app.emit("haveloc-changed", ());
        });
    }
    portal.timed()
}
