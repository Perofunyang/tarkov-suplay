use crate::game_settings::AppConfig;
use crate::maps::normalize_map_code;
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use regex::Regex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, State};

#[cfg(target_os = "windows")]
use std::os::windows::fs::OpenOptionsExt;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RaidMapDetectedPayload {
    pub map_id: String,
    pub source: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BossSummaryDto {
    pub role: String,
    pub name_ko: String,
    pub status: String, // "Confirmed" | "Planned" | "NotPlanned" | "Unknown"
    pub spawn_chance: Option<i32>,
    pub zone: String,
    pub alive_count: usize,
    pub dead_count: usize,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FactionCounterDto {
    pub key: String,
    pub label: String,
    pub alive: usize,
    pub dead: usize,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BtrStatusDto {
    pub summary: String,
    pub detail: String,
    pub phase: String, // "ready" | "moving" | "stopped" | "taxi" | "patrol" | "ended"
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AiMarkerDto {
    pub id: String,
    pub category: String, // "boss" | "follower" | "pmc" | "blackdiv" | "vsrf" | "civilian" | "special" | "sniper" | "scav" | "btr"
    pub label: String,
    pub difficulty: String,
    pub alive: bool,
    pub pos: [f64; 3],
    pub time: String,
    pub zone: String,
    pub killed_by_me: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FeedEventDto {
    pub id: String,
    pub time: String,
    pub kind: String,
    pub category: String,
    pub text: String,
    pub killed_by_me: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RaidCountersDto {
    pub pmc_alive: usize,
    pub pmc_dead: usize,
    pub pmc_planned_waves: usize,
    pub pmc_easy_alive: usize,
    pub pmc_normal_alive: usize,
    pub pmc_hard_alive: usize,
    pub pmc_impossible_alive: usize,
    pub scav_alive: usize,
    pub scav_dead: usize,
    pub sniper_alive: usize,
    pub sniper_dead: usize,
    pub player_kills: usize,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RaidSnapshotDto {
    pub raid_key: String,
    pub map_id: String,
    pub pool_map_id: String,
    pub raid_ended: bool,
    pub has_ai_data: bool,
    pub diagnostic: String,
    pub bosses: Vec<BossSummaryDto>,
    pub special_groups: Vec<FactionCounterDto>,
    pub btr: Option<BtrStatusDto>,
    pub counters: RaidCountersDto,
    pub markers: Vec<AiMarkerDto>,
    pub feed: Vec<FeedEventDto>,
}

pub struct RaidTrackerState {
    pub latest_snapshot: Arc<Mutex<Option<RaidSnapshotDto>>>,
    pub rescan_requested: Arc<Mutex<bool>>,
}

#[derive(Clone)]
struct Evidence {
    file: String,
    line: u64,
}

#[derive(Clone)]
enum EventKind {
    Match,
    Map,
    Start,
    End,
    GameTime,
    RaidTimer,
    LocalPlayer,
    Hit,
    Plan,
    Active,
    Dispose,
    Died,
    Zone,
    PmcProfileTaken,
    PmcDifficultySpawn,
    BtrReady,
    BtrTaxi,
}

#[derive(Clone)]
struct LogEvent {
    time: NaiveDateTime,
    kind: EventKind,
    value: String,
    extra: String,
    id: String,
    bot_id: String,
    spawn_chance: Option<i32>,
    evidence: Evidence,
    key: String,
}

#[derive(Clone)]
struct AiInstance {
    profile: String,
    bot_id: String,
    role: String,
    category: &'static str,
    pmc_difficulty: String,
    spawn_pos: Option<[f64; 3]>,
    death_pos: Option<[f64; 3]>,
    zone: String,
    spawned_at: NaiveDateTime,
    died_at: Option<NaiveDateTime>,
    killed_by_me: bool,
}

#[derive(Default)]
struct BossTracker {
    role: String,
    status: String,
    at: Option<NaiveDateTime>,
    spawn_chance: Option<i32>,
    zone: String,
    instances: Vec<AiInstance>,
}

#[derive(Default)]
struct PmcTracker {
    planned_waves: usize,
    instances: Vec<AiInstance>,
}

struct RaidState {
    key: String,
    map_id: String,
    scene_map_id: String,
    pool_map_id: String,
    raid_id: String,
    boundary: NaiveDateTime,
    has_ai_data: bool,
    ended: bool,
    game_date_time: Option<NaiveDateTime>,
    game_time_factor: f64,
    raid_duration_secs: Option<f64>,
    player_kills: usize,
    bosses: HashMap<String, BossTracker>,
    followers: HashMap<String, Vec<AiInstance>>,
    pmcs: HashMap<String, PmcTracker>,
    special_ais: HashMap<String, Vec<AiInstance>>,
    scavs: Vec<AiInstance>,
    snipers: Vec<AiInstance>,
    infected_screamer: Vec<AiInstance>,
    infected_tagilla: BossTracker,
    btr: Vec<AiInstance>,
    btr_ready_at: Vec<NaiveDateTime>,
    btr_taxi_at: Vec<NaiveDateTime>,
}

impl RaidState {
    fn new(key: String, boundary: NaiveDateTime) -> Self {
        Self {
            key,
            map_id: String::new(),
            scene_map_id: String::new(),
            pool_map_id: String::new(),
            raid_id: String::new(),
            boundary,
            has_ai_data: false,
            ended: false,
            game_date_time: None,
            game_time_factor: 7.0,
            raid_duration_secs: None,
            player_kills: 0,
            bosses: HashMap::new(),
            followers: HashMap::new(),
            pmcs: HashMap::new(),
            special_ais: HashMap::new(),
            scavs: Vec::new(),
            snipers: Vec::new(),
            infected_screamer: Vec::new(),
            infected_tagilla: BossTracker {
                role: "infectedTagilla".to_string(),
                status: "Unknown".to_string(),
                ..Default::default()
            },
            btr: Vec::new(),
            btr_ready_at: Vec::new(),
            btr_taxi_at: Vec::new(),
        }
    }

    fn all_instances_mut(&mut self) -> Vec<&mut AiInstance> {
        let mut out = Vec::new();
        for b in self.bosses.values_mut() {
            out.extend(b.instances.iter_mut());
        }
        for list in self.followers.values_mut() {
            out.extend(list.iter_mut());
        }
        for p in self.pmcs.values_mut() {
            out.extend(p.instances.iter_mut());
        }
        for list in self.special_ais.values_mut() {
            out.extend(list.iter_mut());
        }
        out.extend(self.scavs.iter_mut());
        out.extend(self.snipers.iter_mut());
        out.extend(self.infected_screamer.iter_mut());
        out.extend(self.infected_tagilla.instances.iter_mut());
        out.extend(self.btr.iter_mut());
        out
    }

    fn all_instances(&self) -> Vec<&AiInstance> {
        let mut out = Vec::new();
        for b in self.bosses.values() {
            out.extend(b.instances.iter());
        }
        for list in self.followers.values() {
            out.extend(list.iter());
        }
        for p in self.pmcs.values() {
            out.extend(p.instances.iter());
        }
        for list in self.special_ais.values() {
            out.extend(list.iter());
        }
        out.extend(self.scavs.iter());
        out.extend(self.snipers.iter());
        out.extend(self.infected_screamer.iter());
        out.extend(self.infected_tagilla.instances.iter());
        out.extend(self.btr.iter());
        out
    }
}

fn korean_role_name(role: &str) -> String {
    match role.to_ascii_lowercase().as_str() {
        "bosskilla" => "킬라".to_string(),
        "bosskillaagro" => "킬라 (미궁)".to_string(),
        "bosstagilla" => "타길라".to_string(),
        "bosstagillaagro" => "섀도우 오브 타길라".to_string(),
        "bossbully" => "르샬라".to_string(),
        "bossbullyblackdiv" => "블랙 디비전 (보스)".to_string(),
        "followerbullyblackdiv" => "블랙 디비전 호위".to_string(),
        "blackdivision" | "pmcbotblackdiv" | "pmcbotblackdivseason" => "블랙 디비전".to_string(),
        "bosswedge" | "bosswedgelab" => "웻지 (Wedge)".to_string(),
        "followerwedgelab" => "웻지 호위".to_string(),
        "bosskojaniy" => "쉬트르만".to_string(),
        "bossgluhar" => "글루하".to_string(),
        "bosssanitar" => "새니타".to_string(),
        "bossknight" => "나이트".to_string(),
        "followerbigpipe" => "빅 파이프".to_string(),
        "followerbirdeye" => "버드아이".to_string(),
        "bosszryachiy" => "즈랴치".to_string(),
        "ravangezryachiyevent" => "광폭 즈랴치".to_string(),
        "peacefullzryachiyevent" => "평화 즈랴치".to_string(),
        "bossboar" => "카반".to_string(),
        "bosskolontay" => "콜론타이".to_string(),
        "bosspartisan" => "파르티잔".to_string(),
        "sectantpriest" => "컬티스트 사제".to_string(),
        "bossscourgeeventlab" => "스커지".to_string(),
        "infectedtagilla" => "감염된 타길라".to_string(),
        "infectedscreamer" => "감염자".to_string(),
        "crazyassaultevent" => "광폭 스캐브".to_string(),
        "arenafighter" => "아레나 파이터".to_string(),
        "civilian" => "민간인".to_string(),
        "pmcbear" => "PMC (BEAR)".to_string(),
        "pmcusec" => "PMC (USEC)".to_string(),
        "exusec" | "exusecfree" => "로그".to_string(),
        "pmcbot" => "레이더".to_string(),
        "assault" | "assaultgroup" => "스캐브".to_string(),
        "marksman" => "저격 스캐브".to_string(),
        "shooterbtr" => "BTR".to_string(),
        "vsrf" | "vsrffight" => "러시아군".to_string(),
        "vsrfsniper" => "러시아군 저격수".to_string(),
        r if r.starts_with("follower") => format!("보스 부하 ({role})"),
        r if r.starts_with("sectant") => format!("컬티스트 ({role})"),
        _ => role.to_string(),
    }
}

fn korean_difficulty(diff: &str) -> &'static str {
    match diff {
        "impossible" => "임파서블",
        "hard" => "하드",
        "normal" => "노멀",
        "easy" => "이지",
        _ => "",
    }
}

fn is_pmc(role: &str) -> bool {
    role.eq_ignore_ascii_case("pmcBEAR") || role.eq_ignore_ascii_case("pmcUSEC")
}

fn is_follower(role: &str) -> bool {
    let r = role.to_ascii_lowercase();
    r == "followerbully"
        || r == "followerbullyblackdiv"
        || r == "followerwedgelab"
        || r == "followerkojaniy"
        || r.starts_with("followergluhar")
        || r == "followersanitar"
        || r == "followerzryachiy"
        || r.starts_with("followerboar")
        || r == "bossboarsniper"
        || r.starts_with("followerkolontay")
        || r == "followertagilla"
        || r == "followerscourgeeventlab"
        || r == "sectantwarrior"
        || r == "sectantoni"
        || r == "sectantpredvestnik"
        || r == "sectantprizrak"
}

fn is_boss(role: &str) -> bool {
    let r = role.to_ascii_lowercase();
    if is_follower(role) {
        return false;
    }
    matches!(
        r.as_str(),
        "bosskilla"
            | "bosskillaagro"
            | "bosstagilla"
            | "bosstagillaagro"
            | "bossbully"
            | "bossbullyblackdiv"
            | "bosswedge"
            | "bosswedgelab"
            | "bosskojaniy"
            | "bossgluhar"
            | "bosssanitar"
            | "bossknight"
            | "followerbigpipe"
            | "followerbirdeye"
            | "bosszryachiy"
            | "bossboar"
            | "bosskolontay"
            | "bosspartisan"
            | "sectantpriest"
            | "bossscourgeeventlab"
    ) || r.starts_with("boss")
}

fn is_special_ai(role: &str) -> bool {
    let r = role.to_ascii_lowercase();
    r == "exusec"
        || r == "exusecfree"
        || r == "pmcbot"
        || r == "blackdivision"
        || r == "pmcbotblackdiv"
        || r == "pmcbotblackdivseason"
        || r == "vsrf"
        || r == "vsrfsniper"
        || r == "vsrffight"
        || r == "civilian"
        || r == "arenafighter"
        || (r.contains("blackdiv") && !is_boss(role) && !is_follower(role))
}

fn special_category_and_group(role: &str) -> (&'static str, String, String) {
    let r = role.to_ascii_lowercase();
    if r == "blackdivision" || r.contains("blackdiv") {
        ("blackdiv", "blackdiv".to_string(), "블랙 디비전".to_string())
    } else if r == "vsrf" || r == "vsrfsniper" || r == "vsrffight" {
        ("vsrf", "vsrf".to_string(), "러시아군".to_string())
    } else if r == "civilian" {
        ("civilian", "civilian".to_string(), "민간인".to_string())
    } else if r == "exusec" || r == "exusecfree" {
        ("special", "rogue".to_string(), "로그".to_string())
    } else if r == "pmcbot" {
        ("special", "raider".to_string(), "레이더".to_string())
    } else {
        ("special", r, korean_role_name(role))
    }
}

fn canonical_special_role(role: &str) -> String {
    if role.eq_ignore_ascii_case("exUsecFree") {
        "exUsec".to_string()
    } else {
        role.to_string()
    }
}

fn parse_vec3(raw: &str) -> Option<[f64; 3]> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != 3 {
        return None;
    }
    let x = parts[0].trim().parse::<f64>().ok()?;
    let y = parts[1].trim().parse::<f64>().ok()?;
    let z = parts[2].trim().parse::<f64>().ok()?;
    if x.is_finite() && y.is_finite() && z.is_finite() {
        Some([x, y, z])
    } else {
        None
    }
}

fn parse_line_timestamp(line: &str) -> Option<NaiveDateTime> {
    let prefix = line.get(..23)?;
    NaiveDateTime::parse_from_str(prefix, "%Y-%m-%d %H:%M:%S%.3f").ok()
}

fn session_time(dir: &Path, re: &Regex) -> Option<NaiveDateTime> {
    let name = dir.file_name()?.to_str()?;
    let cap = re.captures(name)?;
    let y: i32 = cap[1].parse().ok()?;
    let m: u32 = cap[2].parse().ok()?;
    let d: u32 = cap[3].parse().ok()?;
    let hh: u32 = cap[4].parse().ok()?;
    let mm: u32 = cap[5].parse().ok()?;
    let ss: u32 = cap[6].parse().ok()?;
    let date = NaiveDate::from_ymd_opt(y, m, d)?;
    let time = NaiveTime::from_hms_opt(hh, mm, ss)?;
    Some(NaiveDateTime::new(date, time))
}

fn open_shared_read(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    opts.share_mode(0x0000_0001 | 0x0000_0002 | 0x0000_0004);
    opts.open(path)
}

struct Matchers {
    session_re: Regex,
    log_file_re: Regex,
    game_time_re: Regex,
    raid_timer_re: Regex,
    map_locations_re: Regex,
    scene_re: Regex,
    rcid_re: Regex,
    net_loc_re: Regex,
    pmc_taken_re: Regex,
    pmc_diff_spawn_re: Regex,
    plan_re: Regex,
    role_re: Regex,
    pos_re: Regex,
    profile_re: Regex,
    id_re: Regex,
    local_player_re: Regex,
    hit_re: Regex,
    dispose_re: Regex,
    died_re: Regex,
    group_boss_re: Regex,
    add_enemy_re: Regex,
}

impl Matchers {
    fn new() -> Self {
        Self {
            session_re: Regex::new(r"^log_(\d{4})\.(\d{2})\.(\d{2})_(\d{1,2})-(\d{2})-(\d{2})_").unwrap(),
            log_file_re: Regex::new(r"(?i)(?:^|[ _])(application|aiData|backend|output)(?:_\d+)?\.log$").unwrap(),
            game_time_re: Regex::new(r"RealDateTime:\d{2}/\d{2}/\d{4} \d{2}:\d{2}:\d{2}\s+GameDateTime:(\d{2}/\d{2}/\d{4} \d{2}:\d{2}:\d{2})\s+factor:([0-9.]+)").unwrap(),
            raid_timer_re: Regex::new(r"GameTimer utcNow:\d{2}/\d{2}/\d{4} \d{2}:\d{2}:\d{2} start:(\d{2}/\d{2}/\d{4} \d{2}:\d{2}:\d{2}) escape:(\d{2}/\d{2}/\d{4} \d{2}:\d{2}:\d{2})").unwrap(),
            map_locations_re: Regex::new(r"RaidId:([^,]+),.*Locations:([^\r\n]+)").unwrap(),
            scene_re: Regex::new(r"(?i)scene preset path:maps/([a-z0-9_]+?)(?:_preset)?\.bundle").unwrap(),
            rcid_re: Regex::new(r"(?i)rcid:([a-z0-9_]+)\.ScenesPreset\.asset").unwrap(),
            net_loc_re: Regex::new(r"(?i)TRACE-NetworkGameCreate[^\r\n]*?\bLocation:\s*([a-z0-9_]+)").unwrap(),
            pmc_taken_re: Regex::new(r"\bdataId:(\d+):\s+profileId:(\w+)\b").unwrap(),
            pmc_diff_spawn_re: Regex::new(r"(?i)\bType:(pmcBEAR|pmcUSEC)\s+BotDifficulty:(\w+)\s+id:\d+\s+spawnPoints:[1-9]\d*\s+id:(\d+)\b").unwrap(),
            plan_re: Regex::new(r"Init Boss wave:(\w+) ShallSpawn:(True|False)\b(?: BossChance:(\d+))?").unwrap(),
            role_re: Regex::new(r"\brole:(\w+)\b").unwrap(),
            pos_re: Regex::new(r"\bpos:\(([^)]+)\)").unwrap(),
            profile_re: Regex::new(r"\bprofileId:(\w+)").unwrap(),
            id_re: Regex::new(r"\bid:(\w+)").unwrap(),
            local_player_re: Regex::new(r"\bPlayer id:(\d+)\s+isAI:False\b.*?\bname:(.*?)\s+Standing:").unwrap(),
            hit_re: Regex::new(r"\bbotId:(\d+)\b.*?\sfrom:(.+?)\s*$").unwrap(),
            dispose_re: Regex::new(r"\bbot dispose:(\d+)\b").unwrap(),
            died_re: Regex::new(r"\bBotDied pos:\(([^)]+)\)").unwrap(),
            group_boss_re: Regex::new(r"\bgroupName:(\S+)\s+\[Boss\]\s+botBoss\.Id:(\d+)\s+bossType:(\w+)\b").unwrap(),
            add_enemy_re: Regex::new(r"groupId:(Zone\w+)\s+\[Boss\]\s+_defWildSpawnType:(\w+)\s+cause:initial\s").unwrap(),
        }
    }

    fn parse_line(
        &self,
        line: &str,
        file: &str,
        line_num: u64,
        time_only: bool,
        inherited_time: Option<NaiveDateTime>,
    ) -> Option<LogEvent> {
        let btr_ready = line.contains("Audio.Vehicles.BTR.BtrSoundController:OnReadyToDeparture(BtrReadyToDepartureEvent)");
        let btr_taxi = line.contains("Service PlayerTaxi has already been purchased!");

        let time = match parse_line_timestamp(line) {
            Some(t) => t,
            None => {
                if btr_ready {
                    inherited_time?
                } else {
                    return None;
                }
            }
        };

        let mut kind: Option<EventKind> = None;
        let mut value = String::new();
        let mut extra = String::new();
        let mut id = String::new();
        let mut bot_id = String::new();
        let mut spawn_chance: Option<i32> = None;

        if btr_ready {
            kind = Some(EventKind::BtrReady);
        } else if btr_taxi {
            kind = Some(EventKind::BtrTaxi);
        } else if line.contains("GameDateTime:") {
            if let Some(cap) = self.game_time_re.captures(line) {
                kind = Some(EventKind::GameTime);
                value = cap[1].to_string();
                extra = cap[2].to_string();
            }
        } else if line.contains("GameTimer utcNow:") {
            if let Some(cap) = self.raid_timer_re.captures(line)
                && let (Ok(t1), Ok(t2)) = (
                    NaiveDateTime::parse_from_str(&cap[1], "%m/%d/%Y %H:%M:%S"),
                    NaiveDateTime::parse_from_str(&cap[2], "%m/%d/%Y %H:%M:%S"),
                )
            {
                kind = Some(EventKind::RaidTimer);
                let secs = ((t2 - t1).num_milliseconds() as f64 / 1000.0).max(0.0);
                value = format!("{secs:.3}");
            }
        } else if time_only {
            return None;
        } else if line.contains("|application|MatchingCompleted:") {
            kind = Some(EventKind::Match);
        } else if line.contains("|application|") && line.contains("Locations:") {
            if let Some(cap) = self.map_locations_re.captures(line) {
                let loc = cap[2]
                    .rsplit("->")
                    .map(|x| x.trim().trim_end_matches(','))
                    .find(|x| !x.is_empty())
                    .unwrap_or("");
                if let Some(norm) = normalize_map_code(loc) {
                    kind = Some(EventKind::Map);
                    extra = cap[1].trim().to_string();
                    value = format!("{norm}|{loc}");
                    id = if line.contains("Count:0,") {
                        "count0".to_string()
                    } else {
                        "transit".to_string()
                    };
                }
            }
        } else if line.contains("scene preset path:") || line.contains("TRACE-NetworkGameCreate") {
            let detected = self
                .scene_re
                .captures(line)
                .and_then(|c| normalize_map_code(&c[1]).map(|m| (m, c[1].to_string())))
                .or_else(|| {
                    self.rcid_re
                        .captures(line)
                        .and_then(|c| normalize_map_code(&c[1]).map(|m| (m, c[1].to_string())))
                })
                .or_else(|| {
                    self.net_loc_re
                        .captures(line)
                        .and_then(|c| normalize_map_code(&c[1]).map(|m| (m, c[1].to_string())))
                });
            if let Some((norm, raw)) = detected {
                kind = Some(EventKind::Map);
                value = format!("{norm}|{raw}");
                extra = "scene".to_string();
            }
        } else if line.contains("|application|GameStarted:") {
            kind = Some(EventKind::Start);
        } else if line.contains("|backend|")
            && line.contains("---> Request")
            && line.contains("client/match/local/end")
        {
            kind = Some(EventKind::End);
        } else if line.contains("|aiData|Profile for bot typeA taken") {
            if let Some(cap) = self.pmc_taken_re.captures(line) {
                kind = Some(EventKind::PmcProfileTaken);
                value = cap[1].to_string();
                id = cap[2].to_string();
            }
        } else if line.contains("|aiData|Activate bots:") {
            if let Some(cap) = self.pmc_diff_spawn_re.captures(line) {
                kind = Some(EventKind::PmcDifficultySpawn);
                value = cap[1].to_string();
                extra = cap[2].to_string();
                id = cap[3].to_string();
            }
        } else if line.contains("|aiData|") && line.contains("Init Boss wave:") {
            if let Some(cap) = self.plan_re.captures(line) {
                kind = Some(EventKind::Plan);
                value = cap[1].to_string();
                extra = cap[2].to_string();
                spawn_chance = cap.get(3).and_then(|m| m.as_str().parse::<i32>().ok());
            }
        } else if line.contains("|aiData|") && line.contains("Bot activate") {
            if let Some(cap) = self.role_re.captures(line) {
                kind = Some(EventKind::Active);
                value = cap[1].to_string();
                extra = self
                    .pos_re
                    .captures(line)
                    .map(|c| c[1].to_string())
                    .unwrap_or_default();
                let bot = self
                    .id_re
                    .captures(line)
                    .map(|c| c[1].to_string())
                    .unwrap_or_default();
                let prof = self.profile_re.captures(line).map(|c| c[1].to_string());
                id = prof.unwrap_or_else(|| bot.clone());
                bot_id = bot;
            }
        } else if line.contains("|aiData|AIDATA create") {
            if let Some(cap) = self.local_player_re.captures(line) {
                kind = Some(EventKind::LocalPlayer);
                id = cap[1].to_string();
                value = cap[2].trim().to_string();
            }
        } else if line.contains("|aiData|bot get hit from enemy.") {
            if let Some(cap) = self.hit_re.captures(line) {
                kind = Some(EventKind::Hit);
                bot_id = cap[1].to_string();
                value = cap[2].trim().to_string();
            }
        } else if line.contains("|aiData|") && line.contains("bot dispose:") {
            if let Some(cap) = self.dispose_re.captures(line) {
                kind = Some(EventKind::Dispose);
                bot_id = cap[1].to_string();
            }
        } else if line.contains("|aiData|") && line.contains("BotDied pos:(") {
            if let Some(cap) = self.died_re.captures(line) {
                kind = Some(EventKind::Died);
                extra = cap[1].to_string();
            }
        } else if line.contains("|aiData|Group set boss.") {
            if let Some(cap) = self.group_boss_re.captures(line) {
                kind = Some(EventKind::Zone);
                extra = cap[1].to_string();
                bot_id = cap[2].to_string();
                value = cap[3].to_string();
            }
        } else if line.contains("|aiData|Add enemy")
            && let Some(cap) = self.add_enemy_re.captures(line)
        {
            kind = Some(EventKind::Zone);
            extra = cap[1].to_string();
            value = cap[2].to_string();
        }

        let k = kind?;
        let kind_tag = match k {
            EventKind::Match => "Match",
            EventKind::Map => "Map",
            EventKind::Start => "Start",
            EventKind::End => "End",
            EventKind::GameTime => "GameTime",
            EventKind::RaidTimer => "RaidTimer",
            EventKind::LocalPlayer => "LocalPlayer",
            EventKind::Hit => "Hit",
            EventKind::Plan => "Plan",
            EventKind::Active => "Active",
            EventKind::Dispose => "Dispose",
            EventKind::Died => "Died",
            EventKind::Zone => "Zone",
            EventKind::PmcProfileTaken => "PmcProfileTaken",
            EventKind::PmcDifficultySpawn => "PmcDifficultySpawn",
            EventKind::BtrReady => "BtrReady",
            EventKind::BtrTaxi => "BtrTaxi",
        };

        let mut key = format!("{time}|{kind_tag}|{value}|{extra}|{id}|{bot_id}|{spawn_chance:?}");
        if matches!(
            k,
            EventKind::Dispose
                | EventKind::Died
                | EventKind::PmcProfileTaken
                | EventKind::PmcDifficultySpawn
                | EventKind::BtrReady
                | EventKind::BtrTaxi
        ) || (matches!(k, EventKind::Plan) && is_pmc(&value))
        {
            key.push_str(&format!("|{file}|{line_num}"));
        }

        Some(LogEvent {
            time,
            kind: k,
            value,
            extra,
            id,
            bot_id,
            spawn_chance,
            evidence: Evidence {
                file: file.to_string(),
                line: line_num,
            },
            key,
        })
    }
}

fn cultist_window_overlaps(game_time: NaiveDateTime, factor: f64, duration_secs: Option<f64>) -> bool {
    let h = game_time.time().hour();
    if !(7..22).contains(&h) {
        return true;
    }
    let Some(dur) = duration_secs else {
        return false;
    };
    if factor <= 0.0 {
        return false;
    }
    let game_secs_remaining = dur * factor;
    let secs_since_midnight =
        (h * 3600 + game_time.time().minute() * 60 + game_time.time().second()) as f64;
    let secs_until_22 = (22.0 * 3600.0) - secs_since_midnight;
    game_secs_remaining >= secs_until_22
}

struct FileCursor {
    offset: u64,
    line_num: u64,
    created: SystemTime,
    last_ts: Option<NaiveDateTime>,
    tail: Vec<u8>,
}

struct ReaderSession {
    session_dir: String,
    cursors: HashMap<String, FileCursor>,
    events: Vec<LogEvent>,
    seen_keys: HashSet<String>,
}

impl ReaderSession {
    fn new() -> Self {
        Self {
            session_dir: String::new(),
            cursors: HashMap::new(),
            events: Vec::new(),
            seen_keys: HashSet::new(),
        }
    }

    fn reset(&mut self) {
        self.cursors.clear();
        self.events.clear();
        self.seen_keys.clear();
    }
}

fn rebuild_raids(events: &[LogEvent], session_dir: &str) -> Vec<RaidState> {
    let mut ordered: Vec<&LogEvent> = events.iter().collect();
    ordered.sort_by(|a, b| {
        let ord_a = match a.kind {
            EventKind::Match => 0,
            EventKind::Map => 1,
            _ => 2,
        };
        let ord_b = match b.kind {
            EventKind::Match => 0,
            EventKind::Map => 1,
            _ => 2,
        };
        a.time
            .cmp(&b.time)
            .then_with(|| ord_a.cmp(&ord_b))
            .then_with(|| a.evidence.file.cmp(&b.evidence.file))
            .then_with(|| a.evidence.line.cmp(&b.evidence.line))
    });

    let mut raids: Vec<RaidState> = Vec::new();
    let mut pending_deaths: HashMap<String, &LogEvent> = HashMap::new();
    let mut active_profiles: HashMap<String, String> = HashMap::new();
    let mut last_hit_by_bot: HashMap<String, String> = HashMap::new();
    let mut difficulty_profiles: HashMap<(String, String), &LogEvent> = HashMap::new();
    let mut profile_difficulties: HashMap<String, (String, String)> = HashMap::new();
    let mut local_player = String::new();

    for ev in &ordered {
        if matches!(ev.kind, EventKind::Match) {
            if let Some(cur) = raids.last_mut() {
                cur.ended = true;
            }
            pending_deaths.clear();
            active_profiles.clear();
            last_hit_by_bot.clear();
            difficulty_profiles.clear();
            profile_difficulties.clear();
            local_player.clear();
            raids.push(RaidState::new(format!("{session_dir}|{}", ev.time), ev.time));
            continue;
        }

        if raids.is_empty() {
            raids.push(RaidState::new(format!("{session_dir}|{}", ev.time), ev.time));
        }

        let cur = raids.last_mut().unwrap();

        match ev.kind {
            EventKind::PmcProfileTaken => {
                if !cur.ended {
                    cur.has_ai_data = true;
                    difficulty_profiles.insert((ev.evidence.file.clone(), ev.value.clone()), ev);
                }
            }
            EventKind::PmcDifficultySpawn => {
                if !cur.ended {
                    cur.has_ai_data = true;
                    if let Some(prof) =
                        difficulty_profiles.remove(&(ev.evidence.file.clone(), ev.id.clone()))
                    {
                        let dt = (ev.time - prof.time).num_milliseconds();
                        if (0..=2000).contains(&dt)
                            && ev.evidence.line > prof.evidence.line
                            && ev.evidence.line - prof.evidence.line <= 64
                        {
                            let assoc = (ev.value.clone(), ev.extra.to_ascii_lowercase());
                            if let Some(prev) = profile_difficulties.get(&prof.id) {
                                if !prev.0.eq_ignore_ascii_case(&assoc.0) || prev.1 != assoc.1 {
                                    profile_difficulties
                                        .insert(prof.id.clone(), (String::new(), String::new()));
                                    for pmc in cur.pmcs.values_mut() {
                                        for inst in &mut pmc.instances {
                                            if inst.profile.eq_ignore_ascii_case(&prof.id) {
                                                inst.pmc_difficulty.clear();
                                            }
                                        }
                                    }
                                }
                            } else {
                                profile_difficulties.insert(prof.id.clone(), assoc);
                            }
                        }
                    }
                }
            }
            EventKind::GameTime => {
                if !cur.ended
                    && cur.game_date_time.is_none()
                    && let Ok(gt) = NaiveDateTime::parse_from_str(&ev.value, "%m/%d/%Y %H:%M:%S")
                {
                    cur.game_date_time = Some(gt);
                    if let Ok(factor) = ev.extra.parse::<f64>()
                        && factor > 0.0
                    {
                        cur.game_time_factor = factor;
                    }
                }
            }
            EventKind::RaidTimer => {
                if !cur.ended
                    && cur.raid_duration_secs.is_none()
                    && let Ok(secs) = ev.value.parse::<f64>()
                {
                    cur.raid_duration_secs = Some(secs);
                }
            }
            EventKind::Map => {
                let mut parts = ev.value.splitn(2, '|');
                let norm_map = parts.next().unwrap_or("").to_string();

                let is_scene = ev.extra == "scene";
                let is_count0 = ev.id == "count0";

                let raid_changed = !is_scene
                    && !cur.raid_id.is_empty()
                    && !cur.raid_id.eq_ignore_ascii_case(&ev.extra);

                let map_changed = if is_scene {
                    !cur.scene_map_id.is_empty()
                        && !norm_map.is_empty()
                        && !cur.scene_map_id.eq_ignore_ascii_case(&norm_map)
                } else if is_count0 {
                    false
                } else {
                    !cur.pool_map_id.is_empty()
                        && !norm_map.is_empty()
                        && !cur.pool_map_id.eq_ignore_ascii_case(&norm_map)
                };

                if raid_changed || map_changed {
                    cur.ended = true;
                    pending_deaths.clear();
                    active_profiles.clear();
                    last_hit_by_bot.clear();
                    difficulty_profiles.clear();
                    profile_difficulties.clear();
                    local_player.clear();
                    let new_key = format!("{session_dir}|{}|{norm_map}|{}", ev.extra, ev.time);
                    raids.push(RaidState::new(new_key, ev.time));
                }

                let active_cur = raids.last_mut().unwrap();
                if is_scene {
                    active_cur.scene_map_id = norm_map.clone();
                    active_cur.map_id = norm_map;
                } else {
                    active_cur.pool_map_id = norm_map.clone();
                    if active_cur.scene_map_id.is_empty() {
                        active_cur.map_id = norm_map;
                    }
                    active_cur.raid_id = ev.extra.clone();
                }
            }
            EventKind::End => {
                cur.ended = true;
                pending_deaths.clear();
                active_profiles.clear();
                last_hit_by_bot.clear();
                local_player.clear();
            }
            EventKind::BtrReady => {
                if !cur.ended && cur.btr_ready_at.last().is_none_or(|t| *t != ev.time) {
                    cur.btr_ready_at.push(ev.time);
                }
            }
            EventKind::BtrTaxi => {
                if !cur.ended && cur.btr_taxi_at.last().is_none_or(|t| *t != ev.time) {
                    cur.btr_taxi_at.push(ev.time);
                }
            }
            EventKind::LocalPlayer => {
                if !cur.ended && (ev.id == "1" || local_player.is_empty()) {
                    local_player = ev.value.clone();
                }
            }
            EventKind::Hit => {
                if !cur.ended && !ev.bot_id.is_empty() {
                    last_hit_by_bot.insert(ev.bot_id.clone(), ev.value.clone());
                }
            }
            EventKind::Dispose => {
                if !cur.ended {
                    cur.has_ai_data = true;
                    pending_deaths.insert(ev.evidence.file.clone(), ev);
                }
            }
            EventKind::Died => {
                if !cur.ended {
                    cur.has_ai_data = true;
                    if let Some(disposal) = pending_deaths.remove(&ev.evidence.file) {
                        let dt = (ev.time - disposal.time).num_milliseconds();
                        if (0..=1000).contains(&dt)
                            && ev.evidence.line > disposal.evidence.line
                            && ev.evidence.line - disposal.evidence.line <= 64
                        {
                            let is_my_kill = !local_player.is_empty()
                                && last_hit_by_bot
                                    .get(&disposal.bot_id)
                                    .is_some_and(|attacker| attacker.eq_ignore_ascii_case(&local_player));

                            if is_my_kill {
                                cur.player_kills += 1;
                            }
                            last_hit_by_bot.remove(&disposal.bot_id);

                            let expected_profile =
                                active_profiles.get(&disposal.bot_id).cloned().unwrap_or_default();
                            let death_pos = parse_vec3(&ev.extra);

                            let mut candidates = cur
                                .all_instances_mut()
                                .into_iter()
                                .filter(|inst| {
                                    inst.bot_id == disposal.bot_id
                                        && inst.spawned_at <= disposal.time
                                        && inst.profile == expected_profile
                                })
                                .collect::<Vec<_>>();
                            candidates.sort_by_key(|a| std::cmp::Reverse(a.spawned_at));

                            if let Some(inst) = candidates.into_iter().next()
                                && inst.died_at.is_none()
                            {
                                inst.died_at = Some(ev.time);
                                inst.death_pos = death_pos;
                                inst.killed_by_me = is_my_kill;
                            }
                        }
                    }
                }
            }
            EventKind::Plan => {
                if cur.ended {
                    continue;
                }
                cur.has_ai_data = true;
                let planned = ev.extra == "True";
                if is_pmc(&ev.value) {
                    let entry = cur.pmcs.entry(ev.value.clone()).or_default();
                    if planned {
                        entry.planned_waves += 1;
                    }
                } else if ev.value.eq_ignore_ascii_case("infectedTagilla") {
                    cur.infected_tagilla.spawn_chance = ev.spawn_chance;
                    if cur.infected_tagilla.status != "Confirmed" {
                        cur.infected_tagilla.status =
                            if planned { "Planned" } else { "NotPlanned" }.to_string();
                        cur.infected_tagilla.at = Some(ev.time);
                    }
                } else if is_boss(&ev.value) {
                    let roles: Vec<&str> = if ev.value.eq_ignore_ascii_case("bossKnight") {
                        vec!["bossKnight", "followerBigPipe", "followerBirdEye"]
                    } else {
                        vec![ev.value.as_str()]
                    };
                    for role in roles {
                        let tracker = cur.bosses.entry(role.to_string()).or_insert_with(|| BossTracker {
                            role: role.to_string(),
                            status: "Unknown".to_string(),
                            ..Default::default()
                        });
                        if tracker.status != "Confirmed" {
                            tracker.status =
                                if planned { "Planned" } else { "NotPlanned" }.to_string();
                            tracker.at = Some(ev.time);
                            tracker.spawn_chance = ev.spawn_chance;
                        }
                    }
                }
            }
            EventKind::Active => {
                if cur.ended {
                    continue;
                }
                cur.has_ai_data = true;
                let instance_profile = if ev.id.is_empty() {
                    ev.time.to_string()
                } else {
                    ev.id.clone()
                };
                if !ev.bot_id.is_empty() {
                    active_profiles.insert(ev.bot_id.clone(), instance_profile.clone());
                    last_hit_by_bot.remove(&ev.bot_id);
                }

                let spawn_pos = parse_vec3(&ev.extra);

                if is_pmc(&ev.value) {
                    let entry = cur.pmcs.entry(ev.value.clone()).or_default();
                    if !entry.instances.iter().any(|i| i.profile == instance_profile) {
                        let diff = profile_difficulties
                            .get(&instance_profile)
                            .and_then(|(r, d)| {
                                if r.eq_ignore_ascii_case(&ev.value)
                                    && matches!(
                                        d.as_str(),
                                        "easy" | "normal" | "hard" | "impossible"
                                    )
                                {
                                    Some(d.clone())
                                } else {
                                    None
                                }
                            })
                            .unwrap_or_default();

                        entry.instances.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: ev.value.clone(),
                            category: "pmc",
                            pmc_difficulty: diff,
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else if ev.value.eq_ignore_ascii_case("assault")
                    || ev.value.eq_ignore_ascii_case("assaultGroup")
                {
                    if !cur.scavs.iter().any(|i| i.profile == instance_profile) {
                        cur.scavs.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: "assault".to_string(),
                            category: "scav",
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else if ev.value.eq_ignore_ascii_case("marksman") {
                    if !cur.snipers.iter().any(|i| i.profile == instance_profile) {
                        cur.snipers.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: "marksman".to_string(),
                            category: "sniper",
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else if ev.value.eq_ignore_ascii_case("infectedTagilla") {
                    cur.infected_tagilla.status = "Confirmed".to_string();
                    if cur.infected_tagilla.at.is_none() {
                        cur.infected_tagilla.at = Some(ev.time);
                    }
                    if !cur
                        .infected_tagilla
                        .instances
                        .iter()
                        .any(|i| i.profile == instance_profile)
                    {
                        cur.infected_tagilla.instances.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: "infectedTagilla".to_string(),
                            category: "boss",
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else if ev.value.eq_ignore_ascii_case("infectedScreamer") {
                    if !cur
                        .infected_screamer
                        .iter()
                        .any(|i| i.profile == instance_profile)
                    {
                        cur.infected_screamer.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: "infectedScreamer".to_string(),
                            category: "scav",
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else if ev.value.eq_ignore_ascii_case("shooterBTR") {
                    if !cur.btr.iter().any(|i| i.profile == instance_profile) {
                        cur.btr.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: "shooterBTR".to_string(),
                            category: "btr",
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else if is_special_ai(&ev.value) {
                    let s_role = canonical_special_role(&ev.value);
                    let (cat, _, _) = special_category_and_group(&s_role);
                    let list = cur.special_ais.entry(s_role.clone()).or_default();
                    if !list.iter().any(|i| i.profile == instance_profile) {
                        list.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: s_role,
                            category: cat,
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else if is_follower(&ev.value) {
                    let list = cur.followers.entry(ev.value.clone()).or_default();
                    if !list.iter().any(|i| i.profile == instance_profile) {
                        list.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: ev.value.clone(),
                            category: "follower",
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else if is_boss(&ev.value) {
                    let tracker = cur.bosses.entry(ev.value.clone()).or_insert_with(|| BossTracker {
                        role: ev.value.clone(),
                        status: "Confirmed".to_string(),
                        ..Default::default()
                    });
                    tracker.status = "Confirmed".to_string();
                    if tracker.at.is_none() {
                        tracker.at = Some(ev.time);
                    }
                    if !tracker.instances.iter().any(|i| i.profile == instance_profile) {
                        tracker.instances.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: ev.value.clone(),
                            category: "boss",
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                } else {
                    let (cat, _, _) = special_category_and_group(&ev.value);
                    let list = cur.special_ais.entry(ev.value.clone()).or_default();
                    if !list.iter().any(|i| i.profile == instance_profile) {
                        list.push(AiInstance {
                            profile: instance_profile,
                            bot_id: ev.bot_id.clone(),
                            role: ev.value.clone(),
                            category: cat,
                            pmc_difficulty: String::new(),
                            spawn_pos,
                            death_pos: None,
                            zone: String::new(),
                            spawned_at: ev.time,
                            died_at: None,
                            killed_by_me: false,
                        });
                    }
                }
            }
            EventKind::Zone => {
                if !cur.ended {
                    cur.has_ai_data = true;
                }
            }
            EventKind::Match | EventKind::Start => {}
        }
    }

    for raid in &mut raids {
        if let Some(gt) = raid.game_date_time
            && let Some(cultist) = raid.bosses.get_mut("sectantPriest")
            && cultist.status == "Planned"
            && !cultist_window_overlaps(gt, raid.game_time_factor, raid.raid_duration_secs)
        {
            cultist.status = "NotPlanned".to_string();
        }
    }

    if !raids.is_empty() {
        let mut boss_zones: HashMap<(usize, String), HashSet<String>> = HashMap::new();
        let mut btr_zones: HashMap<usize, HashSet<String>> = HashMap::new();
        let mut r_idx = 0usize;

        for ev in &ordered {
            if ev.time < raids[0].boundary {
                continue;
            }
            while r_idx + 1 < raids.len() && ev.time >= raids[r_idx + 1].boundary {
                r_idx += 1;
            }
            if !matches!(ev.kind, EventKind::Zone) {
                continue;
            }
            let raid = &raids[r_idx];
            if ev.value.eq_ignore_ascii_case("shooterBTR") {
                if let Some(btr_inst) = raid.btr.first()
                    && !ev.bot_id.is_empty()
                    && ev.bot_id == btr_inst.bot_id
                {
                    btr_zones.entry(r_idx).or_default().insert(ev.extra.clone());
                }
                continue;
            }
            for (role_key, boss) in &raid.bosses {
                if boss.status != "Confirmed" || !ev.value.eq_ignore_ascii_case(&boss.role) {
                    continue;
                }
                let matches_bot = if !ev.bot_id.is_empty() {
                    boss.instances.iter().any(|i| i.bot_id == ev.bot_id)
                } else {
                    boss.at.is_some_and(|at| (ev.time - at).num_seconds().abs() <= 2)
                };
                if matches_bot {
                    boss_zones
                        .entry((r_idx, role_key.clone()))
                        .or_default()
                        .insert(ev.extra.clone());
                }
            }
        }

        for ((idx, role_key), zones) in boss_zones {
            if zones.len() == 1
                && let Some(boss) = raids[idx].bosses.get_mut(&role_key)
            {
                let z = zones.into_iter().next().unwrap();
                boss.zone = z.clone();
                for inst in &mut boss.instances {
                    inst.zone = z.clone();
                }
            }
        }

        for (idx, zones) in btr_zones {
            if zones.len() == 1
                && let Some(btr_inst) = raids[idx].btr.first_mut()
            {
                btr_inst.zone = zones.into_iter().next().unwrap();
            }
        }
    }

    raids
}

fn woods_stop_ko(id: &str) -> &'static str {
    match id {
        "checkpoint" => "검문소",
        "sawmill" => "제재소",
        "junction" => "교차로",
        "scavBunker" => "스캐브 벙커",
        "sunkenVillage" => "침수 마을",
        "oldSawmill" => "구 제재소",
        "trainDepot" => "기차 차량기지",
        "emercomBase" => "에머컴 기지",
        _ => "정류장",
    }
}

fn woods_leg(
    from: &str,
    to: &str,
    travel_secs: i64,
    signal: NaiveDateTime,
    now: NaiveDateTime,
    key_prefix: &str,
) -> (BtrStatusDto, String) {
    let elapsed = (now - signal).num_seconds().max(0);
    let ready_secs = 8;
    let (summary, phase) = if elapsed < ready_secs {
        (format!("{} 출발 준비", woods_stop_ko(from)), "ready")
    } else if elapsed < ready_secs + travel_secs {
        (
            format!("{} → {} 이동 중 (추정)", woods_stop_ko(from), woods_stop_ko(to)),
            "moving",
        )
    } else {
        (format!("{} 정차 중 (추정)", woods_stop_ko(to)), "stopped")
    };
    let detail = format!("마지막 출발 신호 {}", signal.format("%H:%M:%S"));
    (
        BtrStatusDto {
            summary,
            detail,
            phase: phase.to_string(),
        },
        format!("{key_prefix}|{phase}|{}", signal.format("%H:%M:%S")),
    )
}

fn estimate_btr(raid: &RaidState, now: NaiveDateTime) -> Option<(BtrStatusDto, String)> {
    let has_btr_entity = !raid.btr.is_empty();
    if !has_btr_entity && raid.btr_ready_at.is_empty() {
        return None;
    }

    if raid.ended {
        return Some((
            BtrStatusDto {
                summary: "레이드 종료".to_string(),
                detail: String::new(),
                phase: "ended".to_string(),
            },
            "ended".to_string(),
        ));
    }

    let btr_at = raid.btr.first().map(|b| b.spawned_at);
    let btr_zone = raid.btr.first().map(|b| b.zone.as_str()).unwrap_or("");
    let mut signals: Vec<NaiveDateTime> = raid
        .btr_ready_at
        .iter()
        .copied()
        .filter(|t| btr_at.is_none_or(|a| *t >= a))
        .collect();
    signals.sort();

    if raid.map_id != "woods" {
        let summary = if signals.is_empty() {
            "순찰 확인 대기".to_string()
        } else {
            format!("순찰 중 · 출발 신호 {}회", signals.len())
        };
        let detail = signals
            .last()
            .map(|t| format!("마지막 출발 신호 {}", t.format("%H:%M:%S")))
            .unwrap_or_default();
        let key = format!("patrol|{}", signals.len());
        return Some((
            BtrStatusDto {
                summary,
                detail,
                phase: "patrol".to_string(),
            },
            key,
        ));
    }

    if signals.is_empty() {
        let secs = btr_at.map(|a| (now - a).num_seconds().max(0)).unwrap_or(0);
        let is_checkpoint = matches!(
            btr_zone.to_ascii_lowercase().as_str(),
            "zonehouse" | "zoneminihouse" | "zoneroad"
        );
        let stop_label = if is_checkpoint { "검문소" } else { "첫 정류장" };
        let phase = if secs < 260 { "moving" } else { "stopped" };
        let summary = if secs < 260 {
            format!("{stop_label} 방면 이동 중 (추정)")
        } else {
            format!("{stop_label} 정차 중 (추정)")
        };
        return Some((
            BtrStatusDto {
                summary,
                detail: "아직 출발 준비 신호가 없습니다.".to_string(),
                phase: phase.to_string(),
            },
            format!("init|{is_checkpoint}|{phase}"),
        ));
    }

    let latest = *signals.last().unwrap();
    let taxi_hit = raid
        .btr_taxi_at
        .iter()
        .copied()
        .filter(|t| (*t - latest).num_seconds().abs() <= 15)
        .max();

    if let Some(taxi_at) = taxi_hit {
        return Some((
            BtrStatusDto {
                summary: "승객 지정 경로 이동 중 (목적지 확인 불가)".to_string(),
                detail: format!(
                    "택시 이용 {} · 자동 순환 추정 일시 중지",
                    taxi_at.format("%H:%M:%S")
                ),
                phase: "taxi".to_string(),
            },
            format!("taxi|{}", latest.format("%H:%M:%S")),
        ));
    }

    let is_route2 = signals.len() >= 3 && (signals[2] - signals[1]).num_seconds() < 210;
    if is_route2 {
        let stops = [
            "checkpoint",
            "sawmill",
            "junction",
            "oldSawmill",
            "trainDepot",
            "emercomBase",
        ];
        let travel = [40, 30, 90, 55, 110, 90];
        let idx = (signals.len() - 1) % stops.len();
        let next_idx = (idx + 1) % stops.len();
        return Some(woods_leg(
            stops[idx],
            stops[next_idx],
            travel[idx],
            latest,
            now,
            "r2",
        ));
    }

    if signals.len() == 1 {
        return Some(woods_leg("checkpoint", "sawmill", 40, latest, now, "n1"));
    }
    if signals.len() == 2 {
        return Some((
            BtrStatusDto {
                summary: "제재소 출발 · 교차로/스캐브 벙커 방면 (추정)".to_string(),
                detail: format!("마지막 출발 신호 {}", latest.format("%H:%M:%S")),
                phase: "moving".to_string(),
            },
            format!("n2|{}", latest.format("%H:%M:%S")),
        ));
    }
    if signals.len() == 3 {
        return Some(woods_leg("scavBunker", "sunkenVillage", 65, latest, now, "n3"));
    }
    if signals.len() == 4 {
        return Some((
            BtrStatusDto {
                summary: "침수 마을 출발 · 구 제재소/기차 차량기지 방면 (추정)".to_string(),
                detail: format!("마지막 출발 신호 {}", latest.format("%H:%M:%S")),
                phase: "moving".to_string(),
            },
            format!("n4|{}", latest.format("%H:%M:%S")),
        ));
    }

    Some((
        BtrStatusDto {
            summary: format!("북부 순환 노선 이동 중 · 신호 {}회 (추정)", signals.len()),
            detail: format!("마지막 출발 신호 {}", latest.format("%H:%M:%S")),
            phase: "moving".to_string(),
        },
        format!("nm|{}", signals.len()),
    ))
}

fn default_bosses_for_map(map_id: &str) -> &'static [&'static str] {
    match map_id {
        "customs" => &[
            "bossBully",
            "bossPartisan",
            "bossKnight",
            "followerBigPipe",
            "followerBirdEye",
            "sectantPriest",
        ],
        "woods" => &[
            "bossKojaniy",
            "bossPartisan",
            "bossKnight",
            "followerBigPipe",
            "followerBirdEye",
            "sectantPriest",
        ],
        "shoreline" => &[
            "bossSanitar",
            "bossPartisan",
            "bossKnight",
            "followerBigPipe",
            "followerBirdEye",
            "sectantPriest",
        ],
        "interchange" => &["bossKilla", "bossTagilla"],
        "reserve" => &["bossGluhar"],
        "lighthouse" => &[
            "bossZryachiy",
            "bossPartisan",
            "bossKnight",
            "followerBigPipe",
            "followerBirdEye",
        ],
        "streets-of-tarkov" => &[
            "bossBoar",
            "bossKolontay",
            "bossPartisan",
            "sectantPriest",
        ],
        "factory" => &["bossTagilla", "sectantPriest"],
        "the-labyrinth" => &["bossTagillaAgro", "bossKillaAgro"],
        _ => &[],
    }
}

fn build_snapshot(raid: &RaidState) -> (RaidSnapshotDto, String) {
    let has_ai_data = raid.has_ai_data;
    let mut bosses = Vec::new();
    let mut seen_boss_roles = HashSet::new();

    for b in raid.bosses.values() {
        seen_boss_roles.insert(b.role.to_ascii_lowercase());
        let alive_count = b.instances.iter().filter(|i| i.died_at.is_none()).count();
        let dead_count = b.instances.iter().filter(|i| i.died_at.is_some()).count();
        bosses.push(BossSummaryDto {
            role: b.role.clone(),
            name_ko: korean_role_name(&b.role),
            status: b.status.clone(),
            spawn_chance: b.spawn_chance,
            zone: b.zone.clone(),
            alive_count,
            dead_count,
        });
    }

    let boss_table_map = if !raid.pool_map_id.is_empty() {
        raid.pool_map_id.as_str()
    } else {
        raid.map_id.as_str()
    };
    for &default_role in default_bosses_for_map(boss_table_map) {
        if !seen_boss_roles.contains(&default_role.to_ascii_lowercase()) {
            bosses.push(BossSummaryDto {
                role: default_role.to_string(),
                name_ko: korean_role_name(default_role),
                status: "Unknown".to_string(),
                spawn_chance: None,
                zone: String::new(),
                alive_count: 0,
                dead_count: 0,
            });
        }
    }

    if raid.infected_tagilla.status != "Unknown" && raid.infected_tagilla.status != "NotPlanned" {
        let alive_count = raid
            .infected_tagilla
            .instances
            .iter()
            .filter(|i| i.died_at.is_none())
            .count();
        let dead_count = raid
            .infected_tagilla
            .instances
            .iter()
            .filter(|i| i.died_at.is_some())
            .count();
        bosses.push(BossSummaryDto {
            role: "infectedTagilla".to_string(),
            name_ko: korean_role_name("infectedTagilla"),
            status: raid.infected_tagilla.status.clone(),
            spawn_chance: raid.infected_tagilla.spawn_chance,
            zone: String::new(),
            alive_count,
            dead_count,
        });
    }

    bosses.sort_by(|a, b| {
        let rank = |s: &str| match s {
            "Confirmed" => 0,
            "Planned" => 1,
            "Unknown" => 2,
            "NotPlanned" => 3,
            _ => 4,
        };
        rank(&a.status)
            .cmp(&rank(&b.status))
            .then_with(|| a.name_ko.cmp(&b.name_ko))
    });

    let pmc_all: Vec<&AiInstance> = raid.pmcs.values().flat_map(|p| p.instances.iter()).collect();
    let pmc_alive = pmc_all.iter().filter(|i| i.died_at.is_none()).count();
    let pmc_dead = pmc_all.len() - pmc_alive;
    let pmc_planned_waves: usize = raid.pmcs.values().map(|p| p.planned_waves).sum();
    let pmc_easy_alive = pmc_all
        .iter()
        .filter(|i| i.died_at.is_none() && i.pmc_difficulty == "easy")
        .count();
    let pmc_normal_alive = pmc_all
        .iter()
        .filter(|i| i.died_at.is_none() && i.pmc_difficulty == "normal")
        .count();
    let pmc_hard_alive = pmc_all
        .iter()
        .filter(|i| i.died_at.is_none() && i.pmc_difficulty == "hard")
        .count();
    let pmc_impossible_alive = pmc_all
        .iter()
        .filter(|i| i.died_at.is_none() && i.pmc_difficulty == "impossible")
        .count();

    let scav_alive = raid
        .scavs
        .iter()
        .chain(raid.infected_screamer.iter())
        .filter(|i| i.died_at.is_none())
        .count();
    let scav_dead = (raid.scavs.len() + raid.infected_screamer.len()) - scav_alive;

    let sniper_alive = raid.snipers.iter().filter(|i| i.died_at.is_none()).count();
    let sniper_dead = raid.snipers.len() - sniper_alive;

    let mut group_map: HashMap<String, FactionCounterDto> = HashMap::new();
    for (role, list) in &raid.special_ais {
        let (_, gkey, glabel) = special_category_and_group(role);
        let a = list.iter().filter(|i| i.died_at.is_none()).count();
        let d = list.len() - a;

        let entry = group_map.entry(gkey.clone()).or_insert_with(|| FactionCounterDto {
            key: gkey,
            label: glabel,
            alive: 0,
            dead: 0,
        });
        entry.alive += a;
        entry.dead += d;
    }

    let mut special_groups: Vec<FactionCounterDto> = group_map.into_values().collect();
    special_groups.sort_by(|a, b| {
        (b.alive + b.dead)
            .cmp(&(a.alive + a.dead))
            .then_with(|| a.label.cmp(&b.label))
    });

    let mut markers = Vec::new();
    let mut feed_raw: Vec<(NaiveDateTime, FeedEventDto)> = Vec::new();

    for b in raid.bosses.values() {
        if b.status == "Planned"
            && let Some(at) = b.at
        {
            let chance_txt = b.spawn_chance.map(|c| format!(" ({c}%)")).unwrap_or_default();
            feed_raw.push((
                at,
                FeedEventDto {
                    id: format!("pl_{}", b.role),
                    time: at.format("%H:%M:%S").to_string(),
                    kind: "plan".to_string(),
                    category: "boss".to_string(),
                    text: format!("{} 스폰 예정{chance_txt}", korean_role_name(&b.role)),
                    killed_by_me: false,
                },
            ));
        }
    }

    for inst in raid.all_instances() {
        let mut label = korean_role_name(&inst.role);
        if inst.category == "pmc" && !inst.pmc_difficulty.is_empty() {
            let diff_ko = korean_difficulty(&inst.pmc_difficulty);
            if !diff_ko.is_empty() {
                label = format!("{label} · {diff_ko}");
            }
        }

        let alive = inst.died_at.is_none();
        let chosen_pos = if alive { inst.spawn_pos } else { inst.death_pos };

        if let Some(pos) = chosen_pos {
            let t = inst.died_at.unwrap_or(inst.spawned_at);
            markers.push(AiMarkerDto {
                id: format!("{}_{}", inst.category, inst.profile),
                category: inst.category.to_string(),
                label: label.clone(),
                difficulty: inst.pmc_difficulty.clone(),
                alive,
                pos,
                time: t.format("%H:%M:%S").to_string(),
                zone: inst.zone.clone(),
                killed_by_me: inst.killed_by_me,
            });
        }

        if inst.category != "scav" || inst.died_at.is_some() {
            feed_raw.push((
                inst.spawned_at,
                FeedEventDto {
                    id: format!("sp_{}", inst.profile),
                    time: inst.spawned_at.format("%H:%M:%S").to_string(),
                    kind: "spawn".to_string(),
                    category: inst.category.to_string(),
                    text: format!("{label} 스폰"),
                    killed_by_me: false,
                },
            ));
        }

        if let Some(dt) = inst.died_at {
            let kill_tag = if inst.killed_by_me { " [내 킬]" } else { "" };
            feed_raw.push((
                dt,
                FeedEventDto {
                    id: format!("dd_{}", inst.profile),
                    time: dt.format("%H:%M:%S").to_string(),
                    kind: "death".to_string(),
                    category: inst.category.to_string(),
                    text: format!("{label} 사망{kill_tag}"),
                    killed_by_me: inst.killed_by_me,
                },
            ));
        }
    }

    feed_raw.sort_by_key(|a| std::cmp::Reverse(a.0));
    let feed = feed_raw.into_iter().take(35).map(|(_, f)| f).collect();

    let now_local = Local::now().naive_local();
    let (btr, btr_key) = match estimate_btr(raid, now_local) {
        Some((dto, key)) => (Some(dto), key),
        None => (None, String::new()),
    };

    let diagnostic = if raid.ended {
        "레이드 종료".to_string()
    } else if has_ai_data {
        "상세 AI 로그 감시 중".to_string()
    } else {
        "로그 연결됨 (상세 AI 기록 대기 · PvE 전용)".to_string()
    };

    let snapshot = RaidSnapshotDto {
        raid_key: raid.key.clone(),
        map_id: raid.map_id.clone(),
        pool_map_id: raid.pool_map_id.clone(),
        raid_ended: raid.ended,
        has_ai_data,
        diagnostic,
        bosses,
        special_groups,
        btr,
        counters: RaidCountersDto {
            pmc_alive,
            pmc_dead,
            pmc_planned_waves,
            pmc_easy_alive,
            pmc_normal_alive,
            pmc_hard_alive,
            pmc_impossible_alive,
            scav_alive,
            scav_dead,
            sniper_alive,
            sniper_dead,
            player_kills: raid.player_kills,
        },
        markers,
        feed,
    };

    (snapshot, btr_key)
}

fn find_latest_session_dir(logs_dir: &Path, session_re: &Regex) -> Option<PathBuf> {
    let entries = fs::read_dir(logs_dir).ok()?;
    let mut best_session: Option<(NaiveDateTime, PathBuf)> = None;
    let mut has_direct_logs = false;

    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(st) = session_time(&p, session_re)
                && best_session.as_ref().is_none_or(|(bt, _)| st > *bt)
            {
                best_session = Some((st, p));
            }
        } else if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("log") {
            has_direct_logs = true;
        }
    }

    if let Some((_, dir)) = best_session {
        return Some(dir);
    }
    if has_direct_logs {
        return Some(logs_dir.to_path_buf());
    }
    let mut latest_mtime: Option<(SystemTime, PathBuf)> = None;
    if let Ok(entries2) = fs::read_dir(logs_dir) {
        for entry in entries2.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let t = fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                if latest_mtime.as_ref().is_none_or(|(bt, _)| t > *bt) {
                    latest_mtime = Some((t, p));
                }
            }
        }
    }
    latest_mtime.map(|(_, p)| p)
}

fn log_file_priority(path: &Path) -> u8 {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.contains("application") {
        0
    } else if name.contains("backend") {
        1
    } else if name.contains("output") {
        2
    } else {
        3
    }
}

pub fn spawn_raid_tracker(
    app: AppHandle,
    config_state: Arc<Mutex<AppConfig>>,
    tracker_state: Arc<Mutex<Option<RaidSnapshotDto>>>,
    rescan_flag: Arc<Mutex<bool>>,
) {
    std::thread::spawn(move || {
        let matchers = Matchers::new();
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
                Duration::from_millis(650)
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

            let Some(session_path) = find_latest_session_dir(&base_logs, &matchers.session_re) else {
                catchup_rounds = 0;
                continue;
            };
            let session_str = session_path.to_string_lossy().to_string();
            if session_str != reader.session_dir {
                cached_latest_raid = None;
                reader.reset();
                reader.session_dir = session_str.clone();
                last_emitted_map_key = None;
                last_btr_key.clear();
                first_poll_done = false;
                pending_emit = false;
                catchup_rounds = 0;
            }

            let Ok(dir_entries) = fs::read_dir(&session_path) else {
                catchup_rounds = 0;
                continue;
            };
            let mut files: Vec<PathBuf> = dir_entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| matchers.log_file_re.is_match(n))
                })
                .collect();
            files.sort_by_key(|p| (log_file_priority(p), p.clone()));

            let has_canonical = files.iter().any(|p| {
                let n = p
                    .file_name()
                    .and_then(|x| x.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                n.contains("aidata")
            }) && files.iter().any(|p| {
                let n = p
                    .file_name()
                    .and_then(|x| x.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                n.contains("application")
            });

            let need_replay = files.iter().any(|f| {
                let key = f.to_string_lossy().to_string();
                let Some(cur) = reader.cursors.get(&key) else {
                    return false;
                };
                let Ok(meta) = fs::metadata(f) else {
                    return false;
                };
                let created = meta.created().unwrap_or(SystemTime::UNIX_EPOCH);
                meta.len() < cur.offset || created != cur.created
            });

            if need_replay {
                cached_latest_raid = None;
                reader.reset();
                reader.session_dir = session_str.clone();
                pending_emit = false;
                catchup_rounds = 0;
            }

            let mut changed = false;
            let mut caught_up = true;
            let mut budget: usize = 8 * 1024 * 1024;

            for file_path in &files {
                let file_key = file_path.to_string_lossy().to_string();
                let Ok(meta) = fs::metadata(file_path) else {
                    continue;
                };
                let created = meta.created().unwrap_or(SystemTime::UNIX_EPOCH);
                let file_len = meta.len();

                let cursor = reader.cursors.entry(file_key.clone()).or_insert_with(|| FileCursor {
                    offset: 0,
                    line_num: 0,
                    created,
                    last_ts: None,
                    tail: Vec::new(),
                });

                if file_len <= cursor.offset {
                    continue;
                }
                if budget == 0 {
                    caught_up = false;
                    continue;
                }

                let Ok(mut file) = open_shared_read(file_path) else {
                    continue;
                };
                if file.seek(SeekFrom::Start(cursor.offset)).is_err() {
                    continue;
                }

                let to_read = ((file_len - cursor.offset) as usize).min(budget);
                let mut chunk = vec![0u8; to_read];
                let Ok(read_n) = file.read(&mut chunk) else {
                    continue;
                };
                if read_n == 0 {
                    continue;
                }
                chunk.truncate(read_n);
                budget -= read_n;
                cursor.offset += read_n as u64;
                if cursor.offset < file_len {
                    caught_up = false;
                }

                cursor.tail.extend_from_slice(&chunk);
                let Some(last_nl) = cursor.tail.iter().rposition(|&b| b == b'\n') else {
                    if cursor.tail.len() > 2_000_000 {
                        cursor.tail.clear();
                    }
                    continue;
                };

                let complete_bytes = cursor.tail.drain(..=last_nl).collect::<Vec<u8>>();
                let text = String::from_utf8_lossy(&complete_bytes);

                let fname_lower = file_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let time_only = has_canonical && fname_lower.contains("output");

                for raw_line in text.split('\n') {
                    cursor.line_num += 1;
                    let line = raw_line.trim_end_matches('\r');
                    if let Some(ts) = parse_line_timestamp(line) {
                        cursor.last_ts = Some(ts);
                    }
                    if let Some(ev) = matchers.parse_line(
                        line,
                        &file_key,
                        cursor.line_num,
                        time_only,
                        cursor.last_ts,
                    ) {
                        let affects_snapshot = !matches!(ev.kind, EventKind::Hit);
                        if reader.seen_keys.insert(ev.key.clone()) {
                            reader.events.push(ev);
                            if affects_snapshot {
                                changed = true;
                            }
                        }
                    }
                }
            }

            if changed {
                pending_emit = true;
            }

            if !caught_up && catchup_rounds < 32 {
                catchup_rounds += 1;
                continue;
            }
            catchup_rounds = 0;

            let effective_changed = pending_emit;
            pending_emit = false;
            let effective_rescan = pending_force_rescan;
            pending_force_rescan = false;

            let btr_timer_due =
                !last_btr_key.is_empty() && last_btr_tick.elapsed() >= Duration::from_secs(2);

            if effective_changed || !first_poll_done || btr_timer_due {
                if effective_changed || !first_poll_done {
                    cached_latest_raid = rebuild_raids(&reader.events, &reader.session_dir).pop();
                }

                if let Some(latest_raid) = cached_latest_raid.as_ref() {
                    let (snapshot, btr_key) = build_snapshot(latest_raid);
                    let btr_changed = btr_key != last_btr_key;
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

                    if !snapshot.map_id.is_empty() && (!snapshot.raid_ended || effective_rescan) {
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