pub mod btr;
pub mod parser;
pub mod reducer;
pub mod roles;
pub mod snapshot;
pub mod tailer;

use crate::config::AppConfig;
use crate::tracker::reducer::{reduce_raids, RaidState};
use crate::tracker::snapshot::{build_snapshot, RaidMapDetectedPayload, RaidSnapshotDto};
use crate::tracker::tailer::{LogTailer, ReaderSession};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

pub struct RaidTrackerState {
    pub latest_snapshot: Arc<Mutex<Option<RaidSnapshotDto>>>,
    pub rescan_requested: Arc<Mutex<bool>>,
    pub btr_spawn_override: Arc<Mutex<(String, String)>>,
    pub btr_dirty: Arc<AtomicBool>,
}

pub fn spawn_raid_tracker(
    app: AppHandle,
    config_state: Arc<Mutex<AppConfig>>,
    tracker_state: Arc<Mutex<Option<RaidSnapshotDto>>>,
    rescan_flag: Arc<Mutex<bool>>,
    btr_override_state: Arc<Mutex<(String, String)>>,
    btr_dirty: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let tailer = LogTailer::new();
        let mut reader = ReaderSession::new();
        let mut tracked_logs_dir: Option<PathBuf> = None;
        let mut cached_latest_raid: Option<RaidState> = None;
        let mut last_emitted_map_key: Option<(String, String)> = None;
        let mut last_btr_key = String::new();
        let mut last_btr_tick = Instant::now();
        let mut first_poll_done = false;
        let mut pending_force_rescan = false;
        let mut pending_emit = false;
        let mut catchup_rounds: u32 = 0;

        loop {
            std::thread::sleep(if catchup_rounds > 0 {
                Duration::from_millis(5)
            } else {
                Duration::from_millis(900)
            });

            let logs_dir = config_state
                .lock()
                .ok()
                .and_then(|c| c.logs_dir.clone())
                .map(PathBuf::from);

            let Some(base_logs) = logs_dir else {
                tracked_logs_dir = None;
                cached_latest_raid = None;
                reader.reset();
                reader.session_dir.clear();
                pending_emit = false;
                pending_force_rescan = false;
                catchup_rounds = 0;
                continue;
            };

            let force_rescan = rescan_flag
                .lock()
                .map(|mut f| std::mem::replace(&mut *f, false))
                .unwrap_or(false);

            if force_rescan {
                pending_force_rescan = true;
            }

            if tracked_logs_dir.as_ref() != Some(&base_logs) || force_rescan {
                tracked_logs_dir = Some(base_logs.clone());
                cached_latest_raid = None;
                reader.reset();
                reader.session_dir.clear();
                last_emitted_map_key = None;
                last_btr_key.clear();
                first_poll_done = false;
                pending_emit = false;
                catchup_rounds = 0;
            }

            let read_res = tailer.poll_session(&base_logs, &mut reader);
            if read_res.session_switched {
                cached_latest_raid = None;
                last_emitted_map_key = None;
                last_btr_key.clear();
                first_poll_done = false;
                pending_emit = false;
                catchup_rounds = 0;
            }

            if read_res.changed {
                pending_emit = true;
            }

            if !read_res.caught_up && catchup_rounds < 32 {
                catchup_rounds += 1;
                continue;
            }
            catchup_rounds = 0;

            let effective_changed = pending_emit;
            pending_emit = false;
            let effective_rescan = pending_force_rescan;
            pending_force_rescan = false;

            let btr_forced = btr_dirty.swap(false, Ordering::Relaxed);
            let btr_timer_due =
                !last_btr_key.is_empty() && last_btr_tick.elapsed() >= Duration::from_secs(2);

            if effective_changed || !first_poll_done || btr_timer_due || btr_forced {
                if effective_changed || !first_poll_done {
                    let reduced = reduce_raids(&reader.events, &reader.session_dir);
                    cached_latest_raid = reduced.latest_raid;
                    if let Some(cutoff) = reduced.prune_cutoff {
                        reader.prune_before(cutoff);
                    }
                }

                if let Some(latest_raid) = cached_latest_raid.as_ref() {
                    let override_side = btr_override_state
                        .lock()
                        .ok()
                        .and_then(|g| {
                            if g.0 == latest_raid.key {
                                Some(g.1.clone())
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| "auto".to_string());

                    let (snapshot, btr_key) = build_snapshot(latest_raid, &override_side);
                    let btr_changed = btr_key != last_btr_key || btr_forced;
                    if btr_timer_due {
                        last_btr_tick = Instant::now();
                    }

                    if effective_changed || !first_poll_done || btr_changed {
                        last_btr_key = btr_key;
                        last_btr_tick = Instant::now();

                        if let Ok(mut guard) = tracker_state.lock() {
                            *guard = Some(snapshot.clone());
                        }
                        let _ = app.emit("raid-state-updated", &snapshot);
                    }

                    if !snapshot.map_id.is_empty() && (!snapshot.raid_ended || effective_rescan)
                    {
                        let map_pair = (latest_raid.key.clone(), snapshot.map_id.clone());
                        if last_emitted_map_key.as_ref() != Some(&map_pair) {
                            last_emitted_map_key = Some(map_pair);
                            let _ = app.emit(
                                "raid-map-detected",
                                RaidMapDetectedPayload {
                                    map_id: snapshot.map_id.clone(),
                                    source: if snapshot.has_ai_data {
                                        "PvE 상세 로그".to_string()
                                    } else {
                                        "레이드 로그".to_string()
                                    },
                                },
                            );
                        }
                    }
                }
                first_poll_done = true;
            }
        }
    });
}

#[tauri::command]
pub fn get_raid_snapshot(state: State<RaidTrackerState>) -> Option<RaidSnapshotDto> {
    state.latest_snapshot.lock().ok().and_then(|g| g.clone())
}

#[tauri::command]
pub fn rescan_logs(state: State<RaidTrackerState>) {
    if let Ok(mut f) = state.rescan_requested.lock() {
        *f = true;
    }
}

#[tauri::command]
pub fn set_btr_spawn_side(state: State<RaidTrackerState>, raid_key: String, side: String) {
    let normalized = match side.as_str() {
        "west" | "east" => side,
        _ => "auto".to_string(),
    };
    if let Ok(mut g) = state.btr_spawn_override.lock() {
        *g = (raid_key, normalized);
    }
    state.btr_dirty.store(true, Ordering::Relaxed);
}