import { getEndingSpec, PRESTIGE_EXTRAS } from "../data/storyEndings";
import { QuestCatalog, QuestProgress, QuestTask } from "../types/quest";

const COLLECTOR_TASK_ID = "5c51aac186f77432ea65c552";

export interface GoalRequirements {
  active: boolean;
  filterOnly: boolean;
  requiredTaskIds: Set<string>;
  requiredStationLevels: Record<string, number>;
  requiredStoryChapterIds: Set<string>;
  includeCollector: boolean;
  nextPrestigeLevel: number | null;
}

export function computeGoalRequirements(
  catalog: QuestCatalog | null,
  progress: QuestProgress
): GoalRequirements {
  const { goals } = progress;
  const active = goals.kappa || goals.prestige || goals.ending !== "none";

  const requiredTaskIds = new Set<string>();
  const requiredStationLevels: Record<string, number> = {};
  const requiredStoryChapterIds = new Set<string>();
  let includeCollector = goals.kappa;
  let nextPrestigeLevel: number | null = null;

  if (!catalog || !active) {
    return {
      active,
      filterOnly: active && goals.filterOnly,
      requiredTaskIds,
      requiredStationLevels,
      requiredStoryChapterIds,
      includeCollector,
      nextPrestigeLevel,
    };
  }

  const taskById = new Map<string, QuestTask>();
  for (const t of catalog.tasks) taskById.set(t.id, t);

  const addTaskWithPrereqs = (startId: string) => {
    const queue = [startId];
    while (queue.length > 0) {
      const cur = queue.pop()!;
      if (requiredTaskIds.has(cur)) continue;
      requiredTaskIds.add(cur);
      const task = taskById.get(cur);
      if (task) {
        for (const pid of task.prereqTaskIds) {
          if (!requiredTaskIds.has(pid)) queue.push(pid);
        }
      }
    }
  };

  if (goals.kappa) {
    for (const t of catalog.tasks) {
      if (t.kappaRequired) addTaskWithPrereqs(t.id);
    }
    if (taskById.has(COLLECTOR_TASK_ID)) {
      addTaskWithPrereqs(COLLECTOR_TASK_ID);
    }
  }

  const stationById = new Map(catalog.hideout.map((s) => [s.id, s]));
  const stationByNorm = new Map(
    catalog.hideout.map((s) => [s.normalizedName.toLowerCase(), s.id])
  );

  const stationQueue: Array<{ id: string; level: number }> = [];
  const pushStationTarget = (stationId: string, level: number) => {
    if (!stationId || level <= 0) return;
    if ((requiredStationLevels[stationId] ?? 0) < level) {
      requiredStationLevels[stationId] = level;
      stationQueue.push({ id: stationId, level });
    }
  };

  if (goals.prestige) {
    const nextTier =
      catalog.prestige.find((p) => p.prestigeLevel > progress.prestigeLevel) ??
      catalog.prestige[catalog.prestige.length - 1];
    if (nextTier) {
      nextPrestigeLevel = nextTier.prestigeLevel;
      for (const c of nextTier.conditions) {
        if (c.taskId) addTaskWithPrereqs(c.taskId);
        if (c.stationId) pushStationTarget(c.stationId, Math.max(1, c.count));
      }
      const extra = PRESTIGE_EXTRAS[nextTier.prestigeLevel];
      if (extra) {
        for (const cid of extra.requiredChapterIds) {
          requiredStoryChapterIds.add(cid);
          if (cid === "the_ticket") {
            requiredStoryChapterIds.add("falling_skies");
          }
        }
      }
    }
  }

  const endingSpec = getEndingSpec(goals.ending);
  if (endingSpec) {
    for (const cid of endingSpec.requiredChapterIds) {
      requiredStoryChapterIds.add(cid);
    }
    for (const h of endingSpec.requiredHideout) {
      const sid = stationByNorm.get(h.normalizedName.toLowerCase());
      if (sid) pushStationTarget(sid, h.level);
    }
  }

  while (stationQueue.length > 0) {
    const { id, level } = stationQueue.pop()!;
    const st = stationById.get(id);
    if (!st) continue;
    for (const lv of st.levels) {
      if (lv.level <= level) {
        for (const sr of lv.stationRequirements) {
          pushStationTarget(sr.stationId, sr.level);
        }
      }
    }
  }

  if (requiredTaskIds.has(COLLECTOR_TASK_ID)) {
    includeCollector = true;
  }

  return {
    active,
    filterOnly: active && goals.filterOnly,
    requiredTaskIds,
    requiredStationLevels,
    requiredStoryChapterIds,
    includeCollector,
    nextPrestigeLevel,
  };
}