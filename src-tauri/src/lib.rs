use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

const MAIN_WINDOW: &str = "main";
const MINIMIZED_FLAG: &str = "--minimized";
const MENU_OPEN: &str = "open";
const MENU_QUIT: &str = "quit";
const AUTOSTART_MARKER: &str = "autostart-offered";

type SetupResult = Result<(), Box<dyn std::error::Error>>;

fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let shown = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        eprintln!("kancil: could not show the window: {error}");
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "Open Kancil", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;

    let mut tray = TrayIconBuilder::with_id(MAIN_WINDOW)
        .tooltip("Kancil")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => show_main_window(app),
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

// Start at login is on after the first run. The marker file records that the choice was
// made once, so turning it off in Settings stays off.
fn enable_autostart_on_first_run(app: &AppHandle) -> SetupResult {
    let config_dir = app.path().app_config_dir()?;
    let marker = config_dir.join(AUTOSTART_MARKER);
    if marker.exists() {
        return Ok(());
    }
    app.autolaunch().enable()?;
    std::fs::create_dir_all(&config_dir)?;
    std::fs::write(marker, "")?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED_FLAG]),
        ))
        .setup(|app| {
            let handle = app.handle();
            build_tray(handle)?;
            // A debug build would register the developer's target/debug binary.
            if !cfg!(debug_assertions) {
                if let Err(error) = enable_autostart_on_first_run(handle) {
                    eprintln!("kancil: could not enable start at login: {error}");
                }
            }
            if !std::env::args().any(|arg| arg == MINIMIZED_FLAG) {
                show_main_window(handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Err(error) = window.hide() {
                    eprintln!("kancil: could not hide the window: {error}");
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
