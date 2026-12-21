import {
  LocalizedName,
  PlayerFaction,
  QuestCatalog,
  QuestProgress,
} from "../types/quest";
import { GoalRequirements } from "./goalHelpers";

export function formatItemFull(
  loc: LocalizedName | undefined,
  fallback: string
): string {
  if (!loc) return fallback;
  const ko = loc.ko.trim();
  const en = loc.en.trim();
  if (ko && en) {
    const kl = ko.toLowerCase();
    const el = en.toLowerCase();
    if (kl === el || kl.includes(el)) return ko;
    return `${ko} (${en})`;
  }
  return ko || en || fallback;
}

export function formatShortBadge(loc: LocalizedName | undefined): string {
  if (!loc) return "";
  return (loc.shortKo || loc.shortEn || "").trim();
}

export function matchesItemSearch(
  itemId: string,
  loc: LocalizedName | undefined,
  rawQuery: string
): boolean {
  const q = rawQuery.trim().toLowerCase();
  if (!q) return true;
  const hay = [
    itemId,
    loc?.ko ?? "",
    loc?.en ?? "",
    loc?.shortKo ?? "",
    loc?.shortEn ?? "",
  ]
    .join(" ")
    .toLowerCase();
  return hay.includes(q);
}

export function formatDurationKo(totalSecs: number): string {
  if (!totalSecs || totalSecs <= 0) return "즉시";
  const hrs = Math.floor(totalSecs / 3600);
  const mins = Math.floor((totalSecs % 3600) / 60);
  if (hrs > 0 && mins > 0) return `${hrs}시간 ${mins}분`;
  if (hrs > 0) return `${hrs}시간`;
  return `${Math.max(1, mins)}분`;
}

export function extractTarkovAccountId(raw: string): string | null {
  const trimmed = raw.trim();
  const m = trimmed.match(/(\d{4,12})/);
  return m ? m[1] : null;
}

export interface ItemNeedEntry {
  itemId: string;
  label: string;
  shortLabel: string;
  firNeeded: number;
  nonFirNeeded: number;
  totalNeeded: number;
  inProgressQuestFir: number;
  inProgressQuestNonFir: number;
  futureQuestFir: number;
  futureQuestNonFir: number;
  collectorFir: number;
  hideoutFir: number;
  hideoutNonFir: number;
  sources: string[];
}

export function buildItemNeedsSummary(
  catalog: QuestCatalog | null,
  progress: QuestProgress,
  goalReqs?: GoalRequirements
): ItemNeedEntry[] {
  if (!catalog) return [];
  const filterByGoal = Boolean(goalReqs?.filterOnly);

  const map = new Map<string, ItemNeedEntry>();
  const ensure = (itemId: string): ItemNeedEntry => {
    let e = map.get(itemId);
    if (!e) {
      const loc = catalog.items[itemId];
      e = {
        itemId,
        label: formatItemFull(loc, itemId),
        shortLabel: formatShortBadge(loc),
        firNeeded: 0,
        nonFirNeeded: 0,
        totalNeeded: 0,
        inProgressQuestFir: 0,
        inProgressQuestNonFir: 0,
        futureQuestFir: 0,
        futureQuestNonFir: 0,
        collectorFir: 0,
        hideoutFir: 0,
        hideoutNonFir: 0,
        sources: [],
      };
      map.set(itemId, e);
    }
    return e;
  };
  const addSrc = (e: ItemNeedEntry, s: string) => {
    if (!e.sources.includes(s)) e.sources.push(s);
  };

  const hiddenSet = new Set(progress.hiddenTaskIds ?? []);
  for (const task of catalog.tasks) {
    if (hiddenSet.has(task.id)) continue;
    if (filterByGoal && !goalReqs!.requiredTaskIds.has(task.id)) continue;

    const st = progress.taskStatuses[task.id];
    if (st === "completed") continue;
    const isInProg = st === "in_progress";
    const doneSet = new Set(progress.completedObjectives[task.id] ?? []);

    const perItemFir = new Map<string, number>();
    const perItemNonFir = new Map<string, number>();

    for (const obj of task.objectives) {
      if (doneSet.has(obj.id)) continue;
      if (obj.type !== "giveItem" && obj.type !== "findItem") continue;
      if (obj.itemIds.length !== 1) continue;

      const iid = obj.itemIds[0];
      const count = Math.max(1, obj.count);
      if (obj.foundInRaid) {
        perItemFir.set(iid, Math.max(perItemFir.get(iid) ?? 0, count));
      } else {
        perItemNonFir.set(iid, Math.max(perItemNonFir.get(iid) ?? 0, count));
      }
    }

    const tName = task.nameKo || task.nameEn;
    for (const [iid, cnt] of perItemFir) {
      const e = ensure(iid);
      if (isInProg) e.inProgressQuestFir += cnt;
      else e.futureQuestFir += cnt;
      addSrc(e, `${isInProg ? "진행퀘" : "예정퀘"}: ${tName} (FIR ${cnt})`);
    }
    for (const [iid, cnt] of perItemNonFir) {
      const e = ensure(iid);
      const alreadyFir = perItemFir.get(iid) ?? 0;
      const extra = Math.max(0, cnt - alreadyFir);
      if (extra <= 0) continue;
      if (isInProg) e.inProgressQuestNonFir += extra;
      else e.futureQuestNonFir += extra;
      addSrc(e, `${isInProg ? "진행퀘" : "예정퀘"}: ${tName} (${extra})`);
    }
  }

  if (!filterByGoal || goalReqs!.includeCollector) {
    const foundSet = new Set(progress.collectorFoundIds);
    for (const iid of catalog.collectorItemIds) {
      if (foundSet.has(iid)) continue;
      const e = ensure(iid);
      e.collectorFir += 1;
      addSrc(e, "카파템 (Collector)");
    }
  }

  for (const st of catalog.hideout) {
    const capLevel = filterByGoal
      ? goalReqs!.requiredStationLevels[st.id] ?? 0
      : Number.MAX_SAFE_INTEGER;
    if (filterByGoal && capLevel <= 0) continue;

    const curLv = progress.hideoutLevels[st.id] ?? 0;
    const stName = st.nameKo || st.nameEn;
    for (const lv of st.levels) {
      if (lv.level <= curLv || lv.level > capLevel) continue;
      for (const req of lv.itemRequirements) {
        const e = ensure(req.itemId);
        if (req.foundInRaid) {
          e.hideoutFir += req.count;
          addSrc(e, `하이드아웃: ${stName} Lv.${lv.level} (FIR ${req.count})`);
        } else {
          e.hideoutNonFir += req.count;
          addSrc(e, `하이드아웃: ${stName} Lv.${lv.level} (${req.count})`);
        }
      }
    }
  }

  const list = Array.from(map.values()).map((e) => {
    const fir =
      e.inProgressQuestFir +
      e.futureQuestFir +
      e.collectorFir +
      e.hideoutFir;
    const nonFir =
      e.inProgressQuestNonFir + e.futureQuestNonFir + e.hideoutNonFir;
    return {
      ...e,
      firNeeded: fir,
      nonFirNeeded: nonFir,
      totalNeeded: fir + nonFir,
    };
  });

  list.sort(
    (a, b) =>
      b.firNeeded - a.firNeeded ||
      b.totalNeeded - a.totalNeeded ||
      a.label.localeCompare(b.label, "ko")
  );
  return list;
}

