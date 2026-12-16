#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use san_core::{
    ollama::{Message, Ollama},
    Task, Tasks,
};
use std::sync::Mutex;
use sysinfo::System;
use tauri::{ipc::Channel, Manager, State};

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

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let path = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&path)?;
            app.manage(Tasks::open(&path.join("san.sqlite3"))?);
            app.manage(Ollama::new()?);
            app.manage(Mutex::new(System::new()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_tasks, add_task, set_done, models, chat, stop, metrics
        ])
        .run(tauri::generate_context!())
        .expect("SAN AI could not start");
}
