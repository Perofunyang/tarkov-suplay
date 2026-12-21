use crate::maps::normalize_map_code;
use crate::tracker::roles::is_pmc;
use chrono::NaiveDateTime;
use regex::Regex;

#[derive(Clone, Debug)]
pub struct Evidence {
    pub file: String,
    pub line: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKind {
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

#[derive(Clone, Debug)]
pub struct LogEvent {
    pub time: NaiveDateTime,
    pub kind: EventKind,
    pub value: String,
    pub extra: String,
    pub id: String,
    pub bot_id: String,
    pub spawn_chance: Option<i32>,
    pub evidence: Evidence,
    pub key: String,
}

pub fn parse_vec3(raw: &str) -> Option<[f64; 3]> {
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

pub fn parse_line_timestamp(line: &str) -> Option<NaiveDateTime> {
    let prefix = line.get(..23)?;
    NaiveDateTime::parse_from_str(prefix, "%Y-%m-%d %H:%M:%S%.3f").ok()
}

pub struct Matchers {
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

impl Default for Matchers {
    fn default() -> Self {
        Self::new()
    }
}

impl Matchers {
    pub fn new() -> Self {
        Self {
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
            local_player_re: Regex::new(
                r"\bPlayer id:(\d+)\s+isAI:False\b.*?\bname:(.*?)\s+Standing:\S+(?:\s+StandingForKill:(-?[0-9.]+))?",
            )
            .unwrap(),
            hit_re: Regex::new(r"\bbotId:(\d+)\b.*?\sfrom:(.+?)\s*$").unwrap(),
            dispose_re: Regex::new(r"\bbot dispose:(\d+)\b").unwrap(),
            died_re: Regex::new(r"\bBotDied pos:\(([^)]+)\)").unwrap(),
            group_boss_re: Regex::new(r"\bgroupName:(\S+)\s+\[Boss\]\s+botBoss\.Id:(\d+)\s+bossType:(\w+)\b").unwrap(),
            add_enemy_re: Regex::new(r"groupId:(Zone\w+)\s+\[Boss\]\s+_defWildSpawnType:(\w+)\s+cause:initial\s").unwrap(),
        }
    }

    pub fn parse_line(
        &self,
        line: &str,
        file: &str,
        line_num: u64,
        time_only: bool,
        inherited_time: Option<NaiveDateTime>,
    ) -> Option<LogEvent> {
        if !has_candidate_keyword(line, time_only) {
            return None;
        }

        let btr_ready = line.contains("Audio.Vehicles.BTR.BtrSoundController:OnReadyToDeparture(BtrReadyToDepartureEvent)");
        let btr_taxi = line.contains("Service PlayerTaxi has already been purchased!");

        fn has_candidate_keyword(line: &str, time_only: bool) -> bool {
        if line.contains("Audio.Vehicles.BTR.BtrSoundController:OnReadyToDeparture(BtrReadyToDepartureEvent)")
            || line.contains("Service PlayerTaxi has already been purchased!")
            || line.contains("GameDateTime:")
            || line.contains("GameTimer utcNow:")
        {
            return true;
        }
        if time_only {
            return false;
        }
        line.contains("MatchingCompleted:")
            || line.contains("Locations:")
            || line.contains("scene preset path:")
            || line.contains("TRACE-NetworkGameCreate")
            || line.contains("GameStarted:")
            || line.contains("client/match/local/end")
            || line.contains("Profile for bot typeA taken")
            || line.contains("Activate bots:")
            || line.contains("Init Boss wave:")
            || line.contains("Bot activate")
            || line.contains("AIDATA create")
            || line.contains("bot get hit from enemy.")
            || line.contains("bot dispose:")
            || line.contains("BotDied pos:(")
            || line.contains("Group set boss.")
            || line.contains("Add enemy")
        }   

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
                extra = cap.get(3).map(|m| m.as_str().to_string()).unwrap_or_default();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_map_and_transit_lines() {
        let m = Matchers::new();

        let count0 = m
            .parse_line(
                "2026-12-08 21:00:02.200 +09:00|Debug|application|RaidId:abc123, Count:0, Locations:bigmap",
                "app.log",
                10,
                false,
                None,
            )
            .unwrap();
        assert_eq!(count0.kind, EventKind::Map);
        assert_eq!(count0.value, "customs|bigmap");
        assert_eq!(count0.extra, "abc123");
        assert_eq!(count0.id, "count0");

        let scene = m
            .parse_line(
                "2026-12-08 21:00:05.300 +09:00|Info|application|scene preset path:maps/laboratory_preset.bundle",
                "app.log",
                11,
                false,
                None,
            )
            .unwrap();
        assert_eq!(scene.kind, EventKind::Map);
        assert_eq!(scene.value, "the-lab|laboratory");
        assert_eq!(scene.extra, "scene");

        let transit = m
            .parse_line(
                "2026-12-08 21:15:00.000 +09:00|Debug|application|RaidId:xyz999, Count:1, Locations:bigmap -> factory4_day",
                "app.log",
                50,
                false,
                None,
            )
            .unwrap();
        assert_eq!(transit.kind, EventKind::Map);
        assert_eq!(transit.value, "factory|factory4_day");
        assert_eq!(transit.id, "transit");
    }

    #[test]
    fn parses_boss_pmc_and_kill_chain() {
        let m = Matchers::new();

        let plan = m
            .parse_line(
                "2026-12-08 21:01:00.500 +09:00|Trace|aiData|Init Boss wave:bossBully ShallSpawn:True BossChance:40",
                "ai.log",
                1,
                false,
                None,
            )
            .unwrap();
        assert_eq!(plan.kind, EventKind::Plan);
        assert_eq!(plan.value, "bossBully");
        assert_eq!(plan.extra, "True");
        assert_eq!(plan.spawn_chance, Some(40));

        let active = m
            .parse_line(
                "2026-12-08 21:01:02.100 +09:00|Trace|aiData|Bot activate id:12 profileId:prof_boss_1 role:bossBully pos:(123.5, 2.0, -45.25)",
                "ai.log",
                2,
                false,
                None,
            )
            .unwrap();
        assert_eq!(active.kind, EventKind::Active);
        assert_eq!(active.bot_id, "12");
        assert_eq!(active.id, "prof_boss_1");
        assert_eq!(parse_vec3(&active.extra), Some([123.5, 2.0, -45.25]));

        let taken = m
            .parse_line(
                "2026-12-08 21:01:10.000 +09:00|Trace|aiData|Profile for bot typeA taken dataId:7: profileId:pmc_p1",
                "ai.log",
                3,
                false,
                None,
            )
            .unwrap();
        assert_eq!(taken.kind, EventKind::PmcProfileTaken);
        assert_eq!(taken.value, "7");
        assert_eq!(taken.id, "pmc_p1");

        let diff = m
            .parse_line(
                "2026-12-08 21:01:10.050 +09:00|Trace|aiData|Activate bots: Type:pmcUSEC BotDifficulty:impossible id:0 spawnPoints:3 id:7",
                "ai.log",
                4,
                false,
                None,
            )
            .unwrap();
        assert_eq!(diff.kind, EventKind::PmcDifficultySpawn);
        assert_eq!(diff.value, "pmcUSEC");
        assert_eq!(diff.extra, "impossible");
        assert_eq!(diff.id, "7");

        let lp = m
            .parse_line(
                "2026-12-08 21:01:00.000 +09:00|Trace|aiData|AIDATA create Player id:2 isAI:False name:MyPlayer Standing:0",
                "ai.log",
                5,
                false,
                None,
            )
            .unwrap();
        assert_eq!(lp.kind, EventKind::LocalPlayer);
        assert_eq!(lp.id, "2");
        assert_eq!(lp.value, "MyPlayer");

        let hit = m
            .parse_line(
                "2026-12-08 21:02:00.100 +09:00|Trace|aiData|bot get hit from enemy. botId:12 from:MyPlayer",
                "ai.log",
                6,
                false,
                None,
            )
            .unwrap();
        assert_eq!(hit.kind, EventKind::Hit);
        assert_eq!(hit.bot_id, "12");
        assert_eq!(hit.value, "MyPlayer");
    }

    #[test]
    fn parses_time_only_and_btr_inherited_time() {
        let m = Matchers::new();
        let ts = parse_line_timestamp("2026-12-08 21:05:00.000 +09:00").unwrap();

        assert!(
            m.parse_line(
                "2026-12-08 21:05:01.000 +09:00|Info|output|MatchingCompleted:",
                "output.log",
                1,
                true,
                Some(ts),
            )
            .is_none()
        );

        let gt = m
            .parse_line(
                "2026-12-08 21:05:02.000 +09:00|Info|output|RealDateTime:12/08/2026 12:05:02 GameDateTime:12/08/2026 22:30:00 factor:7",
                "output.log",
                2,
                true,
                Some(ts),
            )
            .unwrap();
        assert_eq!(gt.kind, EventKind::GameTime);
        assert_eq!(gt.value, "12/08/2026 22:30:00");
        assert_eq!(gt.extra, "7");

        let btr = m
            .parse_line(
                "Audio.Vehicles.BTR.BtrSoundController:OnReadyToDeparture(BtrReadyToDepartureEvent)",
                "output.log",
                3,
                true,
                Some(ts),
            )
            .unwrap();
        assert_eq!(btr.kind, EventKind::BtrReady);
        assert_eq!(btr.time, ts);
    }
}