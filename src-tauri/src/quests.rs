use crate::config::{current_game_mode, normalize_game_mode, GamePathState};
use crate::maps::{
    fetch_json_text, json_api_client, load_pve_maps_summary, normalize_api_map_id, parse_pos_xyz,
    parse_translation_dict, write_file_atomic, ExtractPointDto, PveMapsSummary,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Manager, State};

const QUEST_CATALOG_SCHEMA_VERSION: u32 = 5;
const QUEST_CATALOG_TTL_SECS: u64 = 24 * 3600;
const COLLECTOR_TASK_ID: &str = "5c51aac186f77432ea65c552";

pub struct QuestCatalogState {
    pub catalog: Arc<Mutex<Option<QuestCatalogDto>>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedName {
    pub ko: String,
    pub en: String,
    #[serde(default)]
    pub short_ko: String,
    #[serde(default)]
    pub short_en: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuestZoneDto {
    pub id: String,
    pub map_id: Option<String>,
    pub position: [f64; 3],
    pub outline: Vec<[f64; 2]>,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuestPossibleLocationDto {
    pub map_id: String,
    pub positions: Vec<[f64; 3]>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuestExtractMatchDto {
    pub map_id: String,
    pub name_ko: String,
    pub name_en: String,
    pub pos: [f64; 3],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuestObjectiveDto {
    pub id: String,
    #[serde(rename = "type")]
    pub obj_type: String,
    pub description_ko: String,
    pub description_en: String,
    pub optional: bool,
    pub count: i32,
    pub maps: Vec<String>,
    pub zones: Vec<QuestZoneDto>,
    pub possible_locations: Vec<QuestPossibleLocationDto>,
    pub target_names: Vec<String>,
    pub quest_item_id: Option<String>,
    pub marker_item_id: Option<String>,
    pub use_any_item_ids: Vec<String>,
    pub item_ids: Vec<String>,
    pub required_keys: Vec<Vec<String>>,
    pub found_in_raid: bool,
    pub exit_name_ko: Option<String>,
    pub exit_name_en: Option<String>,
    pub exit_status: Vec<String>,
    pub extract_positions: Vec<QuestExtractMatchDto>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuestTaskDto {
    pub id: String,
    pub name_ko: String,
    pub name_en: String,
    pub trader_id: String,
    pub map_id: Option<String>,
    pub min_player_level: i32,
    pub faction_name: String,
    pub kappa_required: bool,
    pub lightkeeper_required: bool,
    pub prereq_task_ids: Vec<String>,
    pub objectives: Vec<QuestObjectiveDto>,
    #[serde(default)]
    pub wiki_link: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HideoutItemReqDto {
    pub item_id: String,
    pub count: i32,
    pub found_in_raid: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HideoutStationReqDto {
    pub station_id: String,
    pub level: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HideoutTraderReqDto {
    pub trader_id: String,
    pub value: i32,
    pub compare_method: String,
    pub requirement_type: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HideoutSkillReqDto {
    pub skill: String,
    pub level: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HideoutLevelDto {
    pub id: String,
    pub level: i32,
    pub construction_time: i64,
    pub item_requirements: Vec<HideoutItemReqDto>,
    pub station_requirements: Vec<HideoutStationReqDto>,
    pub trader_requirements: Vec<HideoutTraderReqDto>,
    pub skill_requirements: Vec<HideoutSkillReqDto>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HideoutStationDto {
    pub id: String,
    pub name_ko: String,
    pub name_en: String,
    pub normalized_name: String,
    pub area_type: i32,
    pub levels: Vec<HideoutLevelDto>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrestigeConditionDto {
    pub id: String,
    pub cond_type: String,
    pub description_ko: String,
    pub description_en: String,
    pub optional: bool,
    pub count: i64,
    pub player_level: Option<i32>,
    pub task_id: Option<String>,
    pub station_id: Option<String>,
    pub skill_name: Option<String>,
    pub item_ids: Vec<String>,
    pub found_in_raid: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrestigeLevelDto {
    pub id: String,
    pub prestige_level: i32,
    pub name_ko: String,
    pub name_en: String,
    pub conditions: Vec<PrestigeConditionDto>,
    #[serde(default)]
    pub transfer_grid_w: Option<i32>,
    #[serde(default)]
    pub transfer_grid_h: Option<i32>,
    #[serde(default)]
    pub skill_transfer_rate: Option<f64>,
    #[serde(default)]
    pub mastering_transfer_rate: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct QuestCatalogDto {
    pub schema_version: u32,
    pub game_mode: String,
    pub fetched_at_utc: String,
    pub traders: HashMap<String, LocalizedName>,
    pub items: HashMap<String, LocalizedName>,
    pub quest_items: HashMap<String, LocalizedName>,
    pub extracts: HashMap<String, Vec<ExtractPointDto>>,
    pub tasks: Vec<QuestTaskDto>,
    pub collector_item_ids: Vec<String>,
    pub hideout: Vec<HideoutStationDto>,
    pub prestige: Vec<PrestigeLevelDto>,
    #[serde(default)]
    pub player_levels: Vec<i64>,
}

fn is_near_3d(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    dx * dx + dy * dy + dz * dz <= tol * tol
}

fn extract_id_str(v: Option<&Value>) -> Option<String> {
    let val = v?;
    if let Some(s) = val.as_str() {
        let t = s.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    } else if let Some(obj) = val.as_object() {
        for field in ["id", "normalizedName"] {
            if let Some(s) = obj.get(field).and_then(|x| x.as_str()) {
                let t = s.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    None
}

fn extract_id_vec(v: Option<&Value>) -> Vec<String> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for item in arr {
        if let Some(id) = extract_id_str(Some(item))
            && seen.insert(id.clone())
        {
            out.push(id);
        }
    }
    out
}

fn extract_str_vec(v: Option<&Value>) -> Vec<String> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for item in arr {
        if let Some(s) = item.as_str() {
            let t = s.trim();
            if !t.is_empty() && seen.insert(t.to_string()) {
                out.push(t.to_string());
            }
        }
    }
    out
}

fn extract_required_keys(v: Option<&Value>) -> Vec<Vec<String>> {
    let Some(outer) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let mut groups = Vec::new();
    for entry in outer {
        let raw_list = entry
            .as_array()
            .or_else(|| entry.get("keys").and_then(|x| x.as_array()));
        let Some(list) = raw_list else { continue };
        let (mut group, mut seen) = (Vec::new(), HashSet::new());
        for item in list {
            if let Some(id) = extract_id_str(Some(item))
                && seen.insert(id.clone())
            {
                group.push(id);
            }
        }
        if !group.is_empty() {
            groups.push(group);
        }
    }
    groups
}

fn extract_prereq_task_ids(task: &Value) -> Vec<String> {
    let Some(reqs) = task.get("taskRequirements").and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for req in reqs {
        if let Some(statuses) = req.get("status").and_then(|s| s.as_array())
            && !statuses.is_empty()
            && !statuses.iter().any(|s| {
                s.as_str()
                    .is_some_and(|st| st.eq_ignore_ascii_case("complete"))
            })
        {
            continue;
        }
        let tid = extract_id_str(req.get("task")).or_else(|| extract_id_str(Some(req)));
        if let Some(id) = tid
            && seen.insert(id.clone())
        {
            out.push(id);
        }
    }
    out
}

fn resolve_map_ref(v: Option<&Value>, id_to_norm: &HashMap<String, String>) -> Option<String> {
    let val = v?;
    if let Some(obj) = val.as_object() {
        if let Some(norm) = obj
            .get("normalizedName")
            .and_then(|x| x.as_str())
            .and_then(normalize_api_map_id)
        {
            return Some(norm.to_string());
        }
        if let Some(id) = obj.get("id").and_then(|x| x.as_str()) {
            return id_to_norm
                .get(id)
                .cloned()
                .or_else(|| normalize_api_map_id(id).map(String::from));
        }
        return None;
    }
    let raw = val.as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    id_to_norm
        .get(raw)
        .cloned()
        .or_else(|| normalize_api_map_id(raw).map(String::from))
}

fn resolve_map_vec(v: Option<&Value>, id_to_norm: &HashMap<String, String>) -> Vec<String> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for item in arr {
        if let Some(m) = resolve_map_ref(Some(item), id_to_norm)
            && seen.insert(m.clone())
        {
            out.push(m);
        }
    }
    out
}

fn lookup_keys<'a>(dict: &'a HashMap<String, String>, keys: &[String]) -> Option<&'a str> {
    for k in keys {
        if !k.is_empty()
            && let Some(v) = dict.get(k)
        {
            let t = v.trim();
            if !t.is_empty() {
                return Some(t);
            }
        }
    }
    None
}

fn resolve_loc(
    dict_ko: &HashMap<String, String>,
    dict_en: &HashMap<String, String>,
    keys: &[String],
    fallback: &str,
) -> LocalizedName {
    let en = lookup_keys(dict_en, keys)
        .map(String::from)
        .unwrap_or_else(|| fallback.to_string());
    let ko = lookup_keys(dict_ko, keys)
        .map(String::from)
        .unwrap_or_else(|| en.clone());
    LocalizedName {
        ko,
        en,
        short_ko: String::new(),
        short_en: String::new(),
    }
}

fn normalize_faction(raw: Option<&str>) -> String {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "bear" => "BEAR".to_string(),
        "usec" => "USEC".to_string(),
        _ => "Any".to_string(),
    }
}

fn norm_match_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn parse_outline_xz(v: Option<&Value>) -> Vec<[f64; 2]> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for pt in arr {
        if let Some(o) = pt.as_object()
            && let (Some(x), Some(z)) = (
                o.get("x").and_then(|n| n.as_f64()),
                o.get("z").and_then(|n| n.as_f64()),
            )
            && x.is_finite()
            && z.is_finite()
        {
            out.push([x, z]);
        } else if let Some(a) = pt.as_array() {
            if a.len() >= 3
                && let (Some(x), Some(z)) = (a[0].as_f64(), a[2].as_f64())
                && x.is_finite()
                && z.is_finite()
            {
                out.push([x, z]);
            } else if a.len() == 2
                && let (Some(x), Some(z)) = (a[0].as_f64(), a[1].as_f64())
                && x.is_finite()
                && z.is_finite()
            {
                out.push([x, z]);
            }
        }
    }
    out
}

fn parse_zones(
    v: Option<&Value>,
    obj_maps: &[String],
    task_map: Option<&str>,
    id_to_norm: &HashMap<String, String>,
) -> Vec<QuestZoneDto> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let def_map = if obj_maps.len() == 1 {
        Some(obj_maps[0].clone())
    } else if obj_maps.is_empty() {
        task_map.map(String::from)
    } else {
        None
    };
    let mut out: Vec<QuestZoneDto> = Vec::new();
    for z in arr {
        let Some(pos) = parse_pos_xyz(z) else { continue };
        let id = z.get("id").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        let map_id = resolve_map_ref(z.get("map"), id_to_norm).or_else(|| def_map.clone());
        let outline = parse_outline_xz(z.get("outline"));
        let top = z.get("top").and_then(|x| x.as_f64()).filter(|n| n.is_finite());
        let bottom = z.get("bottom").and_then(|x| x.as_f64()).filter(|n| n.is_finite());

        if let Some(ex) = out
            .iter_mut()
            .find(|e| e.map_id == map_id && is_near_3d(e.position, pos, 0.5))
        {
            if ex.outline.is_empty() && !outline.is_empty() {
                ex.outline = outline;
            }
            if ex.top.is_none() {
                ex.top = top;
            }
            if ex.bottom.is_none() {
                ex.bottom = bottom;
            }
            continue;
        }
        out.push(QuestZoneDto {
            id,
            map_id,
            position: pos,
            outline,
            top,
            bottom,
        });
    }
    out
}

fn parse_possible_locations(
    v: Option<&Value>,
    id_to_norm: &HashMap<String, String>,
) -> Vec<QuestPossibleLocationDto> {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let (mut order, mut by_map): (Vec<String>, HashMap<String, Vec<[f64; 3]>>) =
        (Vec::new(), HashMap::new());
    for entry in arr {
        let Some(mid) = resolve_map_ref(entry.get("map"), id_to_norm) else {
            continue;
        };
        let Some(positions) = entry.get("positions").and_then(|x| x.as_array()) else {
            continue;
        };
        if !by_map.contains_key(&mid) {
            order.push(mid.clone());
        }
        let bucket = by_map.entry(mid).or_default();
        for p in positions {
            if let Some(pos) = parse_pos_xyz(p)
                && !bucket.iter().any(|e| is_near_3d(*e, pos, 0.5))
            {
                bucket.push(pos);
            }
        }
    }
    order
        .into_iter()
        .filter_map(|mid| {
            let positions = by_map.remove(&mid)?;
            (!positions.is_empty()).then_some(QuestPossibleLocationDto {
                map_id: mid,
                positions,
            })
        })
        .collect()
}

fn match_extract_positions(
    exit_raw: Option<&str>,
    exit_ko: Option<&str>,
    exit_en: Option<&str>,
    cand_maps: &[String],
    extracts_by_map: &HashMap<String, Vec<ExtractPointDto>>,
) -> Vec<QuestExtractMatchDto> {
    let mut needles = HashSet::new();
    for c in [exit_raw, exit_ko, exit_en].into_iter().flatten() {
        let nk = norm_match_key(c);
        if !nk.is_empty() {
            needles.insert(nk);
        }
    }
    if needles.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<QuestExtractMatchDto> = Vec::new();
    for mid in cand_maps {
        let Some(list) = extracts_by_map.get(mid) else { continue };
        for ex in list {
            let hit = [ex.id.as_str(), ex.raw_name.as_str(), ex.name_ko.as_str(), ex.name_en.as_str()]
                .iter()
                .any(|c| {
                    let nk = norm_match_key(c);
                    !nk.is_empty() && needles.contains(&nk)
                });
            if hit && !out.iter().any(|e| e.map_id == *mid && is_near_3d(e.pos, ex.pos, 1.0)) {
                out.push(QuestExtractMatchDto {
                    map_id: mid.clone(),
                    name_ko: ex.name_ko.clone(),
                    name_en: ex.name_en.clone(),
                    pos: ex.pos,
                });
            }
        }
    }
    out
}

fn parse_hideout(
    hideout_val: &Value,
    hideout_ko: &HashMap<String, String>,
    hideout_en: &HashMap<String, String>,
    used_items: &mut HashSet<String>,
    used_traders: &mut HashSet<String>,
) -> Vec<HideoutStationDto> {
    let root = hideout_val.get("data").unwrap_or(hideout_val);
    let mut raw_stations: Vec<(String, &Value)> = Vec::new();
    if let Some(obj) = root.as_object() {
        for (k, v) in obj {
            raw_stations.push((k.clone(), v));
        }
    } else if let Some(arr) = root.as_array() {
        for v in arr {
            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                raw_stations.push((id.to_string(), v));
            }
        }
    }

    let mut stations = Vec::new();
    for (ek, st) in raw_stations {
        let id = st
            .get("id")
            .and_then(|x| x.as_str())
            .unwrap_or(ek.as_str())
            .trim()
            .to_string();
        if id.is_empty() {
            continue;
        }
        let raw_name = st.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let norm_name = st
            .get("normalizedName")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let area_type = st.get("areaType").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
        let loc = resolve_loc(
            hideout_ko,
            hideout_en,
            &[raw_name.clone(), format!("{id} Name"), format!("{id} name")],
            if !norm_name.is_empty() { &norm_name } else { &id },
        );

        let mut levels = Vec::new();
        if let Some(raw_lvs) = st.get("levels").and_then(|x| x.as_array()) {
            for lv in raw_lvs {
                let level = lv.get("level").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                let construction_time = lv
                    .get("constructionTime")
                    .and_then(|x| x.as_i64())
                    .unwrap_or(0);
                let lid = lv
                    .get("id")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();

                let mut item_requirements = Vec::new();
                if let Some(irs) = lv.get("itemRequirements").and_then(|x| x.as_array()) {
                    for ir in irs {
                        let Some(iid) = extract_id_str(ir.get("item")) else {
                            continue;
                        };
                        let count = ir.get("count").and_then(|x| x.as_i64()).unwrap_or(1).max(1) as i32;
                        let fir = ir
                            .get("attributes")
                            .and_then(|a| a.get("foundInRaid"))
                            .and_then(|v| v.as_bool())
                            .or_else(|| ir.get("foundInRaid").and_then(|v| v.as_bool()))
                            .unwrap_or(false);
                        used_items.insert(iid.clone());
                        item_requirements.push(HideoutItemReqDto {
                            item_id: iid,
                            count,
                            found_in_raid: fir,
                        });
                    }
                }

                let mut station_requirements = Vec::new();
                if let Some(srs) = lv.get("stationLevelRequirements").and_then(|x| x.as_array()) {
                    for sr in srs {
                        if let Some(sid) = extract_id_str(sr.get("station")) {
                            let s_lv = sr.get("level").and_then(|x| x.as_i64()).unwrap_or(1) as i32;
                            station_requirements.push(HideoutStationReqDto {
                                station_id: sid,
                                level: s_lv,
                            });
                        }
                    }
                }

                let mut trader_requirements = Vec::new();
                if let Some(trs) = lv.get("traderRequirements").and_then(|x| x.as_array()) {
                    for tr in trs {
                        if let Some(tid) = extract_id_str(tr.get("trader")) {
                            used_traders.insert(tid.clone());
                            trader_requirements.push(HideoutTraderReqDto {
                                trader_id: tid,
                                value: tr
                                    .get("value")
                                    .or_else(|| tr.get("level"))
                                    .and_then(|x| x.as_i64())
                                    .unwrap_or(1) as i32,
                                compare_method: tr
                                    .get("compareMethod")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or(">=")
                                    .to_string(),
                                requirement_type: tr
                                    .get("requirementType")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("level")
                                    .to_string(),
                            });
                        }
                    }
                }

                let mut skill_requirements = Vec::new();
                if let Some(sks) = lv.get("skillRequirements").and_then(|x| x.as_array()) {
                    for sk in sks {
                        if let Some(name) = sk.get("skill").and_then(|x| x.as_str()) {
                            let s_lv = sk.get("level").and_then(|x| x.as_i64()).unwrap_or(1) as i32;
                            skill_requirements.push(HideoutSkillReqDto {
                                skill: name.to_string(),
                                level: s_lv,
                            });
                        }
                    }
                }

                levels.push(HideoutLevelDto {
                    id: lid,
                    level,
                    construction_time,
                    item_requirements,
                    station_requirements,
                    trader_requirements,
                    skill_requirements,
                });
            }
        }
        levels.sort_by_key(|l| l.level);
        stations.push(HideoutStationDto {
            id,
            name_ko: loc.ko,
            name_en: loc.en,
            normalized_name: norm_name,
            area_type,
            levels,
        });
    }
    stations.sort_by(|a, b| a.name_ko.cmp(&b.name_ko).then_with(|| a.id.cmp(&b.id)));
    stations
}

fn parse_prestige(
    data_root: &Value,
    tasks_ko: &HashMap<String, String>,
    tasks_en: &HashMap<String, String>,
    used_items: &mut HashSet<String>,
) -> Vec<PrestigeLevelDto> {
    let Some(arr) = data_root.get("prestige").and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in arr {
        let id = p.get("id").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        let prestige_level = p.get("prestigeLevel").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
        if id.is_empty() || prestige_level <= 0 {
            continue;
        }
        let raw_name = p.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let loc = resolve_loc(
            tasks_ko,
            tasks_en,
            &[raw_name.clone(), format!("{id} name"), format!("{id} Name")],
            &format!("프레스티지 {prestige_level}"),
        );

        let mut conditions = Vec::new();
        if let Some(conds) = p.get("conditions").and_then(|x| x.as_array()) {
            for (idx, c) in conds.iter().enumerate() {
                let cid = c
                    .get("id")
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| format!("{id}_c_{idx}"));
                let cond_type = c
                    .get("type")
                    .and_then(|x| x.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                let raw_desc = c.get("description").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let desc = resolve_loc(tasks_ko, tasks_en, &[raw_desc, cid.clone()], "");
                let item_ids = extract_id_vec(c.get("items"));
                for iid in &item_ids {
                    used_items.insert(iid.clone());
                }
                // skill은 level, hideoutStation은 stationLevel 우선
                let count = c
                    .get("level")
                    .or_else(|| c.get("stationLevel"))
                    .or_else(|| c.get("count"))
                    .and_then(|x| x.as_i64())
                    .unwrap_or(1);

                conditions.push(PrestigeConditionDto {
                    id: cid,
                    cond_type,
                    description_ko: desc.ko,
                    description_en: desc.en,
                    optional: c.get("optional").and_then(|x| x.as_bool()).unwrap_or(false),
                    count,
                    player_level: c.get("playerLevel").and_then(|x| x.as_i64()).map(|n| n as i32),
                    task_id: extract_id_str(c.get("task")),
                    station_id: extract_id_str(c.get("hideoutArea").or_else(|| c.get("station"))),
                    skill_name: c.get("skill").and_then(|x| x.as_str()).map(String::from),
                    item_ids,
                    found_in_raid: c.get("foundInRaid").and_then(|x| x.as_bool()).unwrap_or(false),
                });
            }
        }

        let (mut gw, mut gh, mut skill_rate, mut master_rate) = (None, None, None, None);
        if let Some(ts_arr) = p.get("transferSettings").and_then(|x| x.as_array()) {
            for ts in ts_arr {
                if let Some(w) = ts.get("gridWidth").and_then(|x| x.as_i64()) {
                    gw = Some(w as i32);
                }
                if let Some(h) = ts.get("gridHeight").and_then(|x| x.as_i64()) {
                    gh = Some(h as i32);
                }
                match ts.get("skillType").and_then(|x| x.as_str()) {
                    Some("skills") => skill_rate = ts.get("transferRate").and_then(|x| x.as_f64()),
                    Some("mastering") => master_rate = ts.get("transferRate").and_then(|x| x.as_f64()),
                    _ => {}
                }
            }
        }

        out.push(PrestigeLevelDto {
            id,
            prestige_level,
            name_ko: loc.ko,
            name_en: loc.en,
            conditions,
            transfer_grid_w: gw,
            transfer_grid_h: gh,
            skill_transfer_rate: skill_rate,
            mastering_transfer_rate: master_rate,
        });
    }
    out.sort_by_key(|x| x.prestige_level);
    out
}

fn parse_player_levels(items_val: &Value) -> Vec<i64> {
    let root = items_val.get("data").unwrap_or(items_val);
    let Some(arr) = root.get("playerLevels").and_then(|x| x.as_array()) else {
        return Vec::new();
    };
    let mut pairs: Vec<(i64, i64)> = arr
        .iter()
        .filter_map(|x| {
            let lv = x.get("level").and_then(|v| v.as_i64())?;
            let exp = x.get("exp").and_then(|v| v.as_i64())?;
            Some((lv, exp))
        })
        .collect();
    pairs.sort_by_key(|(lv, _)| *lv);

    let mut cum = 0i64;
    let mut thresholds = Vec::with_capacity(pairs.len());
    for (_, inc) in pairs {
        cum += inc;
        thresholds.push(cum);
    }
    thresholds
}

#[allow(clippy::too_many_arguments)]
pub fn build_catalog_from_values(
    game_mode: &str,
    tasks_val: &Value,
    tasks_ko: &HashMap<String, String>,
    tasks_en: &HashMap<String, String>,
    traders_ko: &HashMap<String, String>,
    traders_en: &HashMap<String, String>,
    items_ko: &HashMap<String, String>,
    items_en: &HashMap<String, String>,
    hideout_val: &Value,
    hideout_ko: &HashMap<String, String>,
    hideout_en: &HashMap<String, String>,
    maps_summary: &PveMapsSummary,
    fetched_at_utc: String,
) -> QuestCatalogDto {
    let data_root = tasks_val.get("data").unwrap_or(tasks_val);

    let mut quest_items = HashMap::new();
    if let Some(qi_c) = data_root.get("questItems") {
        let mut entries: Vec<(String, &Value)> = Vec::new();
        if let Some(o) = qi_c.as_object() {
            entries.extend(o.iter().map(|(k, v)| (k.clone(), v)));
        } else if let Some(a) = qi_c.as_array() {
            for v in a {
                if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                    entries.push((id.to_string(), v));
                }
            }
        }
        for (k, v) in entries {
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or(k.as_str()).trim();
            if id.is_empty() {
                continue;
            }
            let raw = v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let loc = resolve_loc(
                tasks_ko,
                tasks_en,
                &[raw.clone(), format!("{id} Name"), format!("{id} name")],
                if !raw.is_empty() { &raw } else { id },
            );
            quest_items.insert(id.to_string(), loc);
        }
    }

    let mut raw_tasks: Vec<(String, &Value)> = Vec::new();
    if let Some(tc) = data_root.get("tasks") {
        if let Some(o) = tc.as_object() {
            raw_tasks.extend(o.iter().map(|(k, v)| (k.clone(), v)));
        } else if let Some(a) = tc.as_array() {
            for v in a {
                if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                    raw_tasks.push((id.to_string(), v));
                }
            }
        }
    }

    let mut used_traders = HashSet::new();
    let mut used_items = HashSet::new();
    let mut collector_item_ids = Vec::new();
    let mut collector_seen = HashSet::new();
    let mut tasks = Vec::with_capacity(raw_tasks.len());

    for (ek, t) in raw_tasks {
        let task_id = t.get("id").and_then(|x| x.as_str()).unwrap_or(ek.as_str()).trim().to_string();
        if task_id.is_empty() {
            continue;
        }
        let raw_name = t.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let fallback = t
            .get("normalizedName")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(if !raw_name.is_empty() { &raw_name } else { &task_id });
        let task_name = resolve_loc(
            tasks_ko,
            tasks_en,
            &[raw_name.clone(), format!("{task_id} name"), format!("{task_id} Name")],
            fallback,
        );
        let trader_id = extract_id_str(t.get("trader")).unwrap_or_default();
        if !trader_id.is_empty() {
            used_traders.insert(trader_id.clone());
        }
        let map_id = resolve_map_ref(t.get("map"), &maps_summary.id_to_norm);
        let min_player_level = t
            .get("minPlayerLevel")
            .and_then(|x| x.as_i64())
            .unwrap_or(1)
            .clamp(0, 100) as i32;
        let is_collector =
            task_id == COLLECTOR_TASK_ID || task_name.en.eq_ignore_ascii_case("Collector");

        let mut objectives = Vec::new();
        if let Some(raw_objs) = t.get("objectives").and_then(|x| x.as_array()) {
            for (idx, obj) in raw_objs.iter().enumerate() {
                let obj_id = obj
                    .get("id")
                    .and_then(|x| x.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| format!("{task_id}_obj_{idx}"));
                let obj_type = obj.get("type").and_then(|x| x.as_str()).unwrap_or("unknown").trim().to_string();
                let raw_desc = obj.get("description").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let desc = resolve_loc(
                    tasks_ko,
                    tasks_en,
                    &[raw_desc.clone(), obj_id.clone()],
                    if !raw_desc.is_empty() { &raw_desc } else { &obj_type },
                );
                let maps = resolve_map_vec(obj.get("maps"), &maps_summary.id_to_norm);
                let zones = parse_zones(obj.get("zones"), &maps, map_id.as_deref(), &maps_summary.id_to_norm);
                let possible_locations = parse_possible_locations(obj.get("possibleLocations"), &maps_summary.id_to_norm);
                let quest_item_id = extract_id_str(obj.get("questItem"));
                let marker_item_id = extract_id_str(obj.get("markerItem"));
                let use_any_item_ids = extract_id_vec(obj.get("useAny"));
                let mut item_ids = extract_id_vec(obj.get("items"));
                if item_ids.is_empty()
                    && let Some(single) = extract_id_str(obj.get("item"))
                {
                    item_ids.push(single);
                }
                let required_keys = extract_required_keys(obj.get("requiredKeys"));
                let found_in_raid = obj.get("foundInRaid").and_then(|x| x.as_bool()).unwrap_or(false);

                if let Some(ref mid) = marker_item_id {
                    used_items.insert(mid.clone());
                }
                for id in &use_any_item_ids {
                    used_items.insert(id.clone());
                }
                for id in &item_ids {
                    used_items.insert(id.clone());
                    if is_collector
                        && matches!(obj_type.as_str(), "giveItem" | "findItem")
                        && collector_seen.insert(id.clone())
                    {
                        collector_item_ids.push(id.clone());
                    }
                }
                for g in &required_keys {
                    for id in g {
                        used_items.insert(id.clone());
                    }
                }

                let exit_raw = obj.get("exitName").and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty());
                let (exit_name_ko, exit_name_en) = if let Some(er) = exit_raw {
                    let loc = resolve_loc(tasks_ko, tasks_en, &[er.to_string()], er);
                    (Some(loc.ko), Some(loc.en))
                } else {
                    (None, None)
                };
                let cand_maps = if !maps.is_empty() {
                    maps.clone()
                } else {
                    map_id.clone().into_iter().collect()
                };
                let extract_positions = if obj_type == "extract" {
                    match_extract_positions(exit_raw, exit_name_ko.as_deref(), exit_name_en.as_deref(), &cand_maps, &maps_summary.extracts)
                } else {
                    Vec::new()
                };

                objectives.push(QuestObjectiveDto {
                    id: obj_id,
                    obj_type,
                    description_ko: desc.ko,
                    description_en: desc.en,
                    optional: obj.get("optional").and_then(|x| x.as_bool()).unwrap_or(false),
                    count: obj.get("count").and_then(|x| x.as_i64()).unwrap_or(1).max(1) as i32,
                    maps,
                    zones,
                    possible_locations,
                    target_names: extract_str_vec(obj.get("targetNames"))
                        .into_iter()
                        .map(|r| tasks_ko.get(&r).or_else(|| tasks_en.get(&r)).cloned().unwrap_or(r))
                        .collect(),
                    quest_item_id,
                    marker_item_id,
                    use_any_item_ids,
                    item_ids,
                    required_keys,
                    found_in_raid,
                    exit_name_ko,
                    exit_name_en,
                    exit_status: extract_str_vec(obj.get("exitStatus")),
                    extract_positions,
                });
            }
        }

        tasks.push(QuestTaskDto {
            id: task_id,
            name_ko: task_name.ko,
            name_en: task_name.en,
            trader_id,
            map_id,
            min_player_level,
            faction_name: normalize_faction(t.get("factionName").and_then(|x| x.as_str())),
            kappa_required: t.get("kappaRequired").and_then(|x| x.as_bool()).unwrap_or(false),
            lightkeeper_required: t.get("lightkeeperRequired").and_then(|x| x.as_bool()).unwrap_or(false),
            prereq_task_ids: extract_prereq_task_ids(t),
            objectives,
            wiki_link: t
                .get("wikiLink")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
        });
    }

    let hideout = parse_hideout(hideout_val, hideout_ko, hideout_en, &mut used_items, &mut used_traders);
    let prestige = parse_prestige(data_root, tasks_ko, tasks_en, &mut used_items);

    tasks.sort_by(|a, b| {
        a.min_player_level
            .cmp(&b.min_player_level)
            .then_with(|| a.trader_id.cmp(&b.trader_id))
            .then_with(|| a.name_ko.cmp(&b.name_ko))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut traders = HashMap::new();
    for tid in used_traders {
        let loc = resolve_loc(
            traders_ko,
            traders_en,
            &[format!("{tid} Nickname"), format!("{tid} nickname"), format!("{tid} Name"), tid.clone()],
            &tid,
        );
        traders.insert(tid, loc);
    }

    let mut items = HashMap::new();
    for iid in used_items {
        let mut loc = resolve_loc(
            items_ko,
            items_en,
            &[format!("{iid} Name"), format!("{iid} name"), iid.clone()],
            &iid,
        );
        let se = lookup_keys(items_en, &[format!("{iid} ShortName")]).unwrap_or("").to_string();
        let sk = lookup_keys(items_ko, &[format!("{iid} ShortName")]).unwrap_or(&se).to_string();
        loc.short_en = se;
        loc.short_ko = sk;
        items.insert(iid, loc);
    }

    QuestCatalogDto {
        schema_version: QUEST_CATALOG_SCHEMA_VERSION,
        game_mode: normalize_game_mode(game_mode),
        fetched_at_utc,
        traders,
        items,
        quest_items,
        extracts: maps_summary.extracts.clone(),
        tasks,
        collector_item_ids,
        hideout,
        prestige,
        player_levels: Vec::new(),
    }
}

fn catalog_cache_file(app: &AppHandle, mode: &str) -> Option<std::path::PathBuf> {
    app.path()
        .app_cache_dir()
        .ok()
        .map(|d| d.join(format!("quest_catalog_{}.json", normalize_game_mode(mode))))
}

pub fn load_cached_catalog_sync(app: &AppHandle, mode: &str) -> Option<QuestCatalogDto> {
    let text = fs::read_to_string(catalog_cache_file(app, mode)?).ok()?;
    let cat: QuestCatalogDto = serde_json::from_str(&text).ok()?;
    (cat.schema_version == QUEST_CATALOG_SCHEMA_VERSION && !cat.tasks.is_empty()).then_some(cat)
}

fn cache_is_fresh(app: &AppHandle, mode: &str) -> bool {
    let Some(path) = catalog_cache_file(app, mode) else {
        return false;
    };
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|mt| SystemTime::now().duration_since(mt).ok())
        .is_some_and(|age| age < Duration::from_secs(QUEST_CATALOG_TTL_SECS))
}

#[tauri::command]
pub async fn get_quest_catalog(
    app: AppHandle,
    path_state: State<'_, GamePathState>,
    state: State<'_, QuestCatalogState>,
    force_refresh: bool,
) -> Result<QuestCatalogDto, String> {
    let mode = current_game_mode(&path_state);
    let stale_cached = load_cached_catalog_sync(&app, &mode);

    if !force_refresh
        && cache_is_fresh(&app, &mode)
        && let Some(cached) = stale_cached.clone()
    {
        if let Ok(mut g) = state.catalog.lock() {
            *g = Some(cached.clone());
        }
        return Ok(cached);
    }

    let client = match json_api_client() {
        Ok(c) => c,
        Err(e) => return stale_cached.ok_or(e),
    };

    let base = format!("https://json.tarkov.dev/{mode}");
    let urls = [
        format!("{base}/tasks"),
        format!("{base}/tasks_ko"),
        format!("{base}/tasks_en"),
        format!("{base}/traders_ko"),
        format!("{base}/traders_en"),
        format!("{base}/items_ko"),
        format!("{base}/items_en"),
        format!("{base}/hideout"),
        format!("{base}/hideout_ko"),
        format!("{base}/hideout_en"),
    ];
    let handles: Vec<_> = urls
        .into_iter()
        .map(|u| {
            let c = client.clone();
            tauri::async_runtime::spawn(async move { fetch_json_text(&c, &u).await })
        })
        .collect();

    let items_url = format!("{base}/items");
    let c_items = client.clone();
    let h_items = tauri::async_runtime::spawn(async move {
        fetch_json_text(&c_items, &items_url).await
    });

    let app_for_maps = app.clone();
    let mode_owned = mode.clone();
    let fetched = async {
        let maps_summary = load_pve_maps_summary(&app_for_maps, force_refresh).await?;
        let mut texts = Vec::with_capacity(handles.len());
        for h in handles {
            texts.push(h.await.map_err(|e| format!("요청 태스크 오류: {e}"))??);
        }
        let parse_val = |s: &str| serde_json::from_str::<Value>(s).map_err(|e| format!("JSON 파싱 실패: {e}"));
        let mut cat = build_catalog_from_values(
            &mode_owned,
            &parse_val(&texts[0])?,
            &parse_translation_dict(&parse_val(&texts[1])?),
            &parse_translation_dict(&parse_val(&texts[2])?),
            &parse_translation_dict(&parse_val(&texts[3])?),
            &parse_translation_dict(&parse_val(&texts[4])?),
            &parse_translation_dict(&parse_val(&texts[5])?),
            &parse_translation_dict(&parse_val(&texts[6])?),
            &parse_val(&texts[7])?,
            &parse_translation_dict(&parse_val(&texts[8])?),
            &parse_translation_dict(&parse_val(&texts[9])?),
            &maps_summary,
            chrono::Utc::now().to_rfc3339(),
        );
        if cat.tasks.is_empty() {
            return Err("퀘스트 카탈로그가 비어 있습니다.".to_string());
        }
        if let Ok(Ok(items_text)) = h_items.await
            && let Ok(items_val) = serde_json::from_str::<Value>(&items_text)
        {
            cat.player_levels = parse_player_levels(&items_val);
        }
        Ok::<QuestCatalogDto, String>(cat)
    }
    .await;

    match fetched {
        Ok(cat) => {
            if let Some(path) = catalog_cache_file(&app, &mode)
                && let Ok(json) = serde_json::to_string(&cat)
            {
                let _ = write_file_atomic(&path, json.as_bytes());
            }
            if let Ok(mut g) = state.catalog.lock() {
                *g = Some(cat.clone());
            }
            Ok(cat)
        }
        Err(err) => {
            if let Some(cached) = stale_cached {
                if let Ok(mut g) = state.catalog.lock() {
                    *g = Some(cached.clone());
                }
                Ok(cached)
            } else {
                Err(err)
            }
        }
    }
}

#[tauri::command]
pub fn open_tarkov_dev_profile(
    path_state: State<'_, GamePathState>,
    account_id: String,
) -> Result<(), String> {
    let last_seg = account_id.trim().trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let digits: String = last_seg.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 4 || digits.len() > 12 {
        return Err("유효한 계정 ID(숫자) 또는 tarkov.dev URL을 입력해 주세요.".to_string());
    }
    let mode = current_game_mode(&path_state);
    let url = if mode == "regular" {
        format!("https://tarkov.dev/players/regular/{digits}")
    } else {
        format!("https://tarkov.dev/players/pve/{digits}")
    };
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("브라우저 열기 실패: {e}"))?;
    }
    Ok(())
}