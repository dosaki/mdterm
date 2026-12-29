mod agent;
mod env;
mod images;
mod integration;
mod procinfo;
mod settings;
mod tabs;
mod transcript;
mod updater;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use portable_pty::CommandBuilder;
use tauri::ipc::Channel;
use tauri::State;

use tabs::{Tab, TabFrame};

#[derive(Default)]
struct Tabs {
    next: AtomicU32,
    open: Mutex<HashMap<u32, Arc<Tab>>>,
}

impl Tabs {
    fn get(&self, id: u32) -> Result<Arc<Tab>, String> {
        self.open.lock().unwrap().get(&id).cloned().ok_or_else(|| format!("no tab {id}"))
    }
}

/// The shell a new tab starts, and the folder it starts in when none is given.
#[cfg(unix)]
fn default_shell() -> (String, String) {
    let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/zsh".into());
    (shell, std::env::var("HOME").unwrap_or_else(|_| "/".into()))
}

/// PowerShell 7 (`pwsh`) when it is installed, else Windows PowerShell,
/// which every Windows has.
#[cfg(windows)]
fn default_shell() -> (String, String) {
    let on_path = |exe: &str| {
        std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file()))
    };
    let shell = if on_path("pwsh.exe") { "pwsh.exe" } else { "powershell.exe" };
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into());
    (shell.into(), home)
}

#[tauri::command(async)]
fn tab_open(
    app: tauri::AppHandle,
    tabs: State<Tabs>,
    integration: State<Option<integration::Integration>>,
    cwd: Option<String>,
    rows: u16,
    cols: u16,
    on_frame: Channel<TabFrame>,
) -> Result<u32, String> {
    let (shell, home) = default_shell();
    let mut cmd = CommandBuilder::new(&shell);
    #[cfg(unix)]
    cmd.arg("-l");
    let render = settings::load(&app).render_claude;
    #[cfg(windows)]
    {
        cmd.arg("-NoLogo");
        let settings = integration.inner().as_ref().filter(|_| render).map(|i| i.claude_settings.as_path());
        cmd.args(integration::powershell_args(settings));
    }
    cmd.cwd(cwd.filter(|c| std::path::Path::new(c).is_dir()).unwrap_or(home));
    cmd.env_clear();
    let inherited: Vec<(String, String)> = std::env::vars().collect();
    let extra = match integration.inner() {
        Some(i) => integration::extra_env(i, std::path::Path::new(&shell), render, &inherited),
        None => Vec::new(),
    };
    for (k, v) in env::shell_env(inherited, &extra) {
        cmd.env(k, v);
    }
    let tab = tabs::spawn(cmd, rows, cols, move |f| {
        // A reply's images may be served once the reply is sent, not before.
        if let TabFrame::Reply { reply } = &f {
            use tauri::Manager;
            if let Ok(mut allowed) = app.state::<Mutex<images::Allowed>>().lock() {
                allowed.add_reply(reply);
            }
        }
        let _ = on_frame.send(f);
    })
    .map_err(|e| e.to_string())?;
    let id = tabs.next.fetch_add(1, Ordering::Relaxed);
    tabs.open.lock().unwrap().insert(id, Arc::new(tab));
    Ok(id)
}

