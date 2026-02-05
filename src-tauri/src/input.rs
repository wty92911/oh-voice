use device_query::{DeviceQuery, DeviceState};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};
use crate::state::{AppState, AppStatus};
use crate::audio::AudioRecorder;
use crate::processing::{process_audio_file, AudioValidation};
use std::sync::{Arc, Mutex};
use std::env;

// Minimum hold duration for voice input (300ms)
const MIN_HOLD_DURATION_MS: u64 = 300;

/// Check if Fn key is pressed using readkey crate (macOS)
fn is_fn_pressed() -> bool {
    readkey::Keycode::Function.is_pressed()
}

/// Check if any other keys are pressed (besides Fn) using device_query
fn has_other_keys_pressed(device_state: &DeviceState) -> bool {
    let keys = device_state.get_keys();
    !keys.is_empty()
}

fn update_window_position(app_handle: &AppHandle) {
    if let Some(window) = app_handle.get_webview_window("main") {
        let device_state = DeviceState::new();
        let mouse = device_state.get_mouse();
        let mouse_x = mouse.coords.0;
        let mouse_y = mouse.coords.1;

        if let Ok(monitors) = window.available_monitors() {
            let mut best_monitor = None;
            let mut min_distance = f64::MAX;

            for m in monitors {
                let scale_factor = m.scale_factor();
                let pos = m.position();
                let size = m.size();

                // Convert monitor physical bounds to logical
                #[cfg(target_os = "macos")]
                let (m_x, m_y, m_w, m_h) = (
                    pos.x as f64 / scale_factor,
                    pos.y as f64 / scale_factor,
                    size.width as f64 / scale_factor,
                    size.height as f64 / scale_factor
                );

                #[cfg(not(target_os = "macos"))]
                let (m_x, m_y, m_w, m_h) = (
                    pos.x as f64,
                    pos.y as f64,
                    size.width as f64,
                    size.height as f64
                );
                
                let mx = mouse_x as f64;
                let my = mouse_y as f64;

                // Check if mouse is strictly within this monitor
                if mx >= m_x && mx < m_x + m_w && my >= m_y && my < m_y + m_h {
                    best_monitor = Some(m);
                    break;
                }

                // Fallback: calculate distance to monitor center to find closest monitor
                // (Useful if mouse is slightly off-screen or coordinate mismatch)
                let center_x = m_x + m_w / 2.0;
                let center_y = m_y + m_h / 2.0;
                let dist = (mx - center_x).powi(2) + (my - center_y).powi(2);
                
                if dist < min_distance {
                    min_distance = dist;
                    best_monitor = Some(m);
                }
            }

            if let Some(m) = best_monitor {
                let pos = m.position();
                let size = m.size();
                if let Ok(window_size) = window.outer_size() {
                    let w = window_size.width as i32;
                    let h = window_size.height as i32;
                    
                    // Center horizontally on the monitor (Physical coordinates)
                    let center_x = pos.x + (size.width as i32 - w) / 2;
                    // Position at bottom: 150px from bottom (Physical coordinates)
                    let bottom_y = pos.y + size.height as i32 - h - 150;
                    
                    let _ = window.set_position(tauri::Position::Physical(PhysicalPosition { x: center_x, y: bottom_y }));
                }
            }
        }
    }
}

