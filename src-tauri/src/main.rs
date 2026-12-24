#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod browser;
mod commands;
mod crypto;
mod error;
mod legacy;
mod model;
mod perf;
mod proxy;
mod relay;
mod roblox;
mod state;
mod target;

use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Manager, WindowEvent};

use commands::Job;
use model::Status;
use state::App;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

pub fn focus_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The only work that uses cookies without a click, and only when its setting is on. Both are off by default.
pub fn on_unlocked(app: &Arc<App>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.settings().check_on_start {
            let ids = app.read(|v| v.accounts.iter().map(|a| a.id).collect()).unwrap_or_default();
            commands::run_jobs(&app, ids, Job::Check, Duration::from_secs(3)).await;
        }
        let mut skip: Vec<i64> = Vec::new();
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let s = app.settings();
            if !s.auto_refresh {
                continue;
            }
            let old = model::now() - i64::from(s.refresh_days) * DAY_MS;
            let due = app.read(|v| {
                let mut due = v.accounts.iter().filter(|a| !skip.contains(&a.id) && a.status != Status::Expired && a.last_refreshed.unwrap_or(a.added) < old);
                due.next().map(|a| a.id)
            });
            // One account per round.
            if let Ok(Some(id)) = due
                && !commands::run_jobs(&app, vec![id], Job::Refresh, Duration::ZERO).await.is_empty()
            {
                // Not again until the app restarts, and the others wait too.
                skip.push(id);
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        }
    });
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| focus_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|tauri| {
            let dir = tauri.path().app_data_dir()?;
            let app = App::load(tauri.handle().clone(), dir).map_err(|e| format!("{e:?}"))?;
            tauri.manage(app.clone());
            if !app.has_password() && app.unlock(None).is_ok() {
                on_unlocked(&app);
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            // Account windows end with the app.
            if w.label() == "main" && matches!(e, WindowEvent::Destroyed) {
                w.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::unlock,
            commands::set_password,
            commands::add_by_login,
            commands::add_by_cookies,
            commands::import_legacy,
            commands::update_accounts,
            commands::move_accounts,
            commands::remove_accounts,
            commands::copy_cookie,
            commands::copy_password,
            commands::copy_text,
            commands::cookies,
            commands::browse,
            commands::add_proxies,
            commands::rename_proxy,
            commands::remove_proxy,
            commands::test_proxy,
            commands::save_settings,
            commands::roblox_install,
            commands::game_info,
            commands::servers,
            commands::favorite_game,
            commands::forget_game,
            commands::launch,
            commands::stop_launch,
        ])
        .run(tauri::generate_context!())
        .expect("the app could not start");
}
