use san_core::google::{self, Access, Account, Event, Mail, Preview};
use tauri::State;
use tokio::sync::{oneshot, Mutex};

#[cfg(windows)]
use google::windows::{forget, saved};
#[cfg(not(windows))]
fn saved() -> Result<Option<Account>, &'static str> {
    Err("Google requires Windows.")
}

#[derive(Default)]
pub struct Google {
    // Serialize reads with disconnect and bind previews to the last inbox list.
    ids: Mutex<Vec<String>>,
    cancel: Mutex<Option<oneshot::Sender<()>>>,
}

fn account() -> Result<Account, String> {
    saved()?.ok_or_else(|| "Connect Google first.".into())
}

#[tauri::command]
pub async fn google_status(state: State<'_, Google>) -> Result<Option<Access>, &'static str> {
    let _guard = state.ids.lock().await;
    Ok(saved()?.map(|a| a.access))
}

#[tauri::command]
pub async fn google_connect(
    state: State<'_, Google>,
    access: Access,
) -> Result<Option<Access>, &'static str> {
    let mut ids = state.ids.lock().await;
    if saved()?.is_some() {
        return Err("Disconnect before changing permissions.");
    }
    ids.clear();
    #[cfg(windows)]
    {
        let (tx, rx) = oneshot::channel();
        *state.cancel.lock().await = Some(tx);
        let result = tokio::select! {
            biased;
            _ = rx => Ok(None),
            output = async {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .set_title("Choose your Google Desktop OAuth client JSON")
                    .add_filter("Google OAuth desktop client",&["json"]).pick_file().await else {return Ok(None)};
                google::windows::connect(file.path(),access).await.map(Some)
            } => output
        };
        state.cancel.lock().await.take();
        result
    }
    #[cfg(not(windows))]
    {
        let _ = access;
        Err("Google requires Windows.")
    }
}

#[tauri::command]
pub async fn google_cancel(state: State<'_, Google>) -> Result<(), &'static str> {
    if let Some(tx) = state.cancel.lock().await.take() {
        let _ = tx.send(());
    }
    Ok(())
}

#[tauri::command]
pub async fn google_disconnect(state: State<'_, Google>) -> Result<(), &'static str> {
    state.ids.lock().await.clear();
    #[cfg(windows)]
    return forget();
    #[cfg(not(windows))]
    Err("Google requires Windows.")
}

#[tauri::command]
pub async fn google_unread(state: State<'_, Google>) -> Result<Vec<Mail>, String> {
    let mut ids = state.ids.lock().await;
    ids.clear();
    let mail = google::unread(account()?).await?;
    ids.extend(mail.iter().map(|m| m.id.clone()));
    Ok(mail)
}

#[tauri::command]
pub async fn google_preview(state: State<'_, Google>, id: String) -> Result<Preview, String> {
    let ids = state.ids.lock().await;
    if !ids.contains(&id) {
        return Err("Load unread mail and select a message.".into());
    }
    google::preview(account()?, id).await
}

#[tauri::command]
pub async fn google_events(state: State<'_, Google>) -> Result<Vec<Event>, String> {
    let _guard = state.ids.lock().await;
    google::events(account()?).await
}