const FALLBACK_CUMULATIVE_EXP = [
  0, 1000, 4017, 8432, 14256, 21477, 30023, 39936, 51204, 63723,
  77563, 93279, 115302, 143253, 177337, 217885, 264432, 316851, 374400, 437465,
  505161, 577978, 656347, 741150, 836066, 944133, 1066259, 1199423, 1343743, 1499338,
  1666320, 1846664, 2043349, 2258436, 2492126,
];

export function experienceToLevel(
  exp: number,
  playerLevels?: number[]
): number {
  const table =
    playerLevels && playerLevels.length > 0
      ? playerLevels
      : FALLBACK_CUMULATIVE_EXP;
  for (let i = table.length - 1; i >= 0; i--) {
    if (exp >= table[i]) {
      return i + 1;
    }
  }
  return 1;
}

export interface ParsedTarkovProfile {
  nickname: string | null;
  level: number;
  faction: PlayerFaction | null;
  prestigeLevel: number | null;
  skills: Record<string, number>;
  updatedAt: string | null;
}

export function parseTarkovDevProfileJson(
  rawText: string,
  playerLevels?: number[]
): ParsedTarkovProfile {
  const data = JSON.parse(rawText) as Record<string, unknown>;
  const info = (data.info ?? data) as Record<string, unknown>;

  let level = Number(info.level ?? data.level);
  if (!Number.isFinite(level) || level < 1) {
    const exp = Number(info.experience ?? data.experience);
    if (Number.isFinite(exp) && exp >= 0) {
      level = experienceToLevel(exp, playerLevels);
    }
  }
  if (!Number.isFinite(level) || level < 1) {
    throw new Error(
      "프로필 JSON에서 레벨(info.level) 또는 경험치(info.experience)를 찾지 못했습니다."
    );
  }

  const rawSide = String(info.side ?? info.faction ?? "").toUpperCase();
  const faction: PlayerFaction | null =
    rawSide === "USEC" ? "USEC" : rawSide === "BEAR" ? "BEAR" : null;

  const rawPrestige = info.prestige ?? info.prestigeLevel ?? data.prestige;
  const prestigeLevel =
    rawPrestige !== undefined &&
    rawPrestige !== null &&
    Number.isFinite(Number(rawPrestige))
      ? Math.max(0, Math.min(10, Number(rawPrestige)))
      : null;

  const skills: Record<string, number> = {};
  const skillsNode = data.skills as Record<string, unknown> | undefined;
  if (skillsNode && Array.isArray(skillsNode.Common)) {
    for (const s of skillsNode.Common as Array<Record<string, unknown>>) {
      const id = String(s.Id ?? s.id ?? "").trim();
      const prog = Number(s.Progress ?? s.progress);
      if (id && Number.isFinite(prog)) {
        skills[id] = Math.max(0, Math.min(51, Math.floor(prog / 100)));
      }
    }
  } else if (skillsNode && typeof skillsNode === "object") {
    for (const [k, v] of Object.entries(skillsNode)) {
      const lv = Number(v);
      if (k && Number.isFinite(lv)) {
        skills[k] = Math.max(0, Math.min(51, Math.floor(lv)));
      }
    }
  }

  const updatedRaw = data.updated;
  const updatedAt =
    typeof updatedRaw === "string" || typeof updatedRaw === "number"
      ? String(updatedRaw)
      : null;

  return {
    nickname: typeof info.nickname === "string" ? info.nickname : null,
    level: Math.max(1, Math.min(100, Math.floor(level))),
    faction,
    prestigeLevel,
    skills,
    updatedAt,
  };
}