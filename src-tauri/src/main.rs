//! The window of the app. All work is in the `deagent-core` library.

use deagent_core::about::{About, ABOUT};
use deagent_core::env::{Env, NoRunner};
use deagent_core::model::Report;
use deagent_core::settings::{Appearance, Settings};
use deagent_core::{BackupInfo, Outcome, Running, Session, StepResult};
use std::path::Path;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{async_runtime::spawn_blocking, App, AppHandle, Emitter, Manager, State, Theme};

type Shared<'a> = State<'a, Arc<Session>>;

/// Runs slow work outside the window thread.
async fn work<T: Send + 'static>(
    session: Shared<'_>,
    run: impl FnOnce(&Session) -> T + Send + 'static,
) -> Result<T, String> {
    let session = session.inner().clone();
    spawn_blocking(move || run(&session)).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn scan(app: AppHandle, session: Shared<'_>) -> Result<Arc<Report>, String> {
    work(session, move |s| {
        s.scan(&|step| {
            let _ = app.emit("scan-step", step);
        })
    })
    .await
}

#[tauri::command]
async fn reset(session: Shared<'_>, ids: Vec<String>) -> Result<Outcome, String> {
    work(session, move |s| s.reset(&ids)).await?
}

#[tauri::command]
async fn running(session: Shared<'_>) -> Result<Running, String> {
    work(session, |s| s.running()).await
}

#[tauri::command]
async fn backups(session: Shared<'_>) -> Result<Vec<BackupInfo>, String> {
    work(session, |s| s.backups()).await
}

#[tauri::command]
async fn restore(session: Shared<'_>, id: String) -> Result<Vec<StepResult>, String> {
    work(session, move |s| s.restore(&id)).await?
}

#[tauri::command]
async fn delete_backup(session: Shared<'_>, id: String) -> Result<(), String> {
    work(session, move |s| s.delete_backup(&id)).await?
}

#[tauri::command]
async fn show_in_finder(session: Shared<'_>, id: String) -> Result<(), String> {
    work(session, move |s| s.show_in_finder(&id)).await?
}

#[tauri::command]
async fn open_link(session: Shared<'_>, id: String) -> Result<(), String> {
    work(session, move |s| s.open_link(&id)).await?
}

#[tauri::command]
async fn open_full_disk_access(session: Shared<'_>) -> Result<(), String> {
    work(session, |s| s.open_full_disk_access()).await?
}

#[tauri::command]
async fn open_page(session: Shared<'_>, page: String) -> Result<(), String> {
    work(session, move |s| s.open_page(&page)).await?
}

#[tauri::command]
fn about() -> About {
    ABOUT
}

#[tauri::command]
fn settings(session: Shared<'_>) -> Settings {
    session.settings()
}

#[tauri::command]
async fn save_settings(app: AppHandle, session: Shared<'_>, settings: Settings) -> Result<(), String> {
    work(session, move |s| {
        s.save_settings(&settings)?;
        s.delete_old_backups();
        Ok::<_, String>(())
    })
    .await??;
    app.set_theme(theme(&settings));
    Ok(())
}

#[tauri::command]
async fn backups_size(session: Shared<'_>) -> Result<u64, String> {
    work(session, |s| s.backups_size()).await
}

#[tauri::command]
async fn show_backups(session: Shared<'_>) -> Result<(), String> {
    work(session, |s| s.show_backups()).await?
}

/// The appearance of the window, its menus and its scroll bars.
fn theme(settings: &Settings) -> Option<Theme> {
    match settings.appearance {
        Appearance::System => None,
        Appearance::Light => Some(Theme::Light),
        Appearance::Dark => Some(Theme::Dark),
    }
}

/// The standard menu with "Settings…" (⌘,) in its usual place.
fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    if let Some(first) = menu.items()?.first().and_then(|m| m.as_submenu()) {
        let item = MenuItem::with_id(app, "settings", "Settings…", true, Some("CmdOrCtrl+,"))?;
        first.insert_items(&[&PredefinedMenuItem::separator(app)?, &item], 1)?;
    }
    Ok(menu)
}

fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let session = app.state::<Arc<Session>>().inner().clone();
    app.set_theme(theme(&session.settings()));
    spawn_blocking(move || session.delete_old_backups());
    Ok(())
}

/// With `DEAGENT_DEMO=/folder`, the app uses that folder as the Mac and
/// starts no system tools.
fn environment() -> Env {
    match std::env::var_os("DEAGENT_DEMO") {
        Some(base) => Env::sandbox(Path::new(&base), Arc::new(NoRunner)),
        None => Env::system().expect("The HOME variable is not set"),
    }
}

fn main() {
    tauri::Builder::default()
        .manage(Arc::new(Session::new(environment())))
        .invoke_handler(tauri::generate_handler![
            scan,
            reset,
            running,
            backups,
            restore,
            delete_backup,
            show_in_finder,
            open_link,
            open_full_disk_access,
            open_page,
            about,
            settings,
            save_settings,
            backups_size,
            show_backups
        ])
        .menu(menu)
        .on_menu_event(|app, event| {
            if event.id() == "settings" {
                let _ = app.emit("show-page", "settings");
            }
        })
        .setup(setup)
        .run(tauri::generate_context!())
        .expect("The app could not start");
}
