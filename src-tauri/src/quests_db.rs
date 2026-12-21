use crate::config::{current_game_mode, GamePathState};
use crate::quests::{QuestCatalogDto, QuestCatalogState};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};

pub struct QuestDbState {
    pub conn: Arc<Mutex<Option<Connection>>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuestProgressDto {
    pub game_mode: String,
    pub player_level: i32,
    pub player_faction: String,
    pub prestige_level: i32,
    pub skills: HashMap<String, i32>,
    pub prestige_manual_done: Vec<String>,
    pub task_statuses: HashMap<String, String>,
    pub completed_objectives: HashMap<String, Vec<String>>,
    pub collector_found_ids: Vec<String>,
    pub hideout_levels: HashMap<String, i32>,
    #[serde(default)]
    pub has_prestige_backup: bool,
    #[serde(default)]
    pub goals: GoalConfigDto,
    #[serde(default)]
    pub story_done_ids: Vec<String>,
    #[serde(default)]
    pub hidden_task_ids: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveToggleResult {
    pub progress: QuestProgressDto,
    pub auto_completed: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CompletePrereqsResult {
    pub progress: QuestProgressDto,
    pub completed_task_ids: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ResetQuestItemsResult {
    pub progress: QuestProgressDto,
    pub reset_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GoalConfigDto {
    #[serde(default)]
    pub kappa: bool,
    #[serde(default)]
    pub prestige: bool,
    #[serde(default = "default_ending")]
    pub ending: String, // "none" | "survivor" | "savior" | "debtor" | "fallen"
    #[serde(default)]
    pub filter_only: bool,
}

fn default_ending() -> String {
    "none".to_string()
}

impl Default for GoalConfigDto {
    fn default() -> Self {
        Self {
            kappa: false,
            prestige: false,
            ending: default_ending(),
            filter_only: false,
        }
    }
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn has_column(conn: &Connection, table: &str, col: &str) -> bool {
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info({table})")) else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return false;
    };
    rows.flatten().any(|name| name == col)
}

fn table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
        params![table],
        |_| Ok(true),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or(false)
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
        .map_err(|e| format!("SQLite PRAGMA 실패: {e}"))?;

    let need_migrate = table_exists(conn, "task_progress")
        && !has_column(conn, "task_progress", "game_mode");
    if need_migrate {
        let tx_sql = "
            BEGIN TRANSACTION;
            ALTER TABLE user_profile RENAME TO user_profile_v1;
            ALTER TABLE task_progress RENAME TO task_progress_v1;
            ALTER TABLE objective_progress RENAME TO objective_progress_v1;
            CREATE TABLE user_profile (
                game_mode TEXT PRIMARY KEY CHECK (game_mode IN ('pve', 'regular')),
                player_level INTEGER NOT NULL DEFAULT 1,
                player_faction TEXT NOT NULL DEFAULT 'ANY' CHECK (player_faction IN ('ANY', 'BEAR', 'USEC')),
                prestige_level INTEGER NOT NULL DEFAULT 0,
                skills_json TEXT NOT NULL DEFAULT '{}',
                prestige_manual_json TEXT NOT NULL DEFAULT '[]',
                updated_at TEXT NOT NULL
            );
            CREATE TABLE task_progress (
                game_mode TEXT NOT NULL CHECK (game_mode IN ('pve', 'regular')),
                task_id TEXT NOT NULL,
                status TEXT NOT NULL CHECK (status IN ('in_progress', 'completed')),
                updated_at TEXT NOT NULL,
                PRIMARY KEY (game_mode, task_id)
            );
            CREATE TABLE objective_progress (
                game_mode TEXT NOT NULL CHECK (game_mode IN ('pve', 'regular')),
                task_id TEXT NOT NULL,
                objective_id TEXT NOT NULL,
                completed INTEGER NOT NULL DEFAULT 1,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (game_mode, task_id, objective_id)
            );
            INSERT OR IGNORE INTO user_profile (game_mode, player_level, player_faction, updated_at)
                SELECT 'pve', player_level, player_faction, updated_at FROM user_profile_v1;
            INSERT OR IGNORE INTO task_progress (game_mode, task_id, status, updated_at)
                SELECT 'pve', task_id, status, updated_at FROM task_progress_v1;
            INSERT OR IGNORE INTO objective_progress (game_mode, task_id, objective_id, completed, updated_at)
                SELECT 'pve', task_id, objective_id, completed, updated_at FROM objective_progress_v1;
            DROP TABLE user_profile_v1;
            DROP TABLE task_progress_v1;
            DROP TABLE objective_progress_v1;
            COMMIT;
        ";
        conn.execute_batch(tx_sql)
            .map_err(|e| format!("quests.db v2 마이그레이션 실패: {e}"))?;
    }

    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS user_profile (
            game_mode TEXT PRIMARY KEY CHECK (game_mode IN ('pve', 'regular')),
            player_level INTEGER NOT NULL DEFAULT 1,
            player_faction TEXT NOT NULL DEFAULT 'ANY' CHECK (player_faction IN ('ANY', 'BEAR', 'USEC')),
            prestige_level INTEGER NOT NULL DEFAULT 0,
            skills_json TEXT NOT NULL DEFAULT '{}',
            prestige_manual_json TEXT NOT NULL DEFAULT '[]',
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS task_progress (
            game_mode TEXT NOT NULL CHECK (game_mode IN ('pve', 'regular')),
            task_id TEXT NOT NULL,
            status TEXT NOT NULL CHECK (status IN ('in_progress', 'completed')),
            updated_at TEXT NOT NULL,
            PRIMARY KEY (game_mode, task_id)
        );
        CREATE TABLE IF NOT EXISTS objective_progress (
            game_mode TEXT NOT NULL CHECK (game_mode IN ('pve', 'regular')),
            task_id TEXT NOT NULL,
            objective_id TEXT NOT NULL,
            completed INTEGER NOT NULL DEFAULT 1,
            updated_at TEXT NOT NULL,
            PRIMARY KEY (game_mode, task_id, objective_id)
        );
        CREATE TABLE IF NOT EXISTS collector_progress (
            game_mode TEXT NOT NULL CHECK (game_mode IN ('pve', 'regular')),
            item_id TEXT NOT NULL,
            found INTEGER NOT NULL DEFAULT 1,
            updated_at TEXT NOT NULL,
            PRIMARY KEY (game_mode, item_id)
        );
        CREATE TABLE IF NOT EXISTS hideout_progress (
            game_mode TEXT NOT NULL CHECK (game_mode IN ('pve', 'regular')),
            station_id TEXT NOT NULL,
            level INTEGER NOT NULL DEFAULT 0,
            updated_at TEXT NOT NULL,
            PRIMARY KEY (game_mode, station_id)
        );
        CREATE TABLE IF NOT EXISTS prestige_backup (
            game_mode TEXT PRIMARY KEY CHECK (game_mode IN ('pve', 'regular')),
            snapshot_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS hidden_tasks (
            game_mode TEXT NOT NULL CHECK (game_mode IN ('pve', 'regular')),
            task_id TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            PRIMARY KEY (game_mode, task_id)
        );
        ",
    )
    .map_err(|e| format!("quests.db 스키마 초기화 실패: {e}"))?;

    let ts = now_rfc3339();
    for mode in ["pve", "regular"] {
        conn.execute(
            "INSERT OR IGNORE INTO user_profile (game_mode, player_level, player_faction, updated_at) VALUES (?1, 1, 'ANY', ?2)",
            params![mode, ts],
        )
        .map_err(|e| format!("기본 프로필 생성 실패: {e}"))?;
    }

    if !has_column(conn, "user_profile", "goals_json") {
        conn.execute("ALTER TABLE user_profile ADD COLUMN goals_json TEXT NOT NULL DEFAULT '{}'", [])
            .map_err(|e| e.to_string())?;
    }
    if !has_column(conn, "user_profile", "story_done_json") {
        conn.execute("ALTER TABLE user_profile ADD COLUMN story_done_json TEXT NOT NULL DEFAULT '[]'", [])
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

pub fn open_quest_db(app: &AppHandle) -> Option<Connection> {
    let dir = app.path().app_config_dir().ok()?;
    fs::create_dir_all(&dir).ok()?;
    open_quest_db_at(&dir.join("quests.db")).ok()
}

fn open_quest_db_at(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("quests.db 열기 실패: {e}"))?;
    init_schema(&conn)?;
    Ok(conn)
}

fn ensure_profile_row(tx: &rusqlite::Transaction<'_>, mode: &str, ts: &str) -> Result<(), String> {
    tx.execute(
        "INSERT OR IGNORE INTO user_profile (game_mode, player_level, player_faction, updated_at) VALUES (?1, 1, 'ANY', ?2)",
        params![mode, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn bump_level_tx(
    tx: &rusqlite::Transaction<'_>,
    mode: &str,
    min_level: i32,
    ts: &str,
) -> Result<(), String> {
    if min_level <= 1 {
        return Ok(());
    }
    ensure_profile_row(tx, mode, ts)?;
    tx.execute(
        "UPDATE user_profile SET player_level = ?2, updated_at = ?3 WHERE game_mode = ?1 AND player_level < ?2",
        params![mode, min_level.clamp(1, 100), ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn read_progress(conn: &Connection, mode: &str) -> Result<QuestProgressDto, String> {
    let (
        player_level,
        player_faction,
        prestige_level,
        skills_json,
        manual_json,
        goals_json,
        story_json,
    ) = conn
        .query_row(
            "SELECT player_level, player_faction, prestige_level, skills_json, prestige_manual_json, goals_json, story_done_json
             FROM user_profile WHERE game_mode = ?1",
            params![mode],
            |row| {
                Ok((
                    row.get::<_, i32>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i32>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or((
            1,
            "ANY".into(),
            0,
            "{}".into(),
            "[]".into(),
            "{}".into(),
            "[]".into(),
        ));

    let skills: HashMap<String, i32> = serde_json::from_str(&skills_json).unwrap_or_default();
    let mut prestige_manual_done: Vec<String> =
        serde_json::from_str(&manual_json).unwrap_or_default();
    prestige_manual_done.sort();
    let goals: GoalConfigDto = serde_json::from_str(&goals_json).unwrap_or_default();
    let mut story_done_ids: Vec<String> =
        serde_json::from_str(&story_json).unwrap_or_default();
    story_done_ids.sort();

    let mut task_statuses = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT task_id, status FROM task_progress WHERE game_mode = ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![mode], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let (tid, st) = r.map_err(|e| e.to_string())?;
            task_statuses.insert(tid, st);
        }
    }

    let mut completed_objectives: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT task_id, objective_id FROM objective_progress
                 WHERE game_mode = ?1 AND completed = 1 ORDER BY task_id, objective_id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![mode], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let (tid, oid) = r.map_err(|e| e.to_string())?;
            completed_objectives.entry(tid).or_default().push(oid);
        }
    }

    let mut collector_found_ids = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT item_id FROM collector_progress WHERE game_mode = ?1 AND found = 1 ORDER BY item_id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![mode], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows {
            collector_found_ids.push(r.map_err(|e| e.to_string())?);
        }
    }

    let mut hideout_levels = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT station_id, level FROM hideout_progress WHERE game_mode = ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![mode], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let (sid, lv) = r.map_err(|e| e.to_string())?;
            hideout_levels.insert(sid, lv);
        }
    }

    let has_prestige_backup = conn
        .query_row(
            "SELECT 1 FROM prestige_backup WHERE game_mode = ?1",
            params![mode],
            |_| Ok(true),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(false);

    let mut hidden_task_ids = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT task_id FROM hidden_tasks WHERE game_mode = ?1 ORDER BY task_id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![mode], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows {
            hidden_task_ids.push(r.map_err(|e| e.to_string())?);
        }
    }

    Ok(QuestProgressDto {
        game_mode: mode.to_string(),
        player_level,
        player_faction,
        prestige_level,
        skills,
        prestige_manual_done,
        task_statuses,
        completed_objectives,
        collector_found_ids,
        hideout_levels,
        has_prestige_backup,
        goals,
        story_done_ids,
        hidden_task_ids,
    })
}

fn normalize_profile_faction(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "ANY" | "ALL" | "" => Ok("ANY"),
        "BEAR" => Ok("BEAR"),
        "USEC" => Ok("USEC"),
        _ => Err(format!("지원하지 않는 진영 값입니다: {raw}")),
    }
}

fn task_meta_from_catalog(
    catalog_state: &QuestCatalogState,
    mode: &str,
    task_id: &str,
) -> (Vec<String>, i32) {
    catalog_state
        .catalog
        .lock()
        .ok()
        .and_then(|g| {
            g.as_ref().filter(|c| c.game_mode == mode).and_then(|cat| {
                cat.tasks.iter().find(|t| t.id == task_id).map(|t| {
                    let req = t
                        .objectives
                        .iter()
                        .filter(|o| !o.optional)
                        .map(|o| o.id.clone())
                        .collect();
                    (req, t.min_player_level)
                })
            })
        })
        .unwrap_or_default()
}

fn collect_transitive_prereqs(catalog: &QuestCatalogDto, target_task_id: &str) -> (Vec<String>, i32) {
    let task_map: HashMap<&str, (&[String], i32)> = catalog
        .tasks
        .iter()
        .map(|t| (t.id.as_str(), (t.prereq_task_ids.as_slice(), t.min_player_level)))
        .collect();
    let Some((start, _)) = task_map.get(target_task_id) else {
        return (Vec::new(), 0);
    };
    let mut visited = HashSet::from([target_task_id.to_string()]);
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut result = Vec::new();
    let mut max_lv = 0i32;

    for p in *start {
        if visited.insert(p.clone()) {
            queue.push_back(p.clone());
        }
    }
    while let Some(cur) = queue.pop_front() {
        result.push(cur.clone());
        if let Some((parents, lv)) = task_map.get(cur.as_str()) {
            max_lv = max_lv.max(*lv);
            for p in *parents {
                if visited.insert(p.clone()) {
                    queue.push_back(p.clone());
                }
            }
        }
    }
    (result, max_lv)
}

pub fn apply_quest_log_events(
    conn: &mut Connection,
    mode: &str,
    events: &[(String, String)],
    task_min_levels: &HashMap<String, i32>,
) -> Result<usize, String> {
    if events.is_empty() {
        return Ok(0);
    }
    let ts = now_rfc3339();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut changed = 0usize;
    let mut max_lv = 0i32;

    for (tid, next_st) in events {
        if tid.is_empty() {
            continue;
        }
        let cur_st: Option<String> = tx
            .query_row(
                "SELECT status FROM task_progress WHERE game_mode = ?1 AND task_id = ?2",
                params![mode, tid],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if cur_st.as_deref() == Some("completed") || cur_st.as_deref() == Some(next_st.as_str()) {
            continue;
        }
        tx.execute(
            "INSERT INTO task_progress (game_mode, task_id, status, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(game_mode, task_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at",
            params![mode, tid, next_st, ts],
        )
        .map_err(|e| e.to_string())?;
        changed += 1;
        if next_st == "completed"
            && let Some(&lv) = task_min_levels.get(tid)
        {
            max_lv = max_lv.max(lv);
        }
    }
    if max_lv > 1 {
        bump_level_tx(&tx, mode, max_lv, &ts)?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(changed)
}

#[tauri::command]
pub fn get_quest_progress(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_ref().ok_or("quests.db를 열지 못했습니다.")?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_player_profile(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    level: i32,
    faction: String,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let norm_fac = normalize_profile_faction(&faction)?;
    let guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_ref().ok_or("quests.db를 열지 못했습니다.")?;
    conn.execute(
        "INSERT INTO user_profile (game_mode, player_level, player_faction, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(game_mode) DO UPDATE SET
           player_level = excluded.player_level,
           player_faction = excluded.player_faction,
           updated_at = excluded.updated_at",
        params![mode, level.clamp(1, 100), norm_fac, now_rfc3339()],
    )
    .map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_task_status(
    path_state: State<'_, GamePathState>,
    catalog_state: State<'_, QuestCatalogState>,
    db_state: State<'_, QuestDbState>,
    task_id: String,
    status: String,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let (_, min_lv) = task_meta_from_catalog(&catalog_state, &mode, task_id.trim());
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let ts = now_rfc3339();
    let tid = task_id.trim();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    match status.trim().to_ascii_lowercase().as_str() {
        "none" | "not_started" => {
            tx.execute(
                "DELETE FROM objective_progress WHERE game_mode = ?1 AND task_id = ?2",
                params![mode, tid],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "DELETE FROM task_progress WHERE game_mode = ?1 AND task_id = ?2",
                params![mode, tid],
            )
            .map_err(|e| e.to_string())?;
        }
        "in_progress" | "completed" => {
            let st = status.trim().to_ascii_lowercase();
            tx.execute(
                "INSERT INTO task_progress (game_mode, task_id, status, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(game_mode, task_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at",
                params![mode, tid, st, ts],
            )
            .map_err(|e| e.to_string())?;
            if st == "completed" {
                bump_level_tx(&tx, &mode, min_lv, &ts)?;
            }
        }
        other => return Err(format!("지원하지 않는 상태: {other}")),
    }
    tx.commit().map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_objective_done(
    path_state: State<'_, GamePathState>,
    catalog_state: State<'_, QuestCatalogState>,
    db_state: State<'_, QuestDbState>,
    task_id: String,
    objective_id: String,
    done: bool,
) -> Result<ObjectiveToggleResult, String> {
    let mode = current_game_mode(&path_state);
    let (required_obj_ids, min_lv) = task_meta_from_catalog(&catalog_state, &mode, task_id.trim());
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let ts = now_rfc3339();
    let (tid, oid) = (task_id.trim(), objective_id.trim());
    let mut auto_completed = false;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    if done {
        tx.execute(
            "INSERT OR IGNORE INTO task_progress (game_mode, task_id, status, updated_at) VALUES (?1, ?2, 'in_progress', ?3)",
            params![mode, tid, ts],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO objective_progress (game_mode, task_id, objective_id, completed, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4)
             ON CONFLICT(game_mode, task_id, objective_id) DO UPDATE SET completed = 1, updated_at = excluded.updated_at",
            params![mode, tid, oid, ts],
        )
        .map_err(|e| e.to_string())?;

        if !required_obj_ids.is_empty() {
            let mut done_set = HashSet::new();
            {
                let mut stmt = tx
                    .prepare(
                        "SELECT objective_id FROM objective_progress WHERE game_mode = ?1 AND task_id = ?2 AND completed = 1",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![mode, tid], |r| r.get::<_, String>(0))
                    .map_err(|e| e.to_string())?;
                for r in rows {
                    done_set.insert(r.map_err(|e| e.to_string())?);
                }
            }
            if required_obj_ids.iter().all(|id| done_set.contains(id)) {
                let updated = tx
                    .execute(
                        "UPDATE task_progress SET status = 'completed', updated_at = ?3
                         WHERE game_mode = ?1 AND task_id = ?2 AND status != 'completed'",
                        params![mode, tid, ts],
                    )
                    .map_err(|e| e.to_string())?;
                auto_completed = updated > 0;
                if auto_completed {
                    bump_level_tx(&tx, &mode, min_lv, &ts)?;
                }
            }
        }
    } else {
        tx.execute(
            "DELETE FROM objective_progress WHERE game_mode = ?1 AND task_id = ?2 AND objective_id = ?3",
            params![mode, tid, oid],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE task_progress SET status = 'in_progress', updated_at = ?3
             WHERE game_mode = ?1 AND task_id = ?2 AND status = 'completed'",
            params![mode, tid, ts],
        )
        .map_err(|e| e.to_string())?;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(ObjectiveToggleResult {
        progress: read_progress(conn, &mode)?,
        auto_completed,
    })
}

#[tauri::command]
pub fn complete_prerequisites(
    path_state: State<'_, GamePathState>,
    catalog_state: State<'_, QuestCatalogState>,
    db_state: State<'_, QuestDbState>,
    task_id: String,
) -> Result<CompletePrereqsResult, String> {
    let mode = current_game_mode(&path_state);
    let (prereq_ids, max_lv) = {
        let g = catalog_state.catalog.lock().map_err(|_| "카탈로그 락 실패".to_string())?;
        let cat = g.as_ref().ok_or("먼저 퀘스트 카탈로그를 불러와 주세요.")?;
        collect_transitive_prereqs(cat, task_id.trim())
    };
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let ts = now_rfc3339();
    let mut completed_task_ids = Vec::new();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for pid in prereq_ids {
        let cur: Option<String> = tx
            .query_row(
                "SELECT status FROM task_progress WHERE game_mode = ?1 AND task_id = ?2",
                params![mode, pid],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if cur.as_deref() == Some("completed") {
            continue;
        }
        tx.execute(
            "INSERT INTO task_progress (game_mode, task_id, status, updated_at)
             VALUES (?1, ?2, 'completed', ?3)
             ON CONFLICT(game_mode, task_id) DO UPDATE SET status = 'completed', updated_at = excluded.updated_at",
            params![mode, pid, ts],
        )
        .map_err(|e| e.to_string())?;
        completed_task_ids.push(pid);
    }
    if !completed_task_ids.is_empty() {
        bump_level_tx(&tx, &mode, max_lv, &ts)?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(CompletePrereqsResult {
        progress: read_progress(conn, &mode)?,
        completed_task_ids,
    })
}

#[tauri::command]
pub fn reset_quest_items_on_map(
    path_state: State<'_, GamePathState>,
    catalog_state: State<'_, QuestCatalogState>,
    db_state: State<'_, QuestDbState>,
    map_id: String,
) -> Result<ResetQuestItemsResult, String> {
    let mode = current_game_mode(&path_state);
    let mid = map_id.trim();
    let targets = {
        let g = catalog_state.catalog.lock().map_err(|_| "카탈로그 락 실패".to_string())?;
        let cat = g.as_ref().ok_or("먼저 퀘스트 카탈로그를 불러와 주세요.")?;
        let mut out = Vec::new();
        for task in &cat.tasks {
            for obj in &task.objectives {
                if obj.obj_type != "findQuestItem" {
                    continue;
                }
                let hit = obj.maps.iter().any(|m| m == mid)
                    || (obj.maps.is_empty() && task.map_id.as_deref() == Some(mid))
                    || obj.possible_locations.iter().any(|pl| pl.map_id == mid)
                    || obj.zones.iter().any(|z| z.map_id.as_deref() == Some(mid));
                if hit {
                    out.push((task.id.clone(), obj.id.clone()));
                }
            }
        }
        out
    };
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut reset_count = 0usize;
    for (tid, oid) in targets {
        reset_count += tx
            .execute(
                "DELETE FROM objective_progress
                 WHERE game_mode = ?1 AND task_id = ?2 AND objective_id = ?3
                   AND EXISTS (SELECT 1 FROM task_progress tp WHERE tp.game_mode = ?1 AND tp.task_id = ?2 AND tp.status = 'in_progress')",
                params![mode, tid, oid],
            )
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(ResetQuestItemsResult {
        progress: read_progress(conn, &mode)?,
        reset_count,
    })
}

#[tauri::command]
pub fn set_collector_item(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    item_id: String,
    found: bool,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_ref().ok_or("quests.db를 열지 못했습니다.")?;
    if found {
        conn.execute(
            "INSERT INTO collector_progress (game_mode, item_id, found, updated_at)
             VALUES (?1, ?2, 1, ?3)
             ON CONFLICT(game_mode, item_id) DO UPDATE SET found = 1, updated_at = excluded.updated_at",
            params![mode, item_id.trim(), now_rfc3339()],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "DELETE FROM collector_progress WHERE game_mode = ?1 AND item_id = ?2",
            params![mode, item_id.trim()],
        )
        .map_err(|e| e.to_string())?;
    }
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_hideout_level(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    station_id: String,
    level: i32,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_ref().ok_or("quests.db를 열지 못했습니다.")?;
    conn.execute(
        "INSERT INTO hideout_progress (game_mode, station_id, level, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(game_mode, station_id) DO UPDATE SET level = excluded.level, updated_at = excluded.updated_at",
        params![mode, station_id.trim(), level.max(0), now_rfc3339()],
    )
    .map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_prestige_level(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    prestige_level: i32,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_ref().ok_or("quests.db를 열지 못했습니다.")?;
    conn.execute(
        "UPDATE user_profile SET prestige_level = ?2, updated_at = ?3 WHERE game_mode = ?1",
        params![mode, prestige_level.clamp(0, 10), now_rfc3339()],
    )
    .map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_prestige_condition_done(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    condition_id: String,
    done: bool,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let raw: String = conn
        .query_row(
            "SELECT prestige_manual_json FROM user_profile WHERE game_mode = ?1",
            params![mode],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| "[]".into());
    let mut set: HashSet<String> = serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .collect();
    if done {
        set.insert(condition_id.trim().to_string());
    } else {
        set.remove(condition_id.trim());
    }
    let mut list: Vec<String> = set.into_iter().collect();
    list.sort();
    conn.execute(
        "UPDATE user_profile SET prestige_manual_json = ?2, updated_at = ?3 WHERE game_mode = ?1",
        params![mode, serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()), now_rfc3339()],
    )
    .map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_skill_level(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    skill_name: String,
    level: i32,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let raw: String = conn
        .query_row(
            "SELECT skills_json FROM user_profile WHERE game_mode = ?1",
            params![mode],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| "{}".into());
    let mut map: HashMap<String, i32> = serde_json::from_str(&raw).unwrap_or_default();
    map.insert(skill_name.trim().to_string(), level.clamp(0, 51));
    conn.execute(
        "UPDATE user_profile SET skills_json = ?2, updated_at = ?3 WHERE game_mode = ?1",
        params![mode, serde_json::to_string(&map).unwrap_or_else(|_| "{}".into()), now_rfc3339()],
    )
    .map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

fn save_backup_tx(tx: &rusqlite::Transaction<'_>, mode: &str, ts: &str) -> Result<(), String> {
    let snap = read_progress(tx, mode)?;
    let json = serde_json::to_string(&snap).map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO prestige_backup (game_mode, snapshot_json, created_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(game_mode) DO UPDATE SET snapshot_json = excluded.snapshot_json, created_at = excluded.created_at",
        params![mode, json, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn reset_mode_tx(
    tx: &rusqlite::Transaction<'_>,
    mode: &str,
    next_prestige: i32,
    ts: &str,
) -> Result<(), String> {
    save_backup_tx(tx, mode, ts)?;
    for sql in [
        "DELETE FROM objective_progress WHERE game_mode = ?1",
        "DELETE FROM task_progress WHERE game_mode = ?1",
        "DELETE FROM collector_progress WHERE game_mode = ?1",
        "DELETE FROM hideout_progress WHERE game_mode = ?1",
    ] {
        tx.execute(sql, params![mode]).map_err(|e| e.to_string())?;
    }
    tx.execute(
        "UPDATE user_profile SET player_level = 1, prestige_level = ?2, skills_json = '{}', prestige_manual_json = '[]', updated_at = ?3 WHERE game_mode = ?1",
        params![mode, next_prestige.clamp(0, 10), ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn reset_for_prestige(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    next_prestige_level: Option<i32>,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let ts = now_rfc3339();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let cur_p: i32 = tx
        .query_row(
            "SELECT prestige_level FROM user_profile WHERE game_mode = ?1",
            params![mode],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(0);
    let target = next_prestige_level.unwrap_or(cur_p + 1);
    reset_mode_tx(&tx, &mode, target, &ts)?;
    tx.commit().map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn restore_prestige_backup(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let ts = now_rfc3339();
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    let raw: String = tx
        .query_row(
            "SELECT snapshot_json FROM prestige_backup WHERE game_mode = ?1",
            params![mode],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("복구할 직전 초기화 백업이 없습니다.".to_string())?;
    let snap: QuestProgressDto =
        serde_json::from_str(&raw).map_err(|e| format!("백업 파싱 실패: {e}"))?;

    for sql in [
        "DELETE FROM objective_progress WHERE game_mode = ?1",
        "DELETE FROM task_progress WHERE game_mode = ?1",
        "DELETE FROM collector_progress WHERE game_mode = ?1",
        "DELETE FROM hideout_progress WHERE game_mode = ?1",
    ] {
        tx.execute(sql, params![mode]).map_err(|e| e.to_string())?;
    }

    tx.execute(
        "INSERT INTO user_profile (game_mode, player_level, player_faction, prestige_level, skills_json, prestige_manual_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(game_mode) DO UPDATE SET
           player_level = excluded.player_level,
           player_faction = excluded.player_faction,
           prestige_level = excluded.prestige_level,
           skills_json = excluded.skills_json,
           prestige_manual_json = excluded.prestige_manual_json,
           updated_at = excluded.updated_at",
        params![
            mode,
            snap.player_level,
            snap.player_faction,
            snap.prestige_level,
            serde_json::to_string(&snap.skills).unwrap_or_else(|_| "{}".into()),
            serde_json::to_string(&snap.prestige_manual_done).unwrap_or_else(|_| "[]".into()),
            ts
        ],
    )
    .map_err(|e| e.to_string())?;

    for (tid, st) in &snap.task_statuses {
        tx.execute(
            "INSERT INTO task_progress (game_mode, task_id, status, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![mode, tid, st, ts],
        )
        .map_err(|e| e.to_string())?;
    }
    for (tid, oids) in &snap.completed_objectives {
        for oid in oids {
            tx.execute(
                "INSERT INTO objective_progress (game_mode, task_id, objective_id, completed, updated_at) VALUES (?1, ?2, ?3, 1, ?4)",
                params![mode, tid, oid, ts],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    for iid in &snap.collector_found_ids {
        tx.execute(
            "INSERT INTO collector_progress (game_mode, item_id, found, updated_at) VALUES (?1, ?2, 1, ?3)",
            params![mode, iid, ts],
        )
        .map_err(|e| e.to_string())?;
    }
    for (sid, lv) in &snap.hideout_levels {
        tx.execute(
            "INSERT INTO hideout_progress (game_mode, station_id, level, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![mode, sid, lv, ts],
        )
        .map_err(|e| e.to_string())?;
    }

    tx.execute("DELETE FROM prestige_backup WHERE game_mode = ?1", params![mode])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn apply_imported_profile(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    level: i32,
    faction: Option<String>,
    prestige_level: Option<i32>,
    skills: HashMap<String, i32>,
    reset_progress: bool,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let ts = now_rfc3339();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    ensure_profile_row(&tx, &mode, &ts)?;

    let (old_fac, old_prestige): (String, i32) = tx
        .query_row(
            "SELECT player_faction, prestige_level FROM user_profile WHERE game_mode = ?1",
            params![mode],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let next_prestige = prestige_level.unwrap_or(old_prestige).clamp(0, 10);
    if reset_progress {
        reset_mode_tx(&tx, &mode, next_prestige, &ts)?;
    }
    let next_fac = match faction {
        Some(f) => normalize_profile_faction(&f)?.to_string(),
        None => old_fac,
    };
    tx.execute(
        "UPDATE user_profile SET player_level = ?2, player_faction = ?3, prestige_level = ?4, skills_json = ?5, updated_at = ?6 WHERE game_mode = ?1",
        params![
            mode,
            level.clamp(1, 100),
            next_fac,
            next_prestige,
            serde_json::to_string(&skills).unwrap_or_else(|_| "{}".into()),
            ts
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_goal_config(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    goals: GoalConfigDto,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_ref().ok_or("quests.db를 열지 못했습니다.")?;
    let json = serde_json::to_string(&goals).unwrap_or_else(|_| "{}".into());
    conn.execute(
        "UPDATE user_profile SET goals_json = ?2, updated_at = ?3 WHERE game_mode = ?1",
        params![mode, json, now_rfc3339()],
    )
    .map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_story_step_done(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    step_id: String,
    done: bool,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let mut guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_mut().ok_or("quests.db를 열지 못했습니다.")?;
    let raw: String = conn
        .query_row(
            "SELECT story_done_json FROM user_profile WHERE game_mode = ?1",
            params![mode],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| "[]".into());
    let mut set: HashSet<String> = serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .collect();
    if done {
        set.insert(step_id.trim().to_string());
    } else {
        set.remove(step_id.trim());
    }
    let mut list: Vec<String> = set.into_iter().collect();
    list.sort();
    conn.execute(
        "UPDATE user_profile SET story_done_json = ?2, updated_at = ?3 WHERE game_mode = ?1",
        params![mode, serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()), now_rfc3339()],
    )
    .map_err(|e| e.to_string())?;
    read_progress(conn, &mode)
}

#[tauri::command]
pub fn set_task_hidden(
    path_state: State<'_, GamePathState>,
    db_state: State<'_, QuestDbState>,
    task_id: String,
    hidden: bool,
) -> Result<QuestProgressDto, String> {
    let mode = current_game_mode(&path_state);
    let guard = db_state.conn.lock().map_err(|_| "quests.db 락 실패".to_string())?;
    let conn = guard.as_ref().ok_or("quests.db를 열지 못했습니다.")?;
    if hidden {
        conn.execute(
            "INSERT INTO hidden_tasks (game_mode, task_id, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(game_mode, task_id) DO UPDATE SET updated_at = excluded.updated_at",
            params![mode, task_id.trim(), now_rfc3339()],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "DELETE FROM hidden_tasks WHERE game_mode = ?1 AND task_id = ?2",
            params![mode, task_id.trim()],
        )
        .map_err(|e| e.to_string())?;
    }
    read_progress(conn, &mode)
}