pub fn start_input_listener(app_handle: AppHandle, recorder: Arc<Mutex<AudioRecorder>>, app_state: Arc<AppState>) {
    thread::spawn(move || {
        let device_state = DeviceState::new();
        let mut was_pressed = false;
        let mut press_start: Option<Instant> = None;
        let mut had_other_keys = false;

        loop {
            let fn_pressed = is_fn_pressed();
            let other_keys = has_other_keys_pressed(&device_state);

            if fn_pressed && !was_pressed {
                // Fn key just pressed
                press_start = Some(Instant::now());
                had_other_keys = other_keys;
                
                // Only start recording if no other keys are pressed
                if !other_keys {
                    let current_status = app_state.get_status();
                    if current_status == AppStatus::Idle {
                        app_state.set_status(AppStatus::Recording);
                        update_window_position(&app_handle);
                        let _ = app_handle.emit("status_update", "Recording");
                        if let Some(tray) = app_handle.tray_by_id("tray") {
                            let _ = tray.set_title(Some("🔴 Rec"));
                        }
                        
                        let mut rec = recorder.lock().unwrap();
                        let temp_path = env::temp_dir().join("oh_voice_recording.wav");
                        if let Err(e) = rec.start_recording(temp_path) {
                            eprintln!("Failed to start recording: {}", e);
                            app_state.set_status(AppStatus::Error(e.to_string()));
                            let _ = app_handle.emit("status_update", "Error");
                        }
                    }
                }
            } else if fn_pressed && was_pressed {
                // Fn key still held - track if other keys were pressed during hold
                if other_keys {
                    had_other_keys = true;
                }
            } else if !fn_pressed && was_pressed {
                // Fn key just released
                let current_status = app_state.get_status();
                let hold_duration = press_start.map(|t| t.elapsed()).unwrap_or(Duration::ZERO);
                
                if current_status == AppStatus::Recording {
                    // Check if press was too short
                    if hold_duration.as_millis() < MIN_HOLD_DURATION_MS as u128 {
                        // Stop recording without processing
                        {
                            let mut rec = recorder.lock().unwrap();
                            if let Err(e) = rec.stop_recording() {
                                eprintln!("Failed to stop recording: {}", e);
                            }
                        }
                        
                        // Show hint to user (only if Fn was pressed alone)
                        if !had_other_keys {
                            let _ = app_handle.emit("status_update", "TooShort");
                            app_state.set_status(AppStatus::Idle);
                            let _ = app_handle.emit("status_update", "Idle");
                            if let Some(tray) = app_handle.tray_by_id("tray") {
                                let _ = tray.set_title(None::<&str>);
                            }
                            
                            // Reset to Idle after a short delay (handled by frontend)
                        } else {
                            app_state.set_status(AppStatus::Idle);
                            let _ = app_handle.emit("status_update", "Idle");
                            if let Some(tray) = app_handle.tray_by_id("tray") {
                                let _ = tray.set_title(None::<&str>);
                            }
                        }
                    } else {
                        // Normal processing
                        app_state.set_status(AppStatus::Processing);
                        let _ = app_handle.emit("status_update", "Processing");
                        if let Some(tray) = app_handle.tray_by_id("tray") {
                            let _ = tray.set_title(Some("⏳"));
                        }
                        
                        {
                            let mut rec = recorder.lock().unwrap();
                            if let Err(e) = rec.stop_recording() {
                                eprintln!("Failed to stop recording: {}", e);
                            }
                        }
                        
                        let handle_clone = app_handle.clone();
                        let state_clone = app_state.clone();
                        
                        thread::spawn(move || {
                            // Wrap entire processing in error recovery
                            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                process_audio(&handle_clone, &state_clone)
                            }));
                            
                            match result {
                                Ok(Ok(())) => {
                                }
                                Ok(Err(e)) => {
                                    let err_str = e.to_string();
                                    if err_str.contains("EmptyTranscription") || err_str.contains("EmptyRefinement") {
                                        eprintln!("No meaningful content, skipping");
                                        state_clone.set_status(AppStatus::Idle);
                                        let _ = handle_clone.emit("status_update", "Idle");
                                        if let Some(tray) = handle_clone.tray_by_id("tray") {
                                            let _ = tray.set_title(None::<&str>);
                                        }
                                    } else {
                                        eprintln!("Processing error: {}", e);
                                        state_clone.set_status(AppStatus::Idle);
                                        let _ = handle_clone.emit("status_update", "Error");
                                        if let Some(tray) = handle_clone.tray_by_id("tray") {
                                            let _ = tray.set_title(None::<&str>);
                                        }
                                        
                                        thread::sleep(Duration::from_secs(2));
                                        let _ = handle_clone.emit("status_update", "Idle");
                                    }
                                }
                                Err(panic_err) => {
                                    eprintln!("Panic during processing: {:?}", panic_err);
                                    state_clone.set_status(AppStatus::Idle);
                                    let _ = handle_clone.emit("status_update", "Error");
                                    if let Some(tray) = handle_clone.tray_by_id("tray") {
                                        let _ = tray.set_title(None::<&str>);
                                    }
                                    
                                    thread::sleep(Duration::from_secs(2));
                                    let _ = handle_clone.emit("status_update", "Idle");
                                }
                            }
                        });
                    }
                } else if had_other_keys {
                    // Fn was pressed with other keys - this was a shortcut, don't show any hint
                    // Just reset state silently
                }
                
                press_start = None;
                had_other_keys = false;
            }

            was_pressed = fn_pressed;
            thread::sleep(Duration::from_millis(50));
        }
    });
}

