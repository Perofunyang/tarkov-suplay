use crate::tracker::btr::{estimate_btr, BtrInput};
use crate::tracker::reducer::RaidState;
use crate::tracker::roles::{
    default_bosses_for_map, follower_parent_boss, korean_difficulty, korean_role_name,
    special_category_and_group,
};
use chrono::{Local, NaiveDateTime};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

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
    pub guard_alive: usize,
    pub guard_dead: usize,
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
    pub phase: String, // "waiting" | "ready" | "moving" | "stopped" | "taxi" | "patrol" | "ended"
    pub current_stop: Option<String>,
    pub next_stop: Option<String>,
    pub progress: f64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AiMarkerDto {
    pub id: String,
    pub category: String,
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
    pub is_scav_raid: bool,
}

pub fn build_snapshot(raid: &RaidState) -> (RaidSnapshotDto, String) {
    let has_ai_data = raid.has_ai_data;

    let mut guard_counts: HashMap<String, (&'static str, usize, usize)> = HashMap::new();
    for (role, list) in &raid.followers {
        if let Some(parent) = follower_parent_boss(role) {
            let key = parent.to_ascii_lowercase();
            let alive = list.iter().filter(|i| i.died_at.is_none()).count();
            let dead = list.len() - alive;
            let entry = guard_counts.entry(key).or_insert((parent, 0, 0));
            entry.1 += alive;
            entry.2 += dead;
        }
    }

    let mut bosses = Vec::new();
    let mut seen_boss_roles = HashSet::new();

    for b in raid.bosses.values() {
        let key = b.role.to_ascii_lowercase();
        seen_boss_roles.insert(key.clone());
        let alive_count = b.instances.iter().filter(|i| i.died_at.is_none()).count();
        let dead_count = b.instances.iter().filter(|i| i.died_at.is_some()).count();
        let (guard_alive, guard_dead) = guard_counts
            .get(&key)
            .map(|(_, a, d)| (*a, *d))
            .unwrap_or((0, 0));
        bosses.push(BossSummaryDto {
            role: b.role.clone(),
            name_ko: korean_role_name(&b.role),
            status: b.status.clone(),
            spawn_chance: b.spawn_chance,
            zone: b.zone.clone(),
            alive_count,
            dead_count,
            guard_alive,
            guard_dead,
        });
    }

    let boss_table_map = if !raid.pool_map_id.is_empty() {
        raid.pool_map_id.as_str()
    } else {
        raid.map_id.as_str()
    };
    for &default_role in default_bosses_for_map(boss_table_map) {
        let key = default_role.to_ascii_lowercase();
        if !seen_boss_roles.contains(&key) {
            seen_boss_roles.insert(key.clone());
            let (guard_alive, guard_dead) = guard_counts
                .get(&key)
                .map(|(_, a, d)| (*a, *d))
                .unwrap_or((0, 0));
            bosses.push(BossSummaryDto {
                role: default_role.to_string(),
                name_ko: korean_role_name(default_role),
                status: "Unknown".to_string(),
                spawn_chance: None,
                zone: String::new(),
                alive_count: 0,
                dead_count: 0,
                guard_alive,
                guard_dead,
            });
        }
    }

    for (key, (parent_role, guard_alive, guard_dead)) in guard_counts {
        if !seen_boss_roles.contains(&key) && (guard_alive + guard_dead > 0) {
            bosses.push(BossSummaryDto {
                role: parent_role.to_string(),
                name_ko: korean_role_name(parent_role),
                status: "Confirmed".to_string(),
                spawn_chance: None,
                zone: String::new(),
                alive_count: 0,
                dead_count: 0,
                guard_alive,
                guard_dead,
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
            guard_alive: 0,
            guard_dead: 0,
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

    let pmc_all: Vec<_> = raid.pmcs.values().flat_map(|p| p.instances.iter()).collect();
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
        if inst.category == "btr" {
            continue;
        }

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
    let btr_first = raid.btr.first();
    let (btr, btr_key) = match estimate_btr(BtrInput {
        map_id: raid.map_id.as_str(),
        ended: raid.ended,
        raid_started_at: raid.started_at,
        btr_spawned_at: btr_first.map(|b| b.spawned_at),
        btr_ready_at: &raid.btr_ready_at,
        btr_taxi_at: &raid.btr_taxi_at,
        now: now_local,
    }) {
        Some(est) => (
            Some(BtrStatusDto {
                summary: est.summary,
                detail: est.detail,
                phase: est.phase,
                current_stop: est.current_stop,
                next_stop: est.next_stop,
                progress: est.progress,
            }),
            est.key,
        ),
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
        is_scav_raid: raid.is_scav_raid,
    };

    (snapshot, btr_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::parser::Matchers;
    use crate::tracker::reducer::reduce_raids;

    #[test]
    fn builds_snapshot_with_screamer_special_and_boss_guards() {
        let m = Matchers::new();
        let raw = [
            "2026-12-08 21:00:00.000 +09:00|Info|application|MatchingCompleted:",
            "2026-12-08 21:00:01.000 +09:00|Debug|application|RaidId:r1, Count:0, Locations:woods",
            "2026-12-08 21:00:02.000 +09:00|Trace|aiData|Bot activate id:1 profileId:sc1 role:infectedScreamer pos:(1.0, 0.0, 2.0)",
            "2026-12-08 21:00:03.000 +09:00|Trace|aiData|Bot activate id:2 profileId:bd1 role:pmcBotBlackDiv pos:(3.0, 0.0, 4.0)",
            "2026-12-08 21:00:04.000 +09:00|Trace|aiData|Bot activate id:10 profileId:k1 role:bossKojaniy pos:(5.0, 0.0, 6.0)",
            "2026-12-08 21:00:04.100 +09:00|Trace|aiData|Bot activate id:11 profileId:g1 role:followerKojaniy pos:(7.0, 0.0, 8.0)",
            "2026-12-08 21:00:04.200 +09:00|Trace|aiData|Bot activate id:12 profileId:g2 role:followerKojaniy pos:(9.0, 0.0, 10.0)",
        ];
        let events: Vec<_> = raw
            .iter()
            .enumerate()
            .filter_map(|(i, l)| m.parse_line(l, "ai.log", (i + 1) as u64, false, None))
            .collect();

        let raid = reduce_raids(&events, "s1").latest_raid.unwrap();
        let (snap, _) = build_snapshot(&raid);

        assert_eq!(snap.counters.scav_alive, 1);
        assert_eq!(snap.special_groups.len(), 1);
        assert_eq!(snap.special_groups[0].key, "blackdiv");

        let koj = snap.bosses.iter().find(|b| b.role == "bossKojaniy").unwrap();
        assert_eq!(koj.alive_count, 1);
        assert_eq!(koj.guard_alive, 2);
        assert_eq!(koj.guard_dead, 0);
    }
}