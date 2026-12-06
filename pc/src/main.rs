//! Desktop shell: window, system tray, and thin commands that forward to
//! `hidway_pc::backend`. No connection logic lives here.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use hidway_pc::backend::config::{self, Settings};
use hidway_pc::backend::controller::{self, Controller, LinkState, Status};
use hidway_pc::backend::logbook::Entry;
use hidway_pc::backend::runner::SystemRunner;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State, WindowEvent};

type Shared = Arc<Mutex<Controller>>;

const REFRESH_EVERY: Duration = Duration::from_secs(3);

/// Runs blocking backend work off the UI thread.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn get_status(state: State<'_, Shared>) -> Status {
    state.lock().unwrap().status()
}

#[tauri::command]
fn get_logs(state: State<'_, Shared>) -> Vec<Entry> {
    state.lock().unwrap().logs()
}

#[tauri::command]
fn clear_logs(state: State<'_, Shared>) {
    state.lock().unwrap().clear_logs();
}

#[tauri::command]
fn get_settings(state: State<'_, Shared>) -> Settings {
    state.lock().unwrap().settings().clone()
}

#[tauri::command]
async fn save_settings(state: State<'_, Shared>, settings: Settings) -> Result<Status, String> {
    let ctrl = state.inner().clone();
    blocking(move || {
        ctrl.lock().unwrap().update_settings(settings)?;
        controller::refresh(&ctrl);
        Ok(ctrl.lock().unwrap().status())
    })
    .await?
}

/// Saves the address typed on the dashboard, then connects.
#[tauri::command]
async fn connect(state: State<'_, Shared>, host: String, port: u16) -> Result<Status, String> {
    let ctrl = state.inner().clone();
    blocking(move || {
        {
            let mut c = ctrl.lock().unwrap();
            let mut s = c.settings().clone();
            if s.host != host.trim() || s.port != port {
                s.host = host;
                s.port = port;
                s.validate()?;
                c.update_settings(s)?;
            }
        }
        controller::refresh(&ctrl);
        let result = controller::connect(&ctrl);
        let status = ctrl.lock().unwrap().status();
        result.map(|_| status)
    })
    .await?
}

#[tauri::command]
async fn disconnect(state: State<'_, Shared>) -> Result<Status, String> {
    let ctrl = state.inner().clone();
    blocking(move || {
        let result = controller::disconnect(&ctrl);
        let status = ctrl.lock().unwrap().status();
        result.map(|_| status)
    })
    .await?
}

#[tauri::command]
async fn refresh_now(state: State<'_, Shared>) -> Result<Status, String> {
    let ctrl = state.inner().clone();
    blocking(move || {
        controller::refresh(&ctrl);
        ctrl.lock().unwrap().status()
    })
    .await
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn tray_text(s: &Status) -> String {
    match s.link {
        LinkState::Connected => format!("HIDway · 연결됨 ({})", s.host),
        LinkState::Connecting => "HIDway · 연결하는 중".into(),
        LinkState::Error => format!("HIDway · 오류: {}", s.link_detail.clone().unwrap_or_default()),
        LinkState::Disconnected => "HIDway · 연결 안 됨".into(),
    }
}

fn main() {
    let ctrl: Shared = Arc::new(Mutex::new(Controller::new(Arc::new(SystemRunner), config::load())));

    let setup_ctrl = ctrl.clone();
    let window_ctrl = ctrl.clone();

    tauri::Builder::default()
        .manage(ctrl)
        .invoke_handler(tauri::generate_handler![
            get_status, get_logs, clear_logs, get_settings, save_settings, connect, disconnect, refresh_now
        ])
        .setup(move |app| {
            let ctrl = setup_ctrl;
            // Tray: left click opens the window, the menu offers the main actions.
            let open = MenuItem::with_id(app, "open", "HIDway 열기", true, None::<&str>)?;
            let conn = MenuItem::with_id(app, "connect", "Connect", true, None::<&str>)?;
            let disc = MenuItem::with_id(app, "disconnect", "Disconnect", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &conn, &disc, &sep, &quit])?;
            let tray_ctrl = ctrl.clone();
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("HIDway")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| {
                    let c = tray_ctrl.clone();
                    match event.id().as_ref() {
                        "open" => show_main(app),
                        "connect" => {
                            std::thread::spawn(move || {
                                let _ = controller::connect(&c);
                            });
                        }
                        "disconnect" => {
                            std::thread::spawn(move || {
                                let _ = controller::disconnect(&c);
                            });
                        }
                        "quit" => app.exit(0),
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            // Background status loop.
            let handle = app.handle().clone();
            let loop_ctrl = ctrl.clone();
            std::thread::spawn(move || loop {
                controller::refresh(&loop_ctrl);
                let text = tray_text(&loop_ctrl.lock().unwrap().status());
                if let Some(t) = handle.tray_by_id("main") {
                    let _ = t.set_tooltip(Some(text));
                }
                std::thread::sleep(REFRESH_EVERY);
            });
            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window_ctrl.lock().unwrap().settings().minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("HIDway를 시작할 수 없습니다");
}