/// Process the recorded audio through ASR and LLM
fn process_audio(handle_clone: &AppHandle, state_clone: &Arc<AppState>) -> Result<(), anyhow::Error> {
    let config = crate::config::AppConfig::load()?;
    let raw_path = env::temp_dir().join("oh_voice_recording.wav");
    let processed_path = env::temp_dir().join("oh_voice_processed.wav");
    
    let validation = process_audio_file(&raw_path, &processed_path)?;
    
    match validation {
        AudioValidation::TooShort(duration) => {
            println!("Audio too short: {:.2}s", duration);
            let _ = handle_clone.emit("status_update", "TooShort");
            state_clone.set_status(AppStatus::Idle);
            if let Some(tray) = handle_clone.tray_by_id("tray") {
                let _ = tray.set_title(None::<&str>);
            }
            return Ok(());
        }
        AudioValidation::TooQuiet(rms) => {
            println!("Audio too quiet: RMS {:.6}", rms);
            let _ = handle_clone.emit("status_update", "TooQuiet");
            state_clone.set_status(AppStatus::Idle);
            if let Some(tray) = handle_clone.tray_by_id("tray") {
                let _ = tray.set_title(None::<&str>);
            }
            return Ok(());
        }
        AudioValidation::Truncated(max_secs) => {
            println!("Audio truncated to {:.0}s (max limit)", max_secs);
            let _ = handle_clone.emit("status_update", "Truncated");
        }
        AudioValidation::Valid => {}
    }
    
    let result = tauri::async_runtime::block_on(async {
        let text = crate::api::transcribe_audio(&config, &processed_path).await?;
        
        if text.trim().is_empty() {
            return Err(anyhow::anyhow!("EmptyTranscription"));
        }
        
        let refined = crate::api::refine_text(&config, &text).await?;
        
        if refined.trim().is_empty() {
            return Err(anyhow::anyhow!("EmptyRefinement"));
        }
        
        Ok::<String, anyhow::Error>(refined)
    });

    match result {
        Ok(text) => {
            // Must run inject_text on main thread - macOS TSM APIs require it
            let state_for_main = state_clone.clone();
            let handle_for_emit = handle_clone.clone();
            
            let _ = handle_clone.run_on_main_thread(move || {
                if let Err(e) = crate::injection::inject_text(&text) {
                    eprintln!("Injection error: {}", e);
                    if e.to_string().contains("permission") {
                        eprintln!("!!! PLEASE ENABLE ACCESSIBILITY PERMISSIONS FOR YOUR TERMINAL/APP !!!");
                    }
                }
                state_for_main.set_status(AppStatus::Idle);
                let _ = handle_for_emit.emit("status_update", "Idle");
                if let Some(tray) = handle_for_emit.tray_by_id("tray") {
                    let _ = tray.set_title(None::<&str>);
                }
            });
            Ok(())
        },
        Err(e) => {
            Err(e)
        }
    }
}
