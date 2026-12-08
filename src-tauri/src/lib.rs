mod game_settings;
mod maps;
mod raid_tracker;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let click_through = Arc::new(AtomicBool::new(false));

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // 1. 게임 경로 탐색 & 설정 로드
            let initial_cfg = game_settings::init_app_config(app.handle());
            let config_arc = Arc::new(Mutex::new(initial_cfg));
            app.manage(game_settings::GamePathState {
                config: config_arc.clone(),
            });

            // 2. PvE 통합 로그/보스/스캐브 추적기 시작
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

            // 3. 전역 단축키 등록 (Alt+O 클릭 투과 토글, Alt+H 숨기기/표시)
            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};

                let ct_flag = click_through.clone();

                app.handle().plugin(
                    tauri_plugin_global_shortcut::Builder::new()
                        .with_shortcuts(["alt+o", "alt+h"])?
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}