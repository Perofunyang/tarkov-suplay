use crate::tracker::parser::{parse_vec3, EventKind, LogEvent};
use crate::tracker::roles::{
    canonical_special_role, is_boss, is_follower, is_pmc, is_special_ai,
    special_category_and_group,
};
use chrono::{NaiveDateTime, Timelike};
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub struct AiInstance {
    pub profile: String,
    pub bot_id: String,
    pub role: String,
    pub category: &'static str,
    pub pmc_difficulty: String,
    pub spawn_pos: Option<[f64; 3]>,
    pub death_pos: Option<[f64; 3]>,
    pub zone: String,
    pub spawned_at: NaiveDateTime,
    pub died_at: Option<NaiveDateTime>,
    pub killed_by_me: bool,
}

#[derive(Default)]
pub struct BossTracker {
    pub role: String,
    pub status: String,
    pub at: Option<NaiveDateTime>,
    pub spawn_chance: Option<i32>,
    pub zone: String,
    pub instances: Vec<AiInstance>,
}

#[derive(Default)]
pub struct PmcTracker {
    pub planned_waves: usize,
    pub instances: Vec<AiInstance>,
}

pub struct RaidState {
    pub key: String,
    pub map_id: String,
    pub scene_map_id: String,
    pub pool_map_id: String,
    pub raid_id: String,
    pub boundary: NaiveDateTime,
    pub has_ai_data: bool,
    pub ended: bool,
    pub game_date_time: Option<NaiveDateTime>,
    pub game_time_factor: f64,
    pub raid_duration_secs: Option<f64>,
    pub player_kills: usize,
    pub bosses: HashMap<String, BossTracker>,
    pub followers: HashMap<String, Vec<AiInstance>>,
    pub pmcs: HashMap<String, PmcTracker>,
    pub special_ais: HashMap<String, Vec<AiInstance>>,
    pub scavs: Vec<AiInstance>,
    pub snipers: Vec<AiInstance>,
    pub infected_screamer: Vec<AiInstance>,
    pub infected_tagilla: BossTracker,
    pub btr: Vec<AiInstance>,
    pub btr_ready_at: Vec<NaiveDateTime>,
    pub btr_taxi_at: Vec<NaiveDateTime>,
    pub started_at: Option<NaiveDateTime>,
    pub is_scav_raid: bool,
}

