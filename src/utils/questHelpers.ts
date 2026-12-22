import {
  LocalizedName,
  QuestCatalog,
  QuestObjective,
  QuestPinItem,
  QuestPolygonItem,
  QuestProgress,
  QuestTask,
} from "../types/quest";
import { GoalRequirements } from "./goalHelpers";

const SHARED_CHEMICAL_P4_TASKS = new Set([
  "chemical - part 4",
  "out of curiosity",
  "big customer",
]);

export function formatBilingual(
  loc: LocalizedName | undefined,
  fallback = ""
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

export function formatTaskTitle(task: QuestTask): string {
  return formatBilingual({ ko: task.nameKo, en: task.nameEn }, task.id);
}

export function formatObjectiveTypeKo(type: string): string {
  switch (type) {
    case "visit":
      return "방문";
    case "shoot":
      return "처치";
    case "findQuestItem":
      return "획득";
    case "plantQuestItem":
      return "설치";
    case "giveQuestItem":
      return "납품";
    case "mark":
      return "마킹";
    case "useItem":
      return "사용";
    case "plantItem":
      return "배치";
    case "extract":
      return "탈출";
    case "giveItem":
      return "납품";
    case "findItem":
      return "파밍";
    case "findAndGive":
      return "파밍·납품";
    case "skill":
      return "스킬";
    case "traderLevel":
    case "traderStanding":
      return "우호도";
    case "experience":
      return "경험치";
    default:
      return type;
  }
}

export function isObjectiveGlobal(task: QuestTask, obj: QuestObjective): boolean {
  return (
    obj.maps.length === 0 &&
    obj.possibleLocations.length === 0 &&
    obj.zones.length === 0 &&
    obj.extractPositions.length === 0 &&
    !task.mapId
  );
}

export function objectiveMatchesMap(
  task: QuestTask,
  obj: QuestObjective,
  mapId: string
): boolean {
  if (!mapId) return false;
  const hasExplicitCoords =
    obj.possibleLocations.length > 0 ||
    obj.zones.length > 0 ||
    obj.extractPositions.length > 0;
  if (hasExplicitCoords) {
    return (
      obj.possibleLocations.some((p) => p.mapId === mapId) ||
      obj.zones.some(
        (z) =>
          z.mapId === mapId || (z.mapId === null && obj.maps.includes(mapId))
      ) ||
      obj.extractPositions.some((e) => e.mapId === mapId)
    );
  }
  if (obj.maps.length > 0) {
    return obj.maps.includes(mapId);
  }
  return task.mapId === mapId;
}

export function taskMatchesMap(task: QuestTask, mapId: string): boolean {
  if (!mapId) return true;
  if (task.mapId === mapId) return true;
  return task.objectives.some((obj) => objectiveMatchesMap(task, obj, mapId));
}

export function isTaskAvailable(task: QuestTask, progress: QuestProgress): boolean {
  if (progress.taskStatuses[task.id] === "completed") return false;
  if (
    progress.playerFaction !== "ANY" &&
    task.factionName !== "Any" &&
    task.factionName.toUpperCase() !== progress.playerFaction
  ) {
    return false;
  }
  if (task.minPlayerLevel > progress.playerLevel) return false;
  return task.prereqTaskIds.every(
    (pid) => progress.taskStatuses[pid] === "completed"
  );
}

export function getUnmetPrereqs(
  task: QuestTask,
  progress: QuestProgress
): string[] {
  return task.prereqTaskIds.filter(
    (pid) => progress.taskStatuses[pid] !== "completed"
  );
}

export interface BriefingKeyGroup {
  keyGroupId: string;
  options: { id: string; label: string }[];
  tasks: string[];
}

export interface BriefingBringItem {
  key: string;
  label: string;
  count: number;
  isChoice: boolean;
  kindLabel: string;
  tasks: string[];
}

export interface BriefingDeliveryItem {
  key: string;
  taskId: string;
  taskTitle: string;
  objectiveId: string;
  objType: string;
  label: string;
  count: number;
  done: boolean;
}

export interface BriefingTaskEntry {
  task: QuestTask;
  taskTitle: string;
  traderLabel: string;
  mapObjectives: QuestObjective[];
  doneSet: Set<string>;
  totalDoneCount: number;
  otherMapObjectiveCount: number;
}

export interface MapBriefingSummary {
  bringKeys: BriefingKeyGroup[];
  bringItems: BriefingBringItem[];
  mapTasks: BriefingTaskEntry[];
  mapDeliveryItems: BriefingDeliveryItem[];
  globalDeliveryItems: BriefingDeliveryItem[];
  checkedFindQuestItemCount: number;
}

const DELIVERY_TYPES = new Set(["giveItem", "findItem", "giveQuestItem"]);
const BRING_TYPES = new Set(["mark", "useItem", "plantItem"]);

export function getItemLabel(catalog: QuestCatalog, itemId: string): string {
  return formatBilingual(catalog.items[itemId], itemId);
}

export function getQuestItemLabel(
  catalog: QuestCatalog,
  questItemId: string
): string {
  return formatBilingual(catalog.questItems[questItemId], questItemId);
}

function formatChoiceItemsLabel(
  catalog: QuestCatalog,
  itemIds: string[]
): string {
  if (itemIds.length <= 3) {
    return itemIds.map((id) => getItemLabel(catalog, id)).join(" / ");
  }
  const head = itemIds
    .slice(0, 2)
    .map((id) => getItemLabel(catalog, id))
    .join(" / ");
  return `${head} 외 ${itemIds.length - 2}종`;
}

export function formatRequiredKeysSummary(
  catalog: QuestCatalog,
  requiredKeys: string[][]
): string | null {
  if (requiredKeys.length === 0) return null;
  return requiredKeys
    .map((group) =>
      group
        .map((id) => catalog.items[id]?.ko || catalog.items[id]?.en || id)
        .join(" / ")
    )
    .join(" + ");
}

export function buildBriefingForMap(
  catalog: QuestCatalog | null,
  progress: QuestProgress,
  mapId: string,
  goalReqs?: GoalRequirements
): MapBriefingSummary {
  const empty: MapBriefingSummary = {
    bringKeys: [],
    bringItems: [],
    mapTasks: [],
    mapDeliveryItems: [],
    globalDeliveryItems: [],
    checkedFindQuestItemCount: 0,
  };
  if (!catalog || !mapId) return empty;

  const hiddenSet = new Set(progress.hiddenTaskIds ?? []);
  const keyGroupMap = new Map<string, BriefingKeyGroup>();
  const bringItemMap = new Map<string, BriefingBringItem>();
  const mapTasks: BriefingTaskEntry[] = [];
  const mapDeliveryItems: BriefingDeliveryItem[] = [];
  const globalDeliveryItems: BriefingDeliveryItem[] = [];
  let checkedFindQuestItemCount = 0;

  const pushUnique = (arr: string[], val: string) => {
    if (!arr.includes(val)) arr.push(val);
  };

  const mergeDeliveryRow = (
    bucketMap: Map<string, BriefingDeliveryItem>,
    itemKey: string,
    row: BriefingDeliveryItem
  ) => {
    const prev = bucketMap.get(itemKey);
    if (!prev) {
      bucketMap.set(itemKey, row);
      return;
    }
    if (prev.objType !== row.objType) {
      prev.objType = "findAndGive";
    }
    prev.count = Math.max(prev.count, row.count);
  };

  for (const task of catalog.tasks) {
    if (hiddenSet.has(task.id)) continue;
    if (progress.taskStatuses[task.id] !== "in_progress") continue;
    if (goalReqs?.filterOnly && !goalReqs.requiredTaskIds.has(task.id)) continue;

    const doneSet = new Set(progress.completedObjectives[task.id] ?? []);
    const taskTitle = formatTaskTitle(task);
    const traderLabel = formatBilingual(
      catalog.traders[task.traderId],
      task.traderId
    );
    const isSharedChem = SHARED_CHEMICAL_P4_TASKS.has(
      task.nameEn.trim().toLowerCase()
    );
    const mapObjectives: QuestObjective[] = [];
    let otherMapObjectiveCount = 0;

    const taskMapDeliveries = new Map<string, BriefingDeliveryItem>();
    const taskGlobalDeliveries = new Map<string, BriefingDeliveryItem>();

    for (const obj of task.objectives) {
      const done = doneSet.has(obj.id);
      const onThisMap = objectiveMatchesMap(task, obj, mapId);
      const isGlobal = isObjectiveGlobal(task, obj);

      if (onThisMap) {
        mapObjectives.push(obj);
        if (done && obj.type === "findQuestItem") {
          checkedFindQuestItemCount += 1;
        }
      } else if (!isGlobal && !done) {
        otherMapObjectiveCount += 1;
      }

      if (done) continue;

      if (onThisMap) {
        for (const group of obj.requiredKeys) {
          if (group.length === 0) continue;
          const groupKey = [...group].sort().join("|");
          let entry = keyGroupMap.get(groupKey);
          if (!entry) {
            entry = {
              keyGroupId: groupKey,
              options: group.map((id) => ({
                id,
                label: getItemLabel(catalog, id),
              })),
              tasks: [],
            };
            keyGroupMap.set(groupKey, entry);
          }
          pushUnique(entry.tasks, task.nameKo || task.nameEn);
        }

        if (BRING_TYPES.has(obj.type)) {
          const kindLabel = formatObjectiveTypeKo(obj.type);
          if (obj.markerItemId) {
            // 케미컬 파트4 / Out of Curiosity / Big Customer는 1개만 부착하면 공통 완료
            const k = isSharedChem
              ? `shared:chemp4:${obj.markerItemId}`
              : `single:${obj.markerItemId}`;
            const cur = bringItemMap.get(k);
            if (cur) {
              if (isSharedChem) {
                cur.count = Math.max(cur.count, obj.count);
                cur.kindLabel = `${kindLabel} (택1 공통)`;
              } else {
                cur.count += obj.count;
              }
              pushUnique(cur.tasks, task.nameKo || task.nameEn);
            } else {
              bringItemMap.set(k, {
                key: k,
                label: getItemLabel(catalog, obj.markerItemId),
                count: obj.count,
                isChoice: false,
                kindLabel,
                tasks: [task.nameKo || task.nameEn],
              });
            }
          } else if (obj.useAnyItemIds.length > 0) {
            const sortedKey = `any:${[...obj.useAnyItemIds].sort().join("|")}`;
            const label = formatChoiceItemsLabel(catalog, obj.useAnyItemIds);
            const cur = bringItemMap.get(sortedKey);
            if (cur) {
              cur.count += obj.count;
              pushUnique(cur.tasks, task.nameKo || task.nameEn);
            } else {
              bringItemMap.set(sortedKey, {
                key: sortedKey,
                label,
                count: obj.count,
                isChoice: obj.useAnyItemIds.length > 1,
                kindLabel,
                tasks: [task.nameKo || task.nameEn],
              });
            }
          } else if (obj.itemIds.length === 1) {
            const iid = obj.itemIds[0];
            const k = `single:${iid}`;
            const cur = bringItemMap.get(k);
            if (cur) {
              cur.count += obj.count;
              pushUnique(cur.tasks, task.nameKo || task.nameEn);
            } else {
              bringItemMap.set(k, {
                key: k,
                label: getItemLabel(catalog, iid),
                count: obj.count,
                isChoice: false,
                kindLabel,
                tasks: [task.nameKo || task.nameEn],
              });
            }
          } else if (obj.itemIds.length > 1) {
            const sortedKey = `any:${[...obj.itemIds].sort().join("|")}`;
            const label = formatChoiceItemsLabel(catalog, obj.itemIds);
            const cur = bringItemMap.get(sortedKey);
            if (cur) {
              cur.count += obj.count;
              pushUnique(cur.tasks, task.nameKo || task.nameEn);
            } else {
              bringItemMap.set(sortedKey, {
                key: sortedKey,
                label,
                count: obj.count,
                isChoice: true,
                kindLabel,
                tasks: [task.nameKo || task.nameEn],
              });
            }
          }
        }
      }

      if (DELIVERY_TYPES.has(obj.type)) {
        const label = obj.questItemId
          ? getQuestItemLabel(catalog, obj.questItemId)
          : obj.itemIds.length > 0
            ? formatChoiceItemsLabel(catalog, obj.itemIds)
            : obj.descriptionKo || obj.descriptionEn;

        const itemKey = obj.questItemId
          ? `qi:${obj.questItemId}`
          : obj.itemIds.length > 0
            ? `it:${[...obj.itemIds].sort().join("|")}`
            : `desc:${obj.id}`;

        const row: BriefingDeliveryItem = {
          key: `${task.id}:${itemKey}`,
          taskId: task.id,
          taskTitle,
          objectiveId: obj.id,
          objType: obj.type,
          label,
          count: obj.count,
          done,
        };
        if (onThisMap) {
          mergeDeliveryRow(taskMapDeliveries, itemKey, row);
        } else if (isGlobal) {
          mergeDeliveryRow(taskGlobalDeliveries, itemKey, row);
        }
      }
    }

    mapDeliveryItems.push(...taskMapDeliveries.values());
    globalDeliveryItems.push(...taskGlobalDeliveries.values());

    if (mapObjectives.length > 0) {
      mapTasks.push({
        task,
        taskTitle,
        traderLabel,
        mapObjectives,
        doneSet,
        totalDoneCount: task.objectives.filter((o) => doneSet.has(o.id)).length,
        otherMapObjectiveCount,
      });
    }
  }

  return {
    bringKeys: Array.from(keyGroupMap.values()),
    bringItems: Array.from(bringItemMap.values()),
    mapTasks,
    mapDeliveryItems,
    globalDeliveryItems,
    checkedFindQuestItemCount,
  };
}

function isNear3d(
  a: [number, number, number],
  b: [number, number, number],
  tol: number
): boolean {
  const dx = a[0] - b[0];
  const dy = a[1] - b[1];
  const dz = a[2] - b[2];
  return dx * dx + dy * dy + dz * dz <= tol * tol;
}

function resolveQuestPinKind(objType: string): QuestPinItem["kind"] {
  switch (objType) {
    case "findQuestItem":
      return "item";
    case "plantQuestItem":
    case "plantItem":
      return "plant";
    case "mark":
      return "mark";
    case "useItem":
      return "use";
    case "shoot":
      return "shoot";
    case "extract":
      return "extract";
    default:
      return "visit";
  }
}

export function buildQuestMapOverlays(
  catalog: QuestCatalog | null,
  progress: QuestProgress,
  mapId: string,
  goalReqs?: GoalRequirements
): { pins: QuestPinItem[]; polygons: QuestPolygonItem[] } {
  const pins: QuestPinItem[] = [];
  const polygons: QuestPolygonItem[] = [];
  if (!catalog || !mapId) return { pins, polygons };

  const hiddenSet = new Set(progress.hiddenTaskIds ?? []);

  for (const task of catalog.tasks) {
    if (hiddenSet.has(task.id)) continue;
    if (progress.taskStatuses[task.id] !== "in_progress") continue;
    if (goalReqs?.filterOnly && !goalReqs.requiredTaskIds.has(task.id)) continue;

    const doneSet = new Set(progress.completedObjectives[task.id] ?? []);
    const taskTitle = formatTaskTitle(task);

    for (const obj of task.objectives) {
      if (doneSet.has(obj.id)) continue;

      const desc = obj.descriptionKo || obj.descriptionEn;
      const keyHint = formatRequiredKeysSummary(catalog, obj.requiredKeys);
      const itemLabel = obj.questItemId
        ? getQuestItemLabel(catalog, obj.questItemId)
        : obj.markerItemId
          ? getItemLabel(catalog, obj.markerItemId)
          : obj.useAnyItemIds.length > 0
            ? formatChoiceItemsLabel(catalog, obj.useAnyItemIds)
            : obj.itemIds.length > 0
              ? formatChoiceItemsLabel(catalog, obj.itemIds)
              : null;

      const placedForObj: [number, number, number][] = [];

      obj.zones.forEach((z, idx) => {
        const zMatches =
          z.mapId === mapId ||
          (z.mapId === null &&
            (obj.maps.includes(mapId) ||
              (obj.maps.length === 0 && task.mapId === mapId)));
        if (!zMatches) return;

        const hasOutline = z.outline.length >= 3;
        if (hasOutline) {
          polygons.push({
            key: `poly_${task.id}_${obj.id}_${idx}`,
            kind:
              obj.type === "shoot"
                ? "shoot"
                : obj.type === "visit"
                  ? "visit"
                  : "other",
            taskTitle,
            objectiveDesc: desc,
            outline: z.outline,
          });
        }

        const skipCenterPin =
          hasOutline && (obj.type === "visit" || obj.type === "shoot");
        if (
          !skipCenterPin &&
          !placedForObj.some((p) => isNear3d(p, z.position, 0.8))
        ) {
          placedForObj.push(z.position);
          pins.push({
            key: `zone_${task.id}_${obj.id}_${idx}`,
            kind: resolveQuestPinKind(obj.type),
            taskId: task.id,
            taskTitle,
            objectiveDesc: desc,
            objectiveType: obj.type,
            itemLabel,
            keyHint,
            pos: z.position,
          });
        }
      });

      for (const pl of obj.possibleLocations) {
        if (pl.mapId !== mapId) continue;
        pl.positions.forEach((pos, idx) => {
          if (!placedForObj.some((p) => isNear3d(p, pos, 0.8))) {
            placedForObj.push(pos);
            pins.push({
              key: `loc_${task.id}_${obj.id}_${idx}`,
              kind: "item",
              taskId: task.id,
              taskTitle,
              objectiveDesc: desc,
              objectiveType: obj.type,
              itemLabel,
              keyHint,
              pos,
            });
          }
        });
      }

      if (obj.type === "extract") {
        obj.extractPositions.forEach((ex, idx) => {
          if (ex.mapId !== mapId) return;
          if (!placedForObj.some((p) => isNear3d(p, ex.pos, 1.0))) {
            placedForObj.push(ex.pos);
            pins.push({
              key: `ext_${task.id}_${obj.id}_${idx}`,
              kind: "extract",
              taskId: task.id,
              taskTitle,
              objectiveDesc: desc,
              objectiveType: obj.type,
              itemLabel: formatBilingual(
                { ko: ex.nameKo, en: ex.nameEn },
                ex.nameEn
              ),
              keyHint,
              pos: ex.pos,
            });
          }
        });
      }
    }
  }

  return { pins, polygons };
}