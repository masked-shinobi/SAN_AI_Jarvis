use google::chat::{route_with_context, Intent, Pending, Proposal};
use san_core::google::changes::Label;
use san_core::google::{self, Access, Account, Event, Mail, MailContext, Preview};
use san_core::ollama::Ollama;
use tauri::ipc::Channel;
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
    pending: Mutex<Pending>,
    last_mail: Mutex<Option<MailContext>>,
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
    let mut ids = state.ids.lock().await;
    ids.clear();
    state.pending.lock().await.clear();
    state.last_mail.lock().await.take();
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

#[tauri::command]
pub async fn chat_route(
    state: State<'_, Google>,
    prompt: String,
    midnights: [i64; 4],
    previous: Option<u32>,
) -> Result<Option<Proposal>, String> {
    let _guard = state.ids.lock().await;
    let intent = {
        let mut recent = state.last_mail.lock().await;
        if recent.as_ref().is_some_and(MailContext::expired) {
            recent.take();
        }
        let context = recent.as_ref().filter(|c| c.matches(previous));
        route_with_context(&prompt, midnights, context)?
    };
    match intent {
        Intent::Chat => Ok(None),
        Intent::Notion => Ok(Some(Proposal::Notion)),
        Intent::Document => Ok(Some(Proposal::Document)),
        Intent::Google(plan) => {
            let access = saved()?
                .ok_or("Connect Google in Integrations → Gmail & Calendar, then try again.")?
                .access;
            plan.check_access(access)?;
            Ok(Some(state.pending.lock().await.stage(plan)))
        }
    }
}

#[tauri::command]
pub async fn discard_read(state: State<'_, Google>, id: u32) -> Result<(), String> {
    let _ = state.pending.lock().await.take(id);
    Ok(())
}

#[tauri::command]
pub async fn chat_read(
    state: State<'_, Google>,
    client: State<'_, Ollama>,
    id: u32,
    model: String,
    summarize: bool,
    cloud_model: Option<String>,
    details: Option<bool>,
    reply: Channel<String>,
) -> Result<Option<u32>, String> {
    let _guard = state.ids.lock().await;
    let plan = state.pending.lock().await.take(id)?;
    let preview = plan.preview_number();
    let mut next = None;
    let name = plan.name();
    let read = plan.fetch(account()?, id, &mut next, details.unwrap_or(false));
    let emit = |text: &str| reply.send(text.to_owned()).is_ok();
    if let Some(remote) = cloud_model {
        if !name.starts_with("gmail_") || !summarize {
            return Err("Only an approved Gmail summary may use cloud.".into());
        }
        client.cloud_mail(&remote, read, emit).await?;
    } else {
        client
            .approved_read(&model, name, summarize, read, emit)
            .await?;
    }
    let mut last = state.last_mail.lock().await;
    if let Some(number) = preview {
        if let Some(c) = last.as_mut() {
            c.select(number);
        }
    } else {
        *last = next;
    }
    Ok(last.as_ref().map(MailContext::id))
}

#[tauri::command]
pub async fn open_briefing(
    state: State<'_, Google>,
    tasks: State<'_, san_core::Tasks>,
    id: Option<i64>,
    sources: google::briefing::Sources,
) -> Result<google::briefing::Report, String> {
    // Serialize Google reads with account switches, without blocking local-only reports.
    let _guard = if sources.needs_google() {
        Some(state.ids.lock().await)
    } else {
        None
    };
    tasks.briefing(id, sources, account).await
}

#[tauri::command]
pub async fn skill_inbox(state: State<'_, Google>) -> Result<Vec<Mail>, String> {
    let mut ids = state.ids.lock().await;
    ids.clear();
    let messages = google::changes::recent(account()?).await?;
    ids.extend(messages.iter().map(|m| m.id.clone()));
    Ok(messages)
}

#[tauri::command]
pub async fn skill_label(
    tasks: State<'_, san_core::Tasks>,
    version: i64,
    state: State<'_, Google>,
    id: String,
    action: google::changes::Label,
) -> Result<(), String> {
    let mut ids = state.ids.lock().await;
    if !ids.contains(&id) {
        return Err("Refresh inbox and select a message first.".into());
    }
    ids.clear();
    tasks.allow_skill(
        match &action {
            Label::MarkRead => "mark_read",
            Label::MarkUnread => "mark_unread",
            Label::Star => "star",
            Label::Unstar => "unstar",
        },
        version,
    )?;
    google::changes::change(account()?, &id, action).await?;
    Ok(())
}

#[tauri::command]
pub async fn skill_draft(
    tasks: State<'_, san_core::Tasks>,
    version: i64,
    state: State<'_, Google>,
    subject: String,
    body: String,
) -> Result<(), String> {
    let _guard = state.ids.lock().await;
    tasks.allow_skill("draft", version)?;
    google::changes::draft(account()?, &subject, &body).await?;
    Ok(())
}
