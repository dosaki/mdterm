//! Updating mdterm from the release feed (`latest.json` on GitHub), with
//! Tauri's updater. The check runs here, not in the page, so the page's CSP
//! needs no GitHub host. The page asks `update_check` at start and every 6
//! hours, and `update_install` when the user clicks "Update to v...".

use std::sync::Mutex;

use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The update the last check found, for `update_install` to take.
#[derive(Default)]
pub struct Pending(pub Mutex<Option<Update>>);

/// The newer version's number (no leading "v") or `None`. A failure (no
/// network, no feed yet, an unsigned build) is logged and reads as `None`.
#[tauri::command]
pub async fn update_check(app: AppHandle, pending: State<'_, Pending>) -> Result<Option<String>, ()> {
    // A debug build never updates itself.
    if cfg!(debug_assertions) {
        return Ok(None);
    }
    let checked = match app.updater() {
        Ok(u) => u.check().await.map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    match checked {
        Ok(found) => {
            let version = found.as_ref().map(|u| u.version.clone());
            *pending.0.lock().unwrap() = found;
            Ok(version)
        }
        Err(e) => {
            eprintln!("mdterm: update check failed: {e}");
            Ok(None)
        }
    }
}

/// Downloads and installs the update the last check found, then restarts.
#[tauri::command]
pub async fn update_install(app: AppHandle, pending: State<'_, Pending>) -> Result<(), String> {
    // Cloned, not taken: a failed install leaves it for the retry.
    let Some(found) = pending.0.lock().unwrap().clone() else {
        return Err("No update is waiting.".into());
    };
    eprintln!("mdterm: installing {}", found.version);
    found.download_and_install(|_, _| {}, || {}).await.map_err(|e| {
        let m = format!("the update failed: {e}");
        eprintln!("mdterm: {m}");
        m
    })?;
    *pending.0.lock().unwrap() = None;
    app.restart();
}
