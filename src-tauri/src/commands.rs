use crate::config::{AppConfig, ProxyConfig};
use crate::engine::AppEngine;
use crate::file_lock::{FileLockInfo, FileLockManager};
use crate::privilege::{is_admin, restart_as_admin};
use crate::process::{ProcessInfo, ProcessManager, RunningProcessPortInfo};
use crate::proxy::ProxyClient;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Manager, State};

#[derive(Debug, Serialize, Deserialize)]
pub struct ProxyStatus {
    pub is_running: bool,
    pub is_admin: bool,
}

#[tauri::command]
pub fn check_admin_status() -> bool {
    is_admin()
}

#[tauri::command]
pub fn trigger_restart_as_admin(app: AppHandle) -> Result<(), String> {
    tauri_plugin_single_instance::destroy(&app);
    restart_as_admin(None)
}

#[tauri::command]
pub fn get_config(engine: State<'_, Arc<AppEngine>>) -> AppConfig {
    engine.current_config.read().clone()
}

#[tauri::command]
pub fn save_config(engine: State<'_, Arc<AppEngine>>, config: AppConfig) -> Result<(), String> {
    config.save()?;
    engine.update_config(config);
    Ok(())
}

#[tauri::command]
pub async fn start_proxy(app: AppHandle, engine: State<'_, Arc<AppEngine>>) -> Result<(), String> {
    if !is_admin() {
        // Explicitly release single instance lock before relaunching so elevated process doesn't get blocked
        tauri_plugin_single_instance::destroy(&app);
        return restart_as_admin(Some("--start-proxy"));
    }
    let res = engine.start().await;
    if res.is_ok() {
        update_tray_ui(&app, true);
    }
    res
}

#[tauri::command]
pub fn stop_proxy(app: AppHandle, engine: State<'_, Arc<AppEngine>>) -> Result<(), String> {
    engine.stop();
    update_tray_ui(&app, false);
    Ok(())
}

fn update_tray_ui(app: &AppHandle, running: bool) {
    if let Some(toggle_item) = app.try_state::<MenuItem<tauri::Wry>>() {
        let label = if running { "停止代理服务" } else { "启动代理服务" };
        let _ = toggle_item.set_text(label);
    }
    if let Some(tray) = app.tray_by_id("main_tray") {
        let tip = if running {
            "Marga - 代理服务运行中 (已接管)"
        } else {
            "Marga - 代理已停止"
        };
        let _ = tray.set_tooltip(Some(tip));
    }
}

#[tauri::command]
pub fn get_proxy_status(engine: State<'_, Arc<AppEngine>>) -> ProxyStatus {
    ProxyStatus {
        is_running: engine.is_running.load(Ordering::SeqCst),
        is_admin: is_admin(),
    }
}

#[tauri::command]
pub fn minimize_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.minimize().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn hide_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn exit_app(app: AppHandle, engine: State<'_, Arc<AppEngine>>) -> Result<(), String> {
    engine.stop();
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn list_running_processes() -> Vec<ProcessInfo> {
    ProcessManager::list_running_processes()
}

#[tauri::command]
pub fn list_process_ports() -> Vec<RunningProcessPortInfo> {
    ProcessManager::list_process_ports()
}

#[tauri::command]
pub fn kill_process(pid: u32) -> Result<(), String> {
    ProcessManager::kill_process(pid)
}

#[tauri::command]
pub async fn test_proxy_connection(proxy: ProxyConfig) -> Result<String, String> {
    ProxyClient::test_proxy(&proxy).await
}

/// Query which processes currently hold `file_path` open, via the Windows Restart Manager.
#[tauri::command]
pub fn find_file_lockers(file_path: String) -> Result<Vec<FileLockInfo>, String> {
    FileLockManager::find_locking_processes(&file_path)
}

/// Delete a file outright. Fails with a friendly message if something still has it open.
#[tauri::command]
pub fn delete_file(file_path: String) -> Result<(), String> {
    FileLockManager::delete_file(&file_path)
}

/// Close every process holding `file_path` open, then delete it.
/// Returns the processes that were closed so the UI can report what happened.
#[tauri::command]
pub fn force_delete_file(file_path: String) -> Result<Vec<FileLockInfo>, String> {
    FileLockManager::force_delete_file(&file_path)
}
