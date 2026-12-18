#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod documents;
mod google;
mod haveloc;
mod notion;
use san_core::{
    memory::{Entry, SavedTurn},
    ollama::{Message, Ollama},
    Task, Tasks,
};
use std::sync::Mutex;
use sysinfo::System;
use tauri::{ipc::Channel, Manager, State};

#[tauri::command]
fn router_status() -> Result<bool, &'static str> {
    san_core::openrouter::connected()
}
#[tauri::command]
async fn router_connect(key: String) -> Result<(), &'static str> {
    san_core::openrouter::connect(key).await
}
#[tauri::command]
fn router_clear() -> Result<(), &'static str> {
    san_core::openrouter::clear()
}
#[tauri::command]
async fn router_models() -> Result<Vec<String>, &'static str> {
    san_core::openrouter::models().await
}
#[tauri::command]
async fn router_chat(
    client: State<'_, Ollama>,
    model: String,
    prompt: String,
    plan: bool,
) -> Result<String, (String, bool)> {
    san_core::openrouter::chat(&client, &model, &prompt, plan).await
}

#[tauri::command]
fn list_tasks(tasks: State<Tasks>) -> Result<Vec<Task>, &'static str> {
    tasks.list()
}
#[tauri::command]
fn add_task(tasks: State<Tasks>, title: String) -> Result<(), &'static str> {
    tasks.add(&title)
}
#[tauri::command]
fn set_done(tasks: State<Tasks>, id: i64, done: bool) -> Result<(), &'static str> {
    tasks.set_done(id, done)
}

#[tauri::command]
fn edit_task(
    tasks: State<Tasks>,
    id: i64,
    title: String,
    pinned: bool,
) -> Result<(), &'static str> {
    tasks.edit_task(id, &title, pinned)
}
#[tauri::command]
fn save_memory(
    tasks: State<Tasks>,
    title: String,
    turns: Option<Vec<SavedTurn>>,
) -> Result<(), &'static str> {
    tasks.save_memory(&title, turns)
}
#[tauri::command]
fn list_memories(tasks: State<Tasks>) -> Result<Vec<Entry>, &'static str> {
    tasks.memories()
}
#[tauri::command]
fn read_chat(tasks: State<Tasks>, id: i64) -> Result<Vec<SavedTurn>, &'static str> {
    tasks.read_chat(id)
}
#[tauri::command]
fn delete_memory(tasks: State<Tasks>, id: i64) -> Result<(), &'static str> {
    tasks.delete_memory(id)
}

#[tauri::command]
async fn models(client: State<'_, Ollama>) -> Result<Vec<String>, String> {
    client.models().await
}
#[tauri::command]
async fn chat(
    client: State<'_, Ollama>,
    model: String,
    messages: Vec<Message>,
    plan: bool,
    reply: Channel<String>,
) -> Result<(), String> {
    client
        .chat(model, messages, plan, |text| {
            reply.send(text.to_owned()).is_ok()
        })
        .await
}
#[tauri::command]
fn stop(client: State<Ollama>) {
    client.stop()
}

#[tauri::command]
fn metrics(system: State<Mutex<System>>) -> (u64, u64, f32) {
    let mut sys = system.lock().unwrap();
    sys.refresh_memory();
    sys.refresh_cpu_usage();
    (
        sys.used_memory(),
        sys.total_memory(),
        sys.global_cpu_usage(),
    )
}

#[tauri::command]
fn skill_history(
    tasks: State<Tasks>,
    action: String,
) -> Result<Vec<san_core::skills::Revision>, &'static str> {
    tasks.revisions(&action)
}
#[tauri::command]
fn skill_save(
    tasks: State<Tasks>,
    action: String,
    version: i64,
    enabled: bool,
) -> Result<(), &'static str> {
    tasks.revise(&action, version, enabled)
}
#[tauri::command]
async fn india_pm() -> Result<String, &'static str> {
    san_core::skills::india_pm().await
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|arg| arg == "--background") {
                agent::reveal(app);
            }
        }))
        .setup(|app| {
            let path = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&path)?;
            app.manage(Tasks::open(&path.join("san.sqlite3"))?);
            app.manage(Ollama::new()?);
            app.manage(san_core::haveloc::Haveloc::new(path.join("haveloc")));
            app.manage(san_core::documents::Documents::default());
            app.manage(google::Google::default());
            app.manage(notion::Notion::default());
            app.manage(Mutex::new(System::new()));
            agent::start(app)
        })
        .invoke_handler(tauri::generate_handler![
            documents::connect_documents,
            documents::disconnect_documents,
            documents::choose_document,
            documents::read_document_once,
            documents::clear_document,
            google::google_status,
            google::open_briefing,
            haveloc::haveloc_status,
            haveloc::haveloc_driver,
            haveloc::haveloc_resume,
            haveloc::haveloc_login,
            haveloc::haveloc_finish,
            haveloc::haveloc_schedule,
            haveloc::haveloc_acknowledge,
            haveloc::haveloc_check,
            haveloc::haveloc_chat,
            haveloc::haveloc_review,
            notion::notion_status,
            notion::notion_connect,
            notion::notion_disconnect,
            notion::notion_clear,
            notion::notion_search,
            notion::notion_read,
            google::chat_route,
            google::chat_read,
            google::discard_read,
            google::google_connect,
            google::google_cancel,
            google::google_disconnect,
            google::google_unread,
            google::google_preview,
            google::google_events,
            agent::hide_to_tray,
            agent::startup,
            agent::schedule_board,
            agent::add_schedule,
            agent::change_schedule,
            agent::pause_all,
            agent::decide_run,
            list_tasks,
            add_task,
            set_done,
            edit_task,
            save_memory,
            list_memories,
            read_chat,
            delete_memory,
            skill_history,
            skill_save,
            india_pm,
            google::skill_inbox,
            google::skill_label,
            google::skill_draft,
            notion::skill_page,
            router_status,
            router_connect,
            router_clear,
            router_models,
            router_chat,
            models,
            chat,
            stop,
            metrics
        ])
        .run(tauri::generate_context!())
        .expect("SAN AI could not start");
}