/// Queues `data` (base64) for the tab and returns at once. It stays on the
/// main thread, which runs commands in the order they come, so keystrokes
/// keep their order.
#[tauri::command]
fn tab_write(tabs: State<Tabs>, id: u32, data: String) -> Result<(), String> {
    let bytes = STANDARD.decode(data).map_err(|e| e.to_string())?;
    tabs.get(id)?.write(&bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn tab_resize(tabs: State<Tabs>, id: u32, rows: u16, cols: u16) -> Result<(), String> {
    tabs.get(id)?.resize(rows, cols);
    Ok(())
}

#[tauri::command(async)]
fn tab_close(tabs: State<Tabs>, id: u32) {
    // Out of the map first: `close` can take a while, and the map's lock
    // must not be held through it.
    let tab = tabs.open.lock().unwrap().remove(&id);
    if let Some(tab) = tab {
        tab.close();
    }
}

/// The menu item for the "Render Claude replies" setting.
#[cfg(target_os = "macos")]
const RENDER_CLAUDE: &str = "render-claude";

/// Flips "Render Claude replies", saves it and sets the item's tick to match.
/// It applies to tabs opened from now on.
#[cfg(target_os = "macos")]
fn toggle_render(app: &tauri::AppHandle) {
    let mut s = settings::load(app);
    s.render_claude = !s.render_claude;
    let on = s.render_claude;
    if let Err(e) = settings::settings_set(app.clone(), s) {
        eprintln!("mdterm: settings not saved: {e}");
    }
    let item = app.menu().and_then(|m| m.get(RENDER_CLAUDE)).or_else(|| {
        app.menu()?.items().ok()?.iter().find_map(|i| i.as_submenu()?.get(RENDER_CLAUDE))
    });
    if let Some(check) = item.as_ref().and_then(|i| i.as_check_menuitem()) {
        let _ = check.set_checked(on);
    }
}

/// The macOS menu bar. Edit's Copy and Paste are our own items, not the
/// predefined ones: those copy the page's selection, and xterm keeps its own.
/// They tell the window (a "menu" event) and the window does the work.
#[cfg(target_os = "macos")]
fn menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{CheckMenuItem, MenuItem, PredefinedMenuItem, SubmenuBuilder};
    let copy = MenuItem::with_id(app, "copy", "Copy", true, Some("CmdOrCtrl+C"))?;
    let paste = MenuItem::with_id(app, "paste", "Paste", true, Some("CmdOrCtrl+V"))?;
    let render = CheckMenuItem::with_id(app, RENDER_CLAUDE, "Render Claude replies", true, settings::load(app).render_claude, None::<&str>)?;
    let app_menu = SubmenuBuilder::new(app, "mdterm")
        .item(&render)
        .separator()
        .item(&PredefinedMenuItem::hide(app, None)?)
        .item(&PredefinedMenuItem::hide_others(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::quit(app, None)?)
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit").item(&copy).item(&paste).build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .item(&PredefinedMenuItem::minimize(app, None)?)
        .item(&PredefinedMenuItem::fullscreen(app, None)?)
        .build()?;
    tauri::menu::Menu::with_items(app, &[&app_menu, &edit, &window])
}

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(target_os = "macos")]
    let builder = builder
        .menu(|app| menu(app))
        .on_menu_event(|app, event| {
            use tauri::Emitter;
            if event.id() == RENDER_CLAUDE {
                toggle_render(app);
            } else {
                let _ = app.emit("menu", event.id().0.clone());
            }
        });
    builder
        .manage(Tabs::default())
        .manage(updater::Pending::default())
        .setup(|app| {
            use tauri::Manager;
            // A failure leaves tabs plain (Claude not forced into default mode).
            let installed = app
                .path()
                .app_data_dir()
                .map_err(|e| e.to_string())
                .and_then(|d| integration::install(&d).map_err(|e| e.to_string()));
            if let Err(e) = &installed {
                eprintln!("mdterm: shell integration not installed: {e}");
            }
            app.manage(installed.ok());
            Ok(())
        })
        .manage(Mutex::new(images::Allowed::default()))
        .register_asynchronous_uri_scheme_protocol("mdimg", |ctx, request, responder| {
            use tauri::Manager;
            // Off the main thread: a slow file must not stall the window.
            let app = ctx.app_handle().clone();
            let uri = request.uri().clone();
            std::thread::spawn(move || {
                let allowed = app.state::<Mutex<images::Allowed>>();
                responder.respond(images::respond(&allowed, &uri));
            });
        })
        .invoke_handler(tauri::generate_handler![
            tab_open,
            tab_write,
            tab_resize,
            tab_close,
            settings::settings_get,
            settings::settings_set,
            updater::update_check,
            updater::update_install
        ])
        .run(tauri::generate_context!())
        .expect("error while running mdterm");
}
