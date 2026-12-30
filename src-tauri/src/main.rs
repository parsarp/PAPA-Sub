#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use papa_sub::{
    Settings,
    queue::{Queue, Snapshot},
    translation,
};
use std::{io::Read, path::PathBuf, sync::Arc};
use tauri::{Manager, State};
type App<'a> = State<'a, Arc<Queue>>;
type Response<T = ()> = Result<T, String>;
fn message(error: anyhow::Error) -> String {
    format!("{error:#}")
}

#[tauri::command]
fn snapshot(queue: App<'_>, history: bool) -> Response<Snapshot> {
    queue.snapshot(history).map_err(message)
}

#[tauri::command]
async fn add(queue: App<'_>, paths: Vec<PathBuf>) -> Response<usize> {
    let queue = queue.inner().clone();
    tauri::async_runtime::spawn_blocking(move || queue.add(paths))
        .await
        .map_err(|e| e.to_string())?
        .map_err(message)
}
#[tauri::command]
fn control(queue: App<'_>, action: String, id: Option<i64>) -> Response {
    queue.control(&action, id).map_err(message)
}
#[tauri::command]
fn start(queue: App<'_>, settings: Settings) -> Response {
    queue.start(settings).map_err(message)
}
#[tauri::command]
fn download(queue: App<'_>) -> Response {
    queue.download().map_err(message)
}
#[tauri::command]
fn download_translation(queue: App<'_>) -> Response {
    queue.download_translation().map_err(message)
}
#[tauri::command]
async fn milmmt_hardware(queue: App<'_>) -> Response<(bool, usize)> {
    let queue = queue.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        (
            queue.cuda_available(),
            translation::MilmmtMode::auto_threads(),
        )
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
fn preview(
    queue: App<'_>,
    id: i64,
    mode: translation::MilmmtMode,
) -> Response<(String, Option<String>)> {
    let path = translation::english(&queue.path(id).map_err(message)?);
    let fa = mode.output(&path);
    let read = |file: &std::path::Path| -> Response<String> {
        let mut buf = vec![];
        std::fs::File::open(file)
            .and_then(|f| f.take(512000).read_to_end(&mut buf))
            .map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    };
    Ok((read(&path)?, fa.is_file().then(|| read(&fa)).transpose()?))
}
#[tauri::command]
fn reveal(queue: App<'_>, id: i64) -> Response {
    let file = queue.path(id).map_err(message)?;
    let dir = file.parent().ok_or("Missing directory")?;
    #[cfg(windows)]
    let cmd = "explorer.exe";
    #[cfg(not(windows))]
    let cmd = "xdg-open";
    let mut child = std::process::Command::new(cmd)
        .arg(dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let runtime = if cfg!(debug_assertions) {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            } else {
                app.path().resource_dir()?
            }
            .join("runtime");
            app.manage(Queue::with_runtime(
                app.path().app_local_data_dir()?,
                runtime,
            )?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            add,
            control,
            start,
            download,
            download_translation,
            preview,
            milmmt_hardware,
            reveal
        ])
        .run(tauri::generate_context!())
        .expect("Could not start PAPA-Sub")
}
