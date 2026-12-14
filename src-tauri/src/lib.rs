mod context_menu;
mod ffmpeg;
mod runner;

use ffmpeg::{Conflict, Plan, ProbeInfo};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct Jobs {
    cancel: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    /// Output paths currently being written, so parallel jobs never pick the same file.
    reserved: Mutex<HashSet<PathBuf>>,
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ffmpeg_version() -> Result<String, String> {
    blocking(runner::version).await
}

#[tauri::command]
async fn probe(path: String) -> Result<ProbeInfo, String> {
    blocking(move || runner::probe(Path::new(&path))).await
}

/// Files handed to the app from outside (command line, icon drop, context menu)
/// that the window has not picked up yet.
#[derive(Default)]
struct PendingFiles(Mutex<Vec<String>>);

fn files_from_args(args: impl IntoIterator<Item = String>, cwd: &Path) -> Vec<String> {
    args.into_iter()
        .filter(|a| !a.starts_with('-'))
        .map(|a| {
            let p = PathBuf::from(&a);
            if p.is_absolute() { p } else { cwd.join(p) }
        })
        .filter(|p| p.is_file())
        .map(|p| p.display().to_string())
        .collect()
}

#[tauri::command]
fn take_pending_files(pending: State<'_, PendingFiles>) -> Vec<String> {
    std::mem::take(&mut *pending.0.lock().unwrap())
}

#[tauri::command]
fn context_menu_status() -> bool {
    context_menu::is_installed()
}

#[tauri::command]
fn context_menu_set(enabled: bool) -> Result<bool, String> {
    if enabled {
        context_menu::install()?
    } else {
        context_menu::uninstall()?
    }
    Ok(context_menu::is_installed())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConvertJob {
    id: u64,
    input: String,
    output_dir: Option<String>,
    conflict: Conflict,
    quality: String,
    track: u32,
    duration: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConvertResult {
    status: &'static str,
    output: String,
}

#[derive(Serialize, Clone)]
struct ProgressEvent {
    id: u64,
    percent: f64,
}

#[tauri::command]
async fn convert(
    app: AppHandle,
    jobs: State<'_, Jobs>,
    job: ConvertJob,
) -> Result<ConvertResult, String> {
    let flag = Arc::new(AtomicBool::new(false));
    let id = job.id;
    jobs.cancel.lock().unwrap().insert(id, flag.clone());

    let input = PathBuf::from(&job.input);
    let out_dir = match job.output_dir.as_deref() {
        Some(d) if !d.trim().is_empty() => PathBuf::from(d),
        _ => input.parent().map(Path::to_path_buf).unwrap_or_default(),
    };

    let planned = {
        let mut reserved = jobs.reserved.lock().unwrap();
        let plan = ffmpeg::plan_output(&input, &out_dir, job.conflict, Path::exists, |p| {
            reserved.iter().any(|r| ffmpeg::same_path(r, p))
        });
        if let Plan::Write(p) = &plan {
            reserved.insert(p.clone());
        }
        plan
    };

    let result = match planned {
        Plan::Skip(p) => Ok(ConvertResult {
            status: "skipped",
            output: p.display().to_string(),
        }),
        Plan::Write(target) => {
            let t = target.clone();
            let res = blocking(move || {
                let req = runner::Request {
                    input: &input,
                    target: &t,
                    track: job.track,
                    quality: &job.quality,
                    duration: job.duration,
                };
                let app2 = app.clone();
                let outcome = runner::convert(&req, &flag, move |percent| {
                    let _ = app2.emit("convert-progress", ProgressEvent { id, percent });
                })?;
                Ok(match outcome {
                    runner::Outcome::Done => {
                        let _ = app.emit("convert-progress", ProgressEvent { id, percent: 100.0 });
                        ConvertResult {
                            status: "done",
                            output: t.display().to_string(),
                        }
                    }
                    runner::Outcome::Cancelled => ConvertResult {
                        status: "cancelled",
                        output: String::new(),
                    },
                })
            })
            .await;
            jobs.reserved.lock().unwrap().remove(&target);
            res
        }
    };
    jobs.cancel.lock().unwrap().remove(&id);
    result
}

#[tauri::command]
fn cancel(jobs: State<'_, Jobs>, id: u64) {
    if let Some(flag) = jobs.cancel.lock().unwrap().get(&id) {
        flag.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
fn cancel_all(jobs: State<'_, Jobs>) {
    for flag in jobs.cancel.lock().unwrap().values() {
        flag.store(true, Ordering::Relaxed);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Explorer starts one process per selected file; funnel them all into the first window.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let files = files_from_args(argv.into_iter().skip(1), Path::new(&cwd));
            if !files.is_empty() {
                app.state::<PendingFiles>().0.lock().unwrap().extend(files);
                let _ = app.emit("files-pending", ());
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Jobs::default())
        .manage(PendingFiles::default())
        .setup(|app| {
            let cwd = std::env::current_dir().unwrap_or_default();
            let files = files_from_args(std::env::args().skip(1), &cwd);
            app.state::<PendingFiles>().0.lock().unwrap().extend(files);
            // Re-point an existing menu entry at this executable in case the app was moved or updated.
            if context_menu::is_installed() {
                let _ = context_menu::install();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ffmpeg_version,
            probe,
            take_pending_files,
            context_menu_status,
            context_menu_set,
            convert,
            cancel,
            cancel_all
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
