use crate::config::{current_game_mode, GamePathState};
use crate::quests::QuestCatalogState;
use crate::quests_db::{apply_quest_log_events, get_quest_progress, QuestDbState, QuestProgressDto};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::State;

#[cfg(target_os = "windows")]
use std::os::windows::fs::OpenOptionsExt;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct QuestLogSyncResult {
    pub progress: QuestProgressDto,
    pub scanned_files: usize,
    pub matched_started: usize,
    pub matched_completed: usize,
    pub matched_failed: usize,
    pub updated_count: usize,
}

fn read_file_shared(path: &Path) -> Option<String> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    opts.share_mode(0x0000_0001 | 0x0000_0002 | 0x0000_0004);
    let mut file = opts.open(path).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn extract_json_objects(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let marker = "ChatMessageReceived";

    while let Some(pos) = text[i..].find(marker) {
        let search_from = i + pos + marker.len();
        let Some(rel_open) = text[search_from..].find('{') else {
            break;
        };
        let start = search_from + rel_open;
        let mut depth = 0i32;
        let mut in_str = false;
        let mut escaped = false;
        let mut end = None;

        for (offset, &b) in bytes[start..].iter().enumerate() {
            if in_str {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_str = false;
                }
                continue;
            }
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(start + offset + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(e) = end {
            out.push(&text[start..e]);
            i = e;
        } else {
            break;
        }
    }
    out
}

pub fn parse_quest_notifications(
    text: &str,
    valid_task_ids: &HashSet<String>,
) -> (Vec<(String, String)>, usize, usize, usize) {
    let mut events = Vec::new();
    let (mut started, mut completed, mut failed) = (0usize, 0usize, 0usize);

    for raw in extract_json_objects(text) {
        let Ok(val) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        let msg = val.get("message").unwrap_or(&val);
        let Some(msg_type) = msg.get("type").and_then(|v| v.as_i64()) else {
            continue;
        };
        let Some(tpl) = msg.get("templateId").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(tid) = tpl.split_whitespace().next() else {
            continue;
        };
        if !valid_task_ids.contains(tid) {
            continue;
        }
        match msg_type {
            10 => {
                started += 1;
                events.push((tid.to_string(), "in_progress".to_string()));
            }
            11 => {
                failed += 1;
            }
            12 => {
                completed += 1;
                events.push((tid.to_string(), "completed".to_string()));
            }
            _ => {}
        }
    }
    (events, started, completed, failed)
}

#[tauri::command]
pub fn scan_quest_logs(
    path_state: State<'_, GamePathState>,
    catalog_state: State<'_, QuestCatalogState>,
    db_state: State<'_, QuestDbState>,
) -> Result<QuestLogSyncResult, String> {
    let mode = current_game_mode(&path_state);
    let logs_dir = path_state
        .config
        .lock()
        .ok()
        .and_then(|c| c.logs_dir.clone())
        .map(PathBuf::from)
        .ok_or("먼저 설정에서 타르코프 설치 폴더(Logs)를 지정해 주세요.")?;
    if !logs_dir.is_dir() {
        return Err("Logs 폴더를 찾을 수 없습니다.".to_string());
    }

    let (valid_ids, min_levels): (HashSet<String>, HashMap<String, i32>) = {
        let g = catalog_state.catalog.lock().map_err(|_| "카탈로그 락 실패".to_string())?;
        let cat = g
            .as_ref()
            .ok_or("먼저 퀘스트 카탈로그를 불러와 주세요.")?;
        (
            cat.tasks.iter().map(|t| t.id.clone()).collect(),
            cat.tasks.iter().map(|t| (t.id.clone(), t.min_player_level)).collect(),
        )
    };

    let mut session_dirs: Vec<PathBuf> = fs::read_dir(&logs_dir)
        .map_err(|e| format!("Logs 읽기 실패: {e}"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    session_dirs.sort();

    let mut files = Vec::new();
    for dir in session_dirs {
        if let Ok(entries) = fs::read_dir(dir) {
            let mut sub: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                            let l = n.to_ascii_lowercase();
                            l.contains("notifications") && l.ends_with(".log")
                        })
                })
                .collect();
            sub.sort();
            files.extend(sub);
        }
    }

    let mut all_events = Vec::new();
    let (mut matched_started, mut matched_completed, mut matched_failed) = (0usize, 0usize, 0usize);
    for f in &files {
        if let Some(text) = read_file_shared(f) {
            let (evs, s, c, fl) = parse_quest_notifications(&text, &valid_ids);
            all_events.extend(evs);
            matched_started += s;
            matched_completed += c;
            matched_failed += fl;
        }
    }

    let updated_count = {
        let mut g = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
        let conn = g.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
        apply_quest_log_events(conn, &mode, &all_events, &min_levels)?
    };

    let progress = get_quest_progress(path_state, db_state)?;
    Ok(QuestLogSyncResult {
        progress,
        scanned_files: files.len(),
        matched_started,
        matched_completed,
        matched_failed,
        updated_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quest_start_and_complete_notifications() {
        let sample = r#"
2026-12-19 20:00:00.000|Info|push-notifications|Got notification | ChatMessageReceived {
  "type": "new_message",
  "message": { "type": 10, "templateId": "5967530a86f77462ba22226b 0", "text": "}" }
}
2026-12-19 20:10:00.000|Info|push-notifications|Got notification | ChatMessageReceived {
  "type": "new_message",
  "message": { "type": 12, "templateId": "5967530a86f77462ba22226b 1" }
}
"#;
        let ids = HashSet::from(["5967530a86f77462ba22226b".to_string()]);
        let (evs, s, c, f) = parse_quest_notifications(sample, &ids);
        assert_eq!((s, c, f), (1, 1, 0));
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].1, "in_progress");
        assert_eq!(evs[1].1, "completed");
    }
}