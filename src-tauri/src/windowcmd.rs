use crate::desktop::{self, Host};
use crate::error::AppError;
use std::path::Path;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn fail(err: AppError) -> String {
    err.message
}

#[tauri::command]
fn home(host: tauri::State<'_, Host>) -> desktop::HomeView {
    desktop::home_view(&host.git, &host.store, host.git_ok)
}

#[tauri::command]
fn set_share_root(host: tauri::State<'_, Host>, path: String) -> Result<(), String> {
    desktop::set_share_root(&host.git, &host.store, &path).map_err(fail)
}

#[tauri::command]
fn open_project(
    host: tauri::State<'_, Host>,
    project_id: String,
) -> Result<desktop::Opened, String> {
    desktop::open_project(&host.git, &host.store, host.git_ok, &project_id).map_err(fail)
}

#[tauri::command]
fn pull(host: tauri::State<'_, Host>, project_id: String) -> Result<desktop::FlowDone, String> {
    desktop::do_pull(&host.git, &host.store, host.git_ok, &project_id).map_err(fail)
}

#[tauri::command]
fn commit(
    host: tauri::State<'_, Host>,
    project_id: String,
    paths: Vec<String>,
    note: String,
) -> Result<desktop::FlowDone, String> {
    desktop::do_commit(
        &host.git,
        &host.store,
        host.git_ok,
        &project_id,
        &paths,
        &note,
    )
    .map_err(fail)
}

#[tauri::command]
fn push_branch(
    host: tauri::State<'_, Host>,
    project_id: String,
) -> Result<desktop::FlowDone, String> {
    desktop::do_push(&host.git, &host.store, host.git_ok, &project_id).map_err(fail)
}

#[tauri::command]
fn handover(host: tauri::State<'_, Host>, project_id: String) -> Result<desktop::FlowDone, String> {
    desktop::do_handover(&host.git, &host.store, host.git_ok, &project_id).map_err(fail)
}

#[tauri::command]
fn finish_conflict(
    host: tauri::State<'_, Host>,
    project_id: String,
    note: String,
) -> Result<desktop::FlowDone, String> {
    desktop::do_finish(&host.git, &host.store, host.git_ok, &project_id, &note).map_err(fail)
}

#[tauri::command]
fn cancel_conflict(
    host: tauri::State<'_, Host>,
    project_id: String,
) -> Result<desktop::FlowDone, String> {
    desktop::do_cancel(&host.git, &host.store, host.git_ok, &project_id).map_err(fail)
}

#[tauri::command]
fn use_share_version(
    host: tauri::State<'_, Host>,
    project_id: String,
    relative: String,
) -> Result<desktop::ConflictView, String> {
    desktop::use_share(&host.git, &host.store, host.git_ok, &project_id, &relative).map_err(fail)
}

#[tauri::command]
fn html_preview(
    app: tauri::AppHandle,
    host: tauri::State<'_, Host>,
    project_id: String,
    preview_path: String,
) -> Result<desktop::HtmlSource, String> {
    let source = desktop::preview_html(
        &host.git,
        &host.store,
        host.git_ok,
        &project_id,
        &preview_path,
    )
    .map_err(fail)?;
    let _ = app
        .asset_protocol_scope()
        .allow_directory(Path::new(&source.directory), true);
    Ok(source)
}

#[tauri::command]
fn block(host: tauri::State<'_, Host>, project_id: String) -> Result<desktop::BlockView, String> {
    desktop::block_view(&host.git, &host.store, host.git_ok, &project_id).map_err(fail)
}

#[tauri::command]
fn scan(host: tauri::State<'_, Host>) -> desktop::ScanView {
    desktop::scan_view(&host.git, &host.store)
}

#[tauri::command]
fn add_local_folder(
    host: tauri::State<'_, Host>,
    path: String,
) -> Result<desktop::ScanView, String> {
    desktop::add_local_folder(&host.git, &host.store, &path).map_err(fail)
}

#[tauri::command]
fn link_pair(
    host: tauri::State<'_, Host>,
    local_path: String,
    remote_path: String,
) -> Result<desktop::LinkDone, String> {
    desktop::link_pair(&host.git, &host.store, &local_path, &remote_path).map_err(fail)
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    desktop::open_path(Path::new(&path)).map_err(fail)
}

#[tauri::command]
fn launch_opendesign() -> Result<(), String> {
    desktop::launch_opendesign().map_err(fail)
}

#[tauri::command]
fn diagnostics(host: tauri::State<'_, Host>, project_id: String) -> Result<String, String> {
    desktop::diagnostics_for(&host.git, &host.store, Some(&project_id), VERSION).map_err(fail)
}

#[tauri::command]
fn pick_folder(app: tauri::AppHandle) -> Option<String> {
    app.dialog()
        .file()
        .set_title("添加本机文件夹")
        .blocking_pick_folder()
        .map(|picked| picked.to_string())
}

pub fn run() {
    let host = Host::boot();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(host)
        .invoke_handler(tauri::generate_handler![
            home,
            set_share_root,
            open_project,
            pull,
            commit,
            push_branch,
            handover,
            finish_conflict,
            cancel_conflict,
            use_share_version,
            html_preview,
            block,
            scan,
            add_local_folder,
            link_pair,
            open_path,
            launch_opendesign,
            diagnostics,
            pick_folder
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("{err}");
            std::process::exit(1);
        });
}
