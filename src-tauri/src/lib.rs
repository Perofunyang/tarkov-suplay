mod game_settings;
mod maps;
mod raid_tracker;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalSize, Size, State};

pub struct CompactWindowState {
    pub is_compact: Arc<AtomicBool>,
    pub saved_normal_size: Arc<Mutex<Option<PhysicalSize<u32>>>>,
}

fn apply_compact_toggle(app: &AppHandle, is_compact: &AtomicBool, saved_size: &Mutex<Option<PhysicalSize<u32>>>) -> bool {
    let next = !is_compact.load(Ordering::Relaxed);
    is_compact.store(next, Ordering::Relaxed);

    if let Some(window) = app.get_webview_window("main") {
        if next {
            if let Ok(cur) = window.inner_size() {
                if let Ok(mut guard) = saved_size.lock() {
                    *guard = Some(cur);
                }
            }
        } else if let Ok(guard) = saved_size.lock() {
            if let Some(prev) = *guard {
                let _ = window.set_size(Size::Physical(prev));
            }
        }
        let _ = window.emit("overlay-compact-mode", next);
    }

    next
}

#[tauri::command]
fn toggle_compact_mode(app: AppHandle, state: State<CompactWindowState>) -> bool {
    apply_compact_toggle(&app, &state.is_compact, &state.saved_normal_size)
}

#[tauri::command]
fn set_compact_height(app: AppHandle, state: State<CompactWindowState>, height: f64) {
    if !state.is_compact.load(Ordering::Relaxed) {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let scale = window.scale_factor().unwrap_or(1.0);
        let cur_w = window
            .inner_size()
            .map(|s| s.to_logical::<f64>(scale).width)
            .unwrap_or(440.0)
            .max(320.0);
        let target_h = height.clamp(84.0, 420.0);
        let _ = window.set_size(Size::Logical(LogicalSize::new(cur_w, target_h)));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let click_through = Arc::new(AtomicBool::new(false));
    let compact_flag = Arc::new(AtomicBool::new(false));
    let saved_normal_size = Arc::new(Mutex::new(None));

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let initial_cfg = game_settings::init_app_config(app.handle());
            let config_arc = Arc::new(Mutex::new(initial_cfg));
            app.manage(game_settings::GamePathState {
                config: config_arc.clone(),
            });

            let snapshot_arc = Arc::new(Mutex::new(None));
            let rescan_arc = Arc::new(Mutex::new(false));
            app.manage(raid_tracker::RaidTrackerState {
                latest_snapshot: snapshot_arc.clone(),
                rescan_requested: rescan_arc.clone(),
            });
            raid_tracker::spawn_raid_tracker(
                app.handle().clone(),
                config_arc,
                snapshot_arc,
                rescan_arc,
            );

            app.manage(CompactWindowState {
                is_compact: compact_flag.clone(),
                saved_normal_size: saved_normal_size.clone(),
            });

            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};

                let ct_flag = click_through.clone();
                let cp_flag = compact_flag.clone();
                let cp_size = saved_normal_size.clone();

                app.handle().plugin(
                    tauri_plugin_global_shortcut::Builder::new()
                        .with_shortcuts(["alt+o", "alt+h", "alt+m"])?
                        .with_handler(move |app, shortcut, event| {
                            if event.state == ShortcutState::Pressed {
                                if shortcut.matches(Modifiers::ALT, Code::KeyO) {
                                    let next = !ct_flag.load(Ordering::Relaxed);
                                    ct_flag.store(next, Ordering::Relaxed);

                                    if let Some(window) = app.get_webview_window("main") {
                                        let _ = window.set_ignore_cursor_events(next);
                                        let _ = window.emit("overlay-click-through", next);
                                    }
                                } else if shortcut.matches(Modifiers::ALT, Code::KeyH) {
                                    if let Some(window) = app.get_webview_window("main") {
                                        if window.is_visible().unwrap_or(true) {
                                            let _ = window.hide();
                                        } else {
                                            let _ = window.show();
                                        }
                                    }
                                } else if shortcut.matches(Modifiers::ALT, Code::KeyM) {
                                    apply_compact_toggle(app, &cp_flag, &cp_size);
                                }
                            }
                        })
                        .build(),
                )?;
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            maps::get_map_configs,
            maps::get_map_svg,
            game_settings::discover_game_paths,
            game_settings::set_game_or_logs_dir,
            game_settings::get_logging_status,
            game_settings::apply_trace_logging,
            game_settings::restore_logging_config,
            game_settings::cleanup_old_logs,
            raid_tracker::get_raid_snapshot,
            raid_tracker::rescan_logs,
            toggle_compact_mode,
            set_compact_height,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}