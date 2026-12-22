mod config;
mod focus_watcher;
mod logging_patcher;
mod maps;
mod quest_log_sync;
mod quests;
mod quests_db;
mod screenshot_watcher;
mod tracker;
mod updater;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, Size, State};

pub struct CompactWindowState {
    pub is_compact: Arc<AtomicBool>,
    pub saved_normal_size: Arc<Mutex<Option<LogicalSize<f64>>>>,
}

pub struct ShortcutWarningState {
    pub failed_shortcuts: Arc<Mutex<Vec<String>>>,
}

fn apply_compact_toggle(
    app: &AppHandle,
    is_compact: &AtomicBool,
    saved_size: &Mutex<Option<LogicalSize<f64>>>,
) -> bool {
    let next = !is_compact.load(Ordering::Relaxed);
    is_compact.store(next, Ordering::Relaxed);

    if let Some(window) = app.get_webview_window("main") {
        if next {
            if let Ok(cur) = window.inner_size()
                && let Ok(mut guard) = saved_size.lock()
            {
                let scale = window.scale_factor().unwrap_or(1.0);
                *guard = Some(cur.to_logical::<f64>(scale));
            }
        } else if let Ok(guard) = saved_size.lock()
            && let Some(prev) = *guard
        {
            let _ = window.set_size(Size::Logical(prev));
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
            .unwrap_or(480.0)
            .max(320.0);
        let target_h = height.clamp(84.0, 560.0);
        let _ = window.set_size(Size::Logical(LogicalSize::new(cur_w, target_h)));
    }
}

#[tauri::command]
fn close_app(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.close();
    }
}

#[tauri::command]
fn get_shortcut_warnings(state: State<ShortcutWarningState>) -> Vec<String> {
    state
        .failed_shortcuts
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let click_through = Arc::new(AtomicBool::new(false));
    let compact_flag = Arc::new(AtomicBool::new(false));
    let saved_normal_size = Arc::new(Mutex::new(None));
    let failed_shortcuts = Arc::new(Mutex::new(Vec::<String>::new()));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let initial_cfg = config::init_app_config(app.handle());
            let initial_mode = initial_cfg.game_mode.clone();
            let config_arc = Arc::new(Mutex::new(initial_cfg));
            app.manage(config::GamePathState {
                config: config_arc.clone(),
            });

            let player_pos_arc = Arc::new(Mutex::new(None));
            app.manage(screenshot_watcher::PlayerTrackerState {
                latest_position: player_pos_arc.clone(),
            });
            screenshot_watcher::spawn_screenshot_watcher(
                app.handle().clone(),
                config_arc.clone(),
                player_pos_arc,
            );

            let snapshot_arc = Arc::new(Mutex::new(None));
            let rescan_arc = Arc::new(Mutex::new(false));
            app.manage(tracker::RaidTrackerState {
                latest_snapshot: snapshot_arc.clone(),
                rescan_requested: rescan_arc.clone(),
            });
            tracker::spawn_raid_tracker(
                app.handle().clone(),
                config_arc,
                snapshot_arc,
                rescan_arc,
            );

            focus_watcher::spawn_focus_watcher(app.handle().clone(), click_through.clone());

            let quest_db_conn = Arc::new(Mutex::new(quests_db::open_quest_db(app.handle())));
            app.manage(quests_db::QuestDbState {
                conn: quest_db_conn,
            });

            let cached_catalog = quests::load_cached_catalog_sync(app.handle(), &initial_mode);
            app.manage(quests::QuestCatalogState {
                catalog: Arc::new(Mutex::new(cached_catalog)),
            });

            app.manage(CompactWindowState {
                is_compact: compact_flag.clone(),
                saved_normal_size: saved_normal_size.clone(),
            });
            app.manage(ShortcutWarningState {
                failed_shortcuts: failed_shortcuts.clone(),
            });

            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::{
                    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState,
                };

                let ct_flag = click_through.clone();
                let cp_flag = compact_flag.clone();
                let cp_size = saved_normal_size.clone();

                let plugin = tauri_plugin_global_shortcut::Builder::new()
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
                    .build();

                if let Err(err) = app.handle().plugin(plugin) {
                    if let Ok(mut g) = failed_shortcuts.lock() {
                        g.push(format!("플러그인 오류: {err}"));
                    }
                } else {
                    let shortcuts = [
                        ("Alt+O", Shortcut::new(Some(Modifiers::ALT), Code::KeyO)),
                        ("Alt+H", Shortcut::new(Some(Modifiers::ALT), Code::KeyH)),
                        ("Alt+M", Shortcut::new(Some(Modifiers::ALT), Code::KeyM)),
                    ];
                    for (label, sc) in shortcuts {
                        if app.global_shortcut().register(sc).is_err()
                            && let Ok(mut g) = failed_shortcuts.lock()
                        {
                            g.push(label.to_string());
                        }
                    }
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            maps::get_map_configs,
            maps::get_map_svg,
            maps::get_btr_stops,
            config::discover_game_paths,
            config::set_game_or_logs_dir,
            config::get_app_config,
            config::set_screenshots_dir,
            config::set_auto_delete_screenshots,
            config::set_game_mode,
            logging_patcher::get_logging_status,
            logging_patcher::apply_trace_logging,
            logging_patcher::restore_logging_config,
            logging_patcher::cleanup_old_logs,
            tracker::get_raid_snapshot,
            tracker::rescan_logs,
            toggle_compact_mode,
            set_compact_height,
            close_app,
            get_shortcut_warnings,
            screenshot_watcher::get_player_position,
            screenshot_watcher::clear_player_position,
            quests::get_quest_catalog,
            quests_db::get_quest_progress,
            quests_db::set_player_profile,
            quests_db::set_task_status,
            quests_db::set_objective_done,
            quests_db::complete_prerequisites,
            quests_db::reset_quest_items_on_map,
            quests_db::set_collector_item,
            quests_db::set_hideout_level,
            quests_db::set_prestige_level,
            quests_db::set_prestige_condition_done,
            quests_db::set_skill_level,
            quests_db::reset_for_prestige,
            quests_db::apply_imported_profile,
            quest_log_sync::scan_quest_logs,
            quests::open_tarkov_dev_profile,
            quests_db::set_goal_config,
            quests_db::set_story_step_done,
            quests_db::restore_prestige_backup,
            quests_db::set_task_hidden,
            updater::check_app_update,
            updater::open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}