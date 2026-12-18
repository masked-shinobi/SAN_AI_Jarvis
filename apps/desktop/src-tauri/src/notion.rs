#[cfg(windows)]
use san_core::notion::windows::{connect, disconnect, saved};
use san_core::notion::{Excerpt, Page, Pages, Token};
use tauri::State;
use tokio::sync::Mutex;
#[cfg(not(windows))]
fn saved() -> Result<Option<Token>, &'static str> {
    Err("Notion requires Windows.")
}

#[derive(Default)]
pub struct Notion(Mutex<Pages>);
fn token() -> Result<Token, &'static str> {
    saved()?.ok_or("Connect Notion first.")
}

#[tauri::command]
pub fn notion_status() -> Result<bool, &'static str> {
    Ok(saved()?.is_some())
}
#[tauri::command]
pub async fn notion_connect(state: State<'_, Notion>) -> Result<bool, &'static str> {
    let mut pages = state.0.lock().await;
    pages.clear();
    if saved()?.is_some() {
        return Err("Disconnect before changing Notion accounts.");
    }
    #[cfg(windows)]
    {
        let Some(file) = rfd::AsyncFileDialog::new()
            .set_title("Choose a private Notion .token file")
            .add_filter("Notion token", &["token"])
            .pick_file()
            .await
        else {
            return Ok(false);
        };
        connect(file.path()).await?;
        Ok(true)
    }
    #[cfg(not(windows))]
    Err("Notion requires Windows.")
}
#[tauri::command]
pub async fn notion_clear(state: State<'_, Notion>) -> Result<(), &'static str> {
    state.0.lock().await.clear();
    Ok(())
}
#[tauri::command]
pub async fn notion_disconnect(state: State<'_, Notion>) -> Result<(), &'static str> {
    let mut pages = state.0.lock().await;
    pages.clear();
    #[cfg(windows)]
    return disconnect();
    #[cfg(not(windows))]
    Err("Notion requires Windows.")
}
#[tauri::command]
pub async fn notion_search(
    state: State<'_, Notion>,
    query: String,
) -> Result<Vec<Page>, &'static str> {
    state.0.lock().await.search(token()?, &query).await
}
#[tauri::command]
pub async fn notion_read(state: State<'_, Notion>, key: u32) -> Result<Excerpt, &'static str> {
    state.0.lock().await.read(token()?, key).await
}
