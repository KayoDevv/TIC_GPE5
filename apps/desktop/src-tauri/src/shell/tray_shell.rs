//! System tray, window visibility, drag-and-drop wiring and native notifications.

use crate::config::{DRAG_STATE_EVENT_NAME, MAIN_WINDOW_LABEL};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_notification::NotificationExt;

const TRAY_ID: &str = "charon-tray";
const MENU_SHOW_ID: &str = "show";
const MENU_QUIT_ID: &str = "quit";

const ICON_IDLE: &[u8] = include_bytes!("../../icons/tray-idle.png");
const ICON_ANALYZING: &[u8] = include_bytes!("../../icons/tray-analyzing.png");
const ICON_SAFE: &[u8] = include_bytes!("../../icons/tray-safe.png");
const ICON_WARN: &[u8] = include_bytes!("../../icons/tray-warn.png");
const ICON_DANGER: &[u8] = include_bytes!("../../icons/tray-danger.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayVisualState {
    Idle,
    Analyzing,
    Allowed,
    Warning,
    Blocked,
}

fn icon_bytes(state: TrayVisualState) -> &'static [u8] {
    match state {
        TrayVisualState::Idle => ICON_IDLE,
        TrayVisualState::Analyzing => ICON_ANALYZING,
        TrayVisualState::Allowed => ICON_SAFE,
        TrayVisualState::Warning => ICON_WARN,
        TrayVisualState::Blocked => ICON_DANGER,
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn hide_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = window.hide();
    }
}

pub fn toggle_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };

    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
    } else {
        show_main_window(app);
    }
}

pub fn set_tray_state(app: &AppHandle, state: TrayVisualState) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };

    if let Ok(image) = Image::from_bytes(icon_bytes(state)) {
        let _ = tray.set_icon(Some(image));
    }
}

pub fn send_notification(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, MENU_SHOW_ID, "Open Charon", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT_ID, "Quit Charon", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &quit_item])?;
    let icon = Image::from_bytes(ICON_IDLE)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .menu(&menu)
        .tooltip("Charon — PDF download protection")
        .on_menu_event(|app_handle, event| match event.id.as_ref() {
            MENU_SHOW_ID => show_main_window(app_handle),
            MENU_QUIT_ID => app_handle.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

pub fn attach_window_hooks<F>(window: &WebviewWindow, on_drop_paths: F)
where
    F: Fn(Vec<std::path::PathBuf>) + Send + Sync + 'static,
{
    let app_handle = window.app_handle().clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_main_window(&app_handle);
        }
        WindowEvent::DragDrop(DragDropEvent::Enter { .. }) => {
            let _ = app_handle.emit(DRAG_STATE_EVENT_NAME, true);
        }
        WindowEvent::DragDrop(DragDropEvent::Leave) => {
            let _ = app_handle.emit(DRAG_STATE_EVENT_NAME, false);
        }
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
            let _ = app_handle.emit(DRAG_STATE_EVENT_NAME, false);
            on_drop_paths(paths.clone());
        }
        _ => {}
    });
}
