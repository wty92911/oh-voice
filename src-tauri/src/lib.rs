// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::Manager;
use cpal::traits::{DeviceTrait, HostTrait};
#[cfg(target_os = "macos")]
use cocoa::appkit::{NSWindow, NSWindowCollectionBehavior};
#[cfg(target_os = "macos")]
use cocoa::base::id;

mod audio;
mod state;
mod input;
mod config;
mod api;
mod injection;
mod processing;

use audio::AudioRecorder;
use state::AppState;

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&quit_i])?;
            
            let _tray = TrayIconBuilder::with_id("tray")
                .menu(&menu)
                .icon(app.default_window_icon().unwrap().clone())
                .on_menu_event(|app, event| {
                    if event.id.as_ref() == "quit" {
                        app.exit(0);
                    }
                })
                .build(app)?;

            if let Some(window) = app.get_webview_window("main") {
                if let Ok(Some(monitor)) = window.current_monitor() {
                    let screen_size = monitor.size();
                    if let Ok(window_size) = window.outer_size() {
                        let x = (screen_size.width as i32 - window_size.width as i32) / 2;
                        let y = screen_size.height as i32 - window_size.height as i32 - 150;
                        let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x, y }));
                    }
                }

                #[cfg(target_os = "macos")]
                {
                    if let Ok(ns_window_handle) = window.ns_window() {
                        let ns_window = ns_window_handle as id;
                        unsafe {
                            // Set window level to Status Window Level (25) to float above standard windows
                            ns_window.setLevel_(25);
                            
                            // Set collection behavior to:
                            // 1. CanJoinAllSpaces: Appears on all desktops/spaces
                            // 2. FullScreenAuxiliary: Appears over full-screen apps
                            // 3. IgnoresCycle: Doesn't appear in Command-Tab list
                            // Note: We overwrite the behavior to ensure no conflicting flags (like Managed) are set
                            ns_window.setCollectionBehavior_(
                                NSWindowCollectionBehavior::NSWindowCollectionBehaviorCanJoinAllSpaces | 
                                NSWindowCollectionBehavior::NSWindowCollectionBehaviorFullScreenAuxiliary |
                                NSWindowCollectionBehavior::NSWindowCollectionBehaviorIgnoresCycle
                            );
                        }
                    }
                }
            }

            let app_state = Arc::new(AppState::new());
            let recorder = Arc::new(Mutex::new(AudioRecorder::new()));

            println!("Oh-Voice v0.1.0-dev (DeviceQuery Build) Starting...");

            let host = cpal::default_host();
            match host.input_devices() {
                Ok(devices) => {
                    println!("Available Input Devices:");
                    for device in devices {
                        if let Ok(name) = device.name() {
                            println!(" - {}", name);
                        }
                    }
                }
                Err(e) => eprintln!("Failed to list input devices: {}", e),
            }

            input::start_input_listener(app.handle().clone(), recorder.clone(), app_state.clone());

            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
