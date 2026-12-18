//! One desktop process owns the task database, window, tray and scheduler.
//! The worker never depends on WebView timers or an available model.
use san_core::{
    scheduler::{Board, ScheduleInput},
    Tasks,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{sync_channel, RecvTimeoutError, SyncSender},
};
use std::time::Duration;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, State,
};

pub struct Worker {
    wake: SyncSender<()>,
    failed: AtomicBool,
}

impl Worker {
    pub fn wake(&self) {
        let _ = self.wake.try_send(());
    }
}

pub fn reveal(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn start(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let show = MenuItem::with_id(app, "show", "Open SAN AI", true, None::<&str>)?;
    let quit = MenuItem::with_id(
        app,
        "quit",
        "Quit SAN AI and stop schedules",
        true,
        None::<&str>,
    )?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let icon = app
        .default_window_icon()
        .ok_or("Missing SAN AI icon")?
        .clone();
    TrayIconBuilder::with_id("san-tray")
        .icon(icon)
        .tooltip("SAN AI · Local scheduler")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => reveal(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    let (wake, requests) = sync_channel(1);
    app.manage(Worker {
        wake,
        failed: AtomicBool::new(false),
    });
    let handle = app.handle().clone();
    std::thread::Builder::new()
        .name("san-scheduler".to_owned())
        .spawn(move || {
            let mut launch = true;
            loop {
                let worker = handle.state::<Worker>();
                let (timed, notify) = match handle.state::<Tasks>().tick(launch) {
                    Ok(tick) => {
                        let recovered = worker.failed.swap(false, Ordering::Relaxed);
                        let changed = tick.changed || recovered || launch;
                        launch = false;
                        (tick.timed, changed)
                    }
                    Err(_) => (true, !worker.failed.swap(true, Ordering::Relaxed)),
                };
                if notify {
                    let _ = handle.emit("schedule-changed", ());
                }
                // Sleep indefinitely when paused or when no timed schedule is active.
                if crate::haveloc::tick(&handle) || timed {
                    if let Err(RecvTimeoutError::Disconnected) =
                        requests.recv_timeout(Duration::from_secs(20))
                    {
                        break;
                    }
                } else if requests.recv().is_err() {
                    break;
                }
            }
        })?;
    if !std::env::args_os().skip(1).any(|arg| arg == "--background") {
        app.get_webview_window("main")
            .ok_or("Missing main window")?
            .show()?;
    }
    Ok(())
}
#[tauri::command]
pub fn hide_to_tray(window: tauri::WebviewWindow) -> Result<(), &'static str> {
    window.hide().map_err(|_| "Could not hide the window.")
}

#[tauri::command]
pub fn schedule_board(
    tasks: State<Tasks>,
    worker: State<Worker>,
) -> Result<(Board, bool), &'static str> {
    Ok((tasks.board()?, worker.failed.load(Ordering::Relaxed)))
}
#[tauri::command]
pub fn add_schedule(
    tasks: State<Tasks>,
    worker: State<Worker>,
    input: ScheduleInput,
) -> Result<(), &'static str> {
    tasks.schedule(input)?;
    let _ = worker.wake.try_send(());
    Ok(())
}
#[tauri::command]
pub fn change_schedule(
    tasks: State<Tasks>,
    worker: State<Worker>,
    id: i64,
    action: String,
) -> Result<(), &'static str> {
    tasks.change_schedule(id, &action)?;
    let _ = worker.wake.try_send(());
    Ok(())
}
#[tauri::command]
pub fn pause_all(
    tasks: State<Tasks>,
    worker: State<Worker>,
    paused: bool,
) -> Result<(), &'static str> {
    tasks.pause_all(paused)?;
    let _ = worker.wake.try_send(());
    Ok(())
}
#[tauri::command]
pub fn decide_run(tasks: State<Tasks>, id: i64, approve: bool) -> Result<(), &'static str> {
    tasks.decide_run(id, approve)
}

// Only a user action in the settings screen may request a change. The app
// supplies the executable and arguments. They never come from the webview.
#[tauri::command]
pub fn startup(enabled: Option<bool>) -> Result<bool, &'static str> {
    #[cfg(windows)]
    {
        use auto_launch::{AutoLaunch, WindowsEnableMode};
        let msg = "Could not check or update Windows sign-in startup.";
        let path = std::env::current_exe().map_err(|_| msg)?;
        let entry = AutoLaunch::new(
            "SAN AI",
            path.to_str().ok_or(msg)?,
            WindowsEnableMode::CurrentUser,
            &["--background"],
        );
        match enabled {
            Some(true) => entry.enable().map_err(|_| msg)?,
            Some(false) => entry.disable().map_err(|_| msg)?,
            None => {}
        }
        entry.is_enabled().map_err(|_| msg)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("Sign-in startup requires Windows.")
    }
}