impl RaidState {
    pub fn new(key: String, boundary: NaiveDateTime) -> Self {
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
            started_at: None,
            is_scav_raid: false,
        }
    }

    pub fn all_instances_mut(&mut self) -> Vec<&mut AiInstance> {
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

    pub fn all_instances(&self) -> Vec<&AiInstance> {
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

pub struct ReduceOutput {
    pub latest_raid: Option<RaidState>,
    pub prune_cutoff: Option<NaiveDateTime>,
}

fn cultist_window_overlaps(
    game_time: NaiveDateTime,
    factor: f64,
    duration_secs: Option<f64>,
) -> bool {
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

pub fn reduce_raids(events: &[LogEvent], session_dir: &str) -> ReduceOutput {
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
    let mut difficulty_profiles: HashMap<String, &LogEvent> = HashMap::new();
    let mut profile_difficulties: HashMap<String, (String, String)> = HashMap::new();
    let mut local_player = String::new();
    let mut last_match_time: Option<NaiveDateTime> = None;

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
            last_match_time = Some(ev.time);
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
                    difficulty_profiles.insert(ev.value.clone(), ev);
                }
            }
            EventKind::PmcDifficultySpawn => {
                if !cur.ended {
                    cur.has_ai_data = true;
                    if let Some(prof) = difficulty_profiles.remove(&ev.id) {
                        if ev.time >= prof.time
                            && (ev.evidence.file != prof.evidence.file
                                || ev.evidence.line > prof.evidence.line)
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
                                if matches!(
                                    assoc.1.as_str(),
                                    "easy" | "normal" | "hard" | "impossible"
                                ) {
                                    for pmc in cur.pmcs.values_mut() {
                                        for inst in &mut pmc.instances {
                                            if inst.profile.eq_ignore_ascii_case(&prof.id)
                                                && inst.role.eq_ignore_ascii_case(&assoc.0)
                                                && inst.pmc_difficulty.is_empty()
                                            {
                                                inst.pmc_difficulty = assoc.1.clone();
                                            }
                                        }
                                    }
                                }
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
                if !cur.ended && (ev.id == "0" || ev.id == "1" || local_player.is_empty()) {
                    local_player = ev.value.clone();
                    if let Ok(penalty) = ev.extra.parse::<f64>() {
                        cur.is_scav_raid = penalty < 0.0;
                    }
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
            EventKind::Start => {
                if !cur.ended && cur.started_at.is_none() {
                    cur.started_at = Some(ev.time);
                }
            }
            EventKind::Match => {}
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

    let prune_cutoff = if raids.len() >= 2
        && let Some(mt) = last_match_time
        && let Some(first_t) = ordered.first().map(|e| e.time)
        && let Some(last_t) = ordered.last().map(|e| e.time)
        && first_t < mt
        && (last_t - mt).num_seconds() >= 10
    {
        Some(mt)
    } else {
        None
    };

    ReduceOutput {
        latest_raid: raids.pop(),
        prune_cutoff,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::parser::Matchers;

    fn parse_lines(lines: &[(&str, &str)]) -> Vec<LogEvent> {
        let m = Matchers::new();
        lines
            .iter()
            .enumerate()
            .filter_map(|(i, (file, line))| m.parse_line(line, file, (i + 1) as u64, false, None))
            .collect()
    }

    #[test]
    fn reduces_boss_pmc_difficulty_and_player_kill() {
        let events = parse_lines(&[
            ("app.log", "2026-12-08 21:00:00.000 +09:00|Info|application|MatchingCompleted:"),
            ("app.log", "2026-12-08 21:00:01.000 +09:00|Debug|application|RaidId:r1, Count:0, Locations:bigmap"),
            ("out.log", "2026-12-08 21:00:02.000 +09:00|Info|output|RealDateTime:12/08/2026 12:00:02 GameDateTime:12/08/2026 14:00:00 factor:7"),
            ("out.log", "2026-12-08 21:00:02.100 +09:00|Info|output|GameTimer utcNow:12/08/2026 12:00:02 start:12/08/2026 12:00:02 escape:12/08/2026 12:30:02"),
            ("ai.log", "2026-12-08 21:00:03.000 +09:00|Trace|aiData|AIDATA create Player id:3 isAI:False name:TestHero Standing:0"),
            ("ai.log", "2026-12-08 21:00:04.000 +09:00|Trace|aiData|Init Boss wave:bossBully ShallSpawn:True BossChance:40"),
            ("ai.log", "2026-12-08 21:00:04.100 +09:00|Trace|aiData|Init Boss wave:sectantPriest ShallSpawn:True BossChance:20"),
            ("ai.log", "2026-12-08 21:00:05.000 +09:00|Trace|aiData|Bot activate id:12 profileId:boss_p1 role:bossBully pos:(10.0, 1.0, 20.0)"),
            ("ai.log", "2026-12-08 21:00:05.050 +09:00|Trace|aiData|Group set boss. groupName:ZoneDormitory [Boss] botBoss.Id:12 bossType:bossBully"),
            ("ai.log", "2026-12-08 21:00:06.000 +09:00|Trace|aiData|Profile for bot typeA taken dataId:7: profileId:pmc_p1"),
            ("ai.log", "2026-12-08 21:00:06.050 +09:00|Trace|aiData|Activate bots: Type:pmcUSEC BotDifficulty:impossible id:0 spawnPoints:3 id:7"),
            ("ai.log", "2026-12-08 21:00:06.100 +09:00|Trace|aiData|Bot activate id:20 profileId:pmc_p1 role:pmcUSEC pos:(30.0, 2.0, 40.0)"),
            ("ai.log", "2026-12-08 21:01:00.000 +09:00|Trace|aiData|bot get hit from enemy. botId:12 from:TestHero"),
            ("ai.log", "2026-12-08 21:01:01.000 +09:00|Trace|aiData|bot dispose:12"),
            ("ai.log", "2026-12-08 21:01:01.020 +09:00|Trace|aiData|BotDied pos:(11.0, 1.0, 21.0)"),
        ]);

        let out = reduce_raids(&events, "sess1");
        assert!(out.prune_cutoff.is_none());
        let raid = out.latest_raid.unwrap();

        assert_eq!(raid.map_id, "customs");
        assert!(raid.has_ai_data);
        assert_eq!(raid.player_kills, 1);

        let bully = raid.bosses.get("bossBully").unwrap();
        assert_eq!(bully.status, "Confirmed");
        assert_eq!(bully.zone, "ZoneDormitory");
        assert!(bully.instances[0].killed_by_me);
        assert_eq!(bully.instances[0].death_pos, Some([11.0, 1.0, 21.0]));

        let cultist = raid.bosses.get("sectantPriest").unwrap();
        assert_eq!(cultist.status, "NotPlanned");

        let pmc = raid.pmcs.get("pmcUSEC").unwrap();
        assert_eq!(pmc.instances[0].pmc_difficulty, "impossible");
    }

    #[test]
    fn preserves_glitch_raid_and_computes_prune_cutoff() {
        let events = parse_lines(&[
            ("app.log", "2026-12-08 21:00:00.000 +09:00|Info|application|MatchingCompleted:"),
            ("app.log", "2026-12-08 21:00:05.000 +09:00|Debug|application|RaidId:r1, Count:0, Locations:bigmap"),
            ("app.log", "2026-12-08 21:30:00.000 +09:00|Info|application|MatchingCompleted:"),
            ("app.log", "2026-12-08 21:30:05.000 +09:00|Info|application|scene preset path:maps/terminal.bundle"),
            ("app.log", "2026-12-08 21:30:12.000 +09:00|Debug|application|RaidId:r2, Count:1, Locations:bigmap"),
        ]);

        let out = reduce_raids(&events, "sess1");
        let raid = out.latest_raid.unwrap();
        assert_eq!(raid.map_id, "terminal");
        assert_eq!(raid.pool_map_id, "customs");
        assert_eq!(
            out.prune_cutoff.map(|t| t.to_string()),
            Some("2026-12-08 21:30:00".to_string())
        );
    }

    #[test]
    fn matches_delayed_pooled_pmc_difficulty_beyond_2s() {
        let events = parse_lines(&[
            ("app.log", "2026-12-22 15:37:00.000|Info|application|MatchingCompleted:"),
            ("app.log", "2026-12-22 15:37:01.000|Debug|application|RaidId:r1, Count:0, Locations:Sandbox_high"),
            ("ai.log", "2026-12-22 15:37:14.408|Trace|aiData|Profile for bot typeA taken dataId:97:  profileId:6b2a1a92928e31a5e811bdbd"),
            ("ai.log", "2026-12-22 15:37:39.491|Trace|aiData|Activate bots: Side:Savage Type:pmcBEAR  BotDifficulty:impossible  id:70  spawnPoints:1  id:97"),
            ("ai.log", "2026-12-22 15:37:41.213|Trace|aiData|Bot activate id:17   role:pmcBEAR  profileId:6b2a1a92928e31a5e811bdbd   name:Haliren  Core Point:  37/1 pos:(182.40, 16.96, -2.28)"),
        ]);

        let raid = reduce_raids(&events, "s1").latest_raid.unwrap();
        let pmc = raid.pmcs.get("pmcBEAR").unwrap();
        assert_eq!(pmc.instances[0].pmc_difficulty, "impossible");
    }
}