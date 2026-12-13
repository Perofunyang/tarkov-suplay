use crate::config::AppConfig;
use chrono::Local;
use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerPositionDto {
    pub pos: [f64; 3],
    pub forward: [f64; 2], // Unity XZ 평면 정규화 시선 벡터 [fx, fz]
    pub time: String,
    pub file_name: String,
}

pub struct PlayerTrackerState {
    pub latest_position: Arc<Mutex<Option<PlayerPositionDto>>>,
}

struct NewScreenshot {
    mtime: SystemTime,
    name: String,
    pos: [f64; 3],
    forward: [f64; 2],
}

fn build_screenshot_regex() -> Regex {
    Regex::new(
        r"_(-?\d+(?:\.\d+)?),\s*(-?\d+(?:\.\d+)?),\s*(-?\d+(?:\.\d+)?)_(-?\d+(?:\.\d+)?),\s*(-?\d+(?:\.\d+)?),\s*(-?\d+(?:\.\d+)?),\s*(-?\d+(?:\.\d+)?)_[^_]*\.(?:png|jpg|jpeg)$",
    )
    .unwrap()
}

pub fn parse_screenshot_filename(name: &str, re: &Regex) -> Option<([f64; 3], [f64; 2])> {
    let cap = re.captures(name)?;
    let x: f64 = cap[1].parse().ok()?;
    let y: f64 = cap[2].parse().ok()?;
    let z: f64 = cap[3].parse().ok()?;
    let qx: f64 = cap[4].parse().ok()?;
    let qy: f64 = cap[5].parse().ok()?;
    let qz: f64 = cap[6].parse().ok()?;
    let qw: f64 = cap[7].parse().ok()?;

    if ![x, y, z, qx, qy, qz, qw].iter().all(|v| v.is_finite()) {
        return None;
    }

    // Unity 왼손 좌표계 Forward (0, 0, 1) 에 쿼터니언 (qx, qy, qz, qw) 적용 -> XZ 평면 투영
    let fx = 2.0 * (qx * qz + qw * qy);
    let fz = 1.0 - 2.0 * (qx * qx + qy * qy);
    let len = (fx * fx + fz * fz).sqrt();
    let forward = if len > 1e-6 {
        [fx / len, fz / len]
    } else {
        [0.0, 1.0]
    };

    Some(([x, y, z], forward))
}

fn collect_existing_files(dir: &PathBuf) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && let Some(name) = p.file_name().and_then(|n| n.to_str())
            {
                set.insert(name.to_string());
            }
        }
    }
    set
}

pub fn spawn_screenshot_watcher(
    app: AppHandle,
    config_state: Arc<Mutex<AppConfig>>,
    player_state: Arc<Mutex<Option<PlayerPositionDto>>>,
) {
    std::thread::spawn(move || {
        let re = build_screenshot_regex();
        let mut tracked_dir: Option<PathBuf> = None;
        let mut seen_files: HashSet<String> = HashSet::new();
        let mut pending_deletes: Vec<(PathBuf, Instant)> = Vec::new();

        loop {
            std::thread::sleep(Duration::from_millis(300));

            let (ss_dir, auto_delete) = config_state
                .lock()
                .map(|c| (c.screenshots_dir.clone(), c.auto_delete_screenshots))
                .unwrap_or((None, false));

            if !auto_delete {
                pending_deletes.clear();
            } else if !pending_deletes.is_empty() {
                let mut keep = Vec::new();
                for (path, queued_at) in pending_deletes.drain(..) {
                    if queued_at.elapsed() >= Duration::from_millis(1500) {
                        let _ = fs::remove_file(&path);
                    } else {
                        keep.push((path, queued_at));
                    }
                }
                pending_deletes = keep;
            }

            let Some(dir_str) = ss_dir else {
                tracked_dir = None;
                seen_files.clear();
                continue;
            };
            let dir = PathBuf::from(dir_str);
            if !dir.is_dir() {
                continue;
            }

            if tracked_dir.as_ref() != Some(&dir) {
                tracked_dir = Some(dir.clone());
                seen_files = collect_existing_files(&dir);
                continue;
            }

            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };

            let mut newest: Option<NewScreenshot> = None;
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()).map(String::from) else {
                    continue;
                };
                if seen_files.contains(&name) {
                    continue;
                }
                let Some((pos, forward)) = parse_screenshot_filename(&name, &re) else {
                    seen_files.insert(name);
                    continue;
                };

                seen_files.insert(name.clone());
                if auto_delete {
                    pending_deletes.push((p.clone(), Instant::now()));
                }

                let mtime = fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::now());
                if newest.as_ref().is_none_or(|b| mtime >= b.mtime) {
                    newest = Some(NewScreenshot {
                        mtime,
                        name,
                        pos,
                        forward,
                    });
                }
            }

            if let Some(shot) = newest {
                let dto = PlayerPositionDto {
                    pos: shot.pos,
                    forward: shot.forward,
                    time: Local::now().format("%H:%M:%S").to_string(),
                    file_name: shot.name,
                };
                if let Ok(mut guard) = player_state.lock() {
                    *guard = Some(dto.clone());
                }
                let _ = app.emit("player-position-updated", &dto);
            }
        }
    });
}

#[tauri::command]
pub fn get_player_position(state: State<PlayerTrackerState>) -> Option<PlayerPositionDto> {
    state.latest_position.lock().ok().and_then(|g| g.clone())
}

#[tauri::command]
pub fn clear_player_position(state: State<PlayerTrackerState>) {
    if let Ok(mut g) = state.latest_position.lock() {
        *g = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_eft_screenshot_filename() {
        let re = build_screenshot_regex();
        let name = "2026-09-07[23-05]_58.02, 1.75, 49.47_0.01518, 0.90924, -0.03197, 0.41476_15.47 (0).png";
        let (pos, fwd) = parse_screenshot_filename(name, &re).unwrap();
        assert_eq!(pos, [58.02, 1.75, 49.47]);
        let len = (fwd[0] * fwd[0] + fwd[1] * fwd[1]).sqrt();
        assert!((len - 1.0).abs() < 1e-5);
    }

    #[test]
    fn computes_unity_forward_for_identity_and_90_deg_yaw() {
        let re = build_screenshot_regex();

        let (_, f_id) = parse_screenshot_filename(
            "2026-12-13[14-00]_-10.5, 2.0, -30.25_0, 0, 0, 1_1.0 (0).png",
            &re,
        )
        .unwrap();
        assert!((f_id[0] - 0.0).abs() < 1e-5);
        assert!((f_id[1] - 1.0).abs() < 1e-5);

        let (_, f_90) = parse_screenshot_filename(
            "2026-12-13[14-00]_0, 0, 0_0, 0.7071068, 0, 0.7071068_1.0 (0).png",
            &re,
        )
        .unwrap();
        assert!((f_90[0] - 1.0).abs() < 1e-5);
        assert!(f_90[1].abs() < 1e-5);
    }

    #[test]
    fn ignores_non_coordinate_screenshots() {
        let re = build_screenshot_regex();
        assert!(parse_screenshot_filename("2026-12-13[14-00].png", &re).is_none());
    }
}