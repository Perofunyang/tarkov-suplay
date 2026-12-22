import { useMemo, useState } from "react";
import "./QuestPanel.css";
import { isChapterCompleted, STORY_CHAPTERS } from "../data/storyEndings";
import { MapConfig } from "../types/map";
import {
  PlayerFaction,
  QuestCatalog,
  QuestProgress,
  QuestTask,
} from "../types/quest";
import { GoalRequirements } from "../utils/goalHelpers";
import {
  buildBriefingForMap,
  formatBilingual,
  formatObjectiveTypeKo,
  formatRequiredKeysSummary,
  formatTaskTitle,
  getItemLabel,
  getQuestItemLabel,
  getUnmetPrereqs,
  isTaskAvailable,
  taskMatchesMap,
} from "../utils/questHelpers";
import { invoke } from "@tauri-apps/api/core";

interface QuestPanelProps {
  maps: MapConfig[];
  currentMap: MapConfig | null;
  clickThrough: boolean;
  catalog: QuestCatalog | null;
  progress: QuestProgress;
  goalReqs: GoalRequirements;
  loading: boolean;
  syncingLogs: boolean;
  error: string | null;
  notice: string;
  onRefreshCatalog: () => void;
  onSyncFromLogs: () => void;
  onSaveProfile: (level: number, faction: PlayerFaction) => void;
  onSetTaskStatus: (
    taskId: string,
    status: "none" | "in_progress" | "completed"
  ) => void;
  onSetTaskHidden: (taskId: string, hidden: boolean) => void;
  onToggleObjective: (
    taskId: string,
    objectiveId: string,
    done: boolean
  ) => void;
  onCompletePrerequisites: (taskId: string) => void;
  onResetQuestItemsOnMap: (mapId: string) => void;
}

type SubTab = "briefing" | "manage";
type StatusFilter = "available" | "in_progress" | "completed" | "hidden" | "all";

function formatUpdatedAt(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const hh = String(d.getHours()).padStart(2, "0");
  const min = String(d.getMinutes()).padStart(2, "0");
  return `${mm}/${dd} ${hh}:${min}`;
}

function resolveTaskMapLabel(
  task: QuestTask,
  mapNameById: Record<string, string>
): string {
  const shortName = (id: string) => (mapNameById[id] ?? id).split(" (")[0];
  if (task.mapId) return mapNameById[task.mapId] ?? task.mapId;

  const ids = new Set<string>();
  for (const obj of task.objectives) {
    for (const m of obj.maps) ids.add(m);
    for (const pl of obj.possibleLocations) ids.add(pl.mapId);
    for (const z of obj.zones) {
      if (z.mapId) ids.add(z.mapId);
    }
    for (const ex of obj.extractPositions) ids.add(ex.mapId);
  }
  const list = Array.from(ids);
  if (list.length === 0) return "전체/공용";
  if (list.length <= 2) return list.map(shortName).join(", ");
  return `${list.slice(0, 2).map(shortName).join(", ")} 외 ${list.length - 2}곳`;
}

export function QuestPanel({
  maps,
  currentMap,
  clickThrough,
  catalog,
  progress,
  goalReqs,
  loading,
  syncingLogs,
  error,
  notice,
  onRefreshCatalog,
  onSyncFromLogs,
  onSaveProfile,
  onSetTaskStatus,
  onSetTaskHidden,
  onToggleObjective,
  onCompletePrerequisites,
  onResetQuestItemsOnMap,
}: QuestPanelProps) {
  const [subTab, setSubTab] = useState<SubTab>("briefing");
  const [showGlobalDeliveries, setShowGlobalDeliveries] = useState(false);

  const [query, setQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("available");
  const [traderFilter, setTraderFilter] = useState<string>("ALL");
  const [mapFilter, setMapFilter] = useState<string>("ALL");
  const [kappaOnly, setKappaOnly] = useState(false);
  const [displayLimit, setDisplayLimit] = useState(60);

  const currentMapId = currentMap?.id ?? "";
  const currentMapLabel = currentMap?.nameKo ?? "맵 미선택";

  const hiddenSet = useMemo(
    () => new Set(progress.hiddenTaskIds ?? []),
    [progress.hiddenTaskIds]
  );

  const storyDoneSet = useMemo(
    () => new Set(progress.storyDoneIds ?? []),
    [progress.storyDoneIds]
  );

  const briefing = useMemo(
    () => buildBriefingForMap(catalog, progress, currentMapId, goalReqs),
    [catalog, progress, currentMapId, goalReqs]
  );

  const mapStoryChapters = useMemo(() => {
    if (!currentMapId) return [];
    return STORY_CHAPTERS.filter((ch) => {
      if (!ch.maps.includes(currentMapId)) return false;
      if (isChapterCompleted(ch.id, storyDoneSet)) return false;
      if (
        goalReqs.filterOnly &&
        goalReqs.requiredStoryChapterIds.size > 0 &&
        !goalReqs.requiredStoryChapterIds.has(ch.id)
      ) {
        return false;
      }
      return true;
    });
  }, [currentMapId, storyDoneSet, goalReqs]);

  const traderOptions = useMemo(() => {
    if (!catalog) return [];
    return Object.entries(catalog.traders)
      .map(([id, loc]) => ({ id, label: formatBilingual(loc, id) }))
      .sort((a, b) => a.label.localeCompare(b.label, "ko"));
  }, [catalog]);

  const mapNameById = useMemo(() => {
    const rec: Record<string, string> = {};
    for (const m of maps) rec[m.id] = m.nameKo;
    return rec;
  }, [maps]);

  const filteredTasks = useMemo(() => {
    if (!catalog) return [];
    const q = query.trim().toLowerCase();

    return catalog.tasks.filter((t) => {
      const isHidden = hiddenSet.has(t.id);
      if (statusFilter === "hidden") {
        if (!isHidden) return false;
      } else if (isHidden) {
        return false;
      }

      if (
        statusFilter !== "hidden" &&
        goalReqs.filterOnly &&
        !goalReqs.requiredTaskIds.has(t.id)
      ) {
        return false;
      }
      if (traderFilter !== "ALL" && t.traderId !== traderFilter) return false;
      if (kappaOnly && !t.kappaRequired) return false;

      if (mapFilter === "CURRENT") {
        if (!taskMatchesMap(t, currentMapId)) return false;
      } else if (mapFilter !== "ALL") {
        if (!taskMatchesMap(t, mapFilter)) return false;
      }

      if (q) {
        const traderLoc = catalog.traders[t.traderId];
        const haystack = [
          t.nameKo,
          t.nameEn,
          traderLoc?.ko ?? "",
          traderLoc?.en ?? "",
          ...t.objectives.map((o) => `${o.descriptionKo} ${o.descriptionEn}`),
        ]
          .join(" ")
          .toLowerCase();
        return haystack.includes(q);
      }

      const st = progress.taskStatuses[t.id];
      if (statusFilter === "hidden") return true;
      if (statusFilter === "available") return isTaskAvailable(t, progress);
      if (statusFilter === "in_progress") return st === "in_progress";
      if (statusFilter === "completed") return st === "completed";
      return true;
    });
  }, [
    catalog,
    progress,
    hiddenSet,
    goalReqs,
    query,
    statusFilter,
    traderFilter,
    mapFilter,
    kappaOnly,
    currentMapId,
  ]);

  const visibleTasks = filteredTasks.slice(0, displayLimit);
  const updatedText = catalog ? formatUpdatedAt(catalog.fetchedAtUtc) : "";

  const handleLevelChange = (raw: string) => {
    const parsed = Number.parseInt(raw, 10);
    if (!Number.isFinite(parsed)) return;
    onSaveProfile(Math.max(1, Math.min(100, parsed)), progress.playerFaction);
  };

  const openWiki = (url: string | undefined) => {
    if (!url || !url.startsWith("https://")) return;
    invoke("open_external_url", { url }).catch(console.error);
  };

  return (
    <div className="quest-panel" onPointerDown={(e) => e.stopPropagation()}>
      <div className="quest-panel-top">
        <div className="quest-subtabs">
          <button
            type="button"
            className={`quest-subtab-btn ${subTab === "briefing" ? "active" : ""}`}
            onClick={() => setSubTab("briefing")}
          >
            레이드 전 브리핑 ({briefing.mapTasks.length})
          </button>
          <button
            type="button"
            className={`quest-subtab-btn ${subTab === "manage" ? "active" : ""}`}
            onClick={() => setSubTab("manage")}
          >
            찾기 / 관리
          </button>
        </div>

        {!clickThrough && (
          <div className="quest-profile-bar">
            <span>Lv.</span>
            <input
              type="number"
              min={1}
              max={100}
              className="quest-level-input"
              value={progress.playerLevel}
              onChange={(e) => handleLevelChange(e.target.value)}
            />
            <div className="faction-toggle" title="내 PMC 진영 설정">
              {(["ANY", "USEC", "BEAR"] as PlayerFaction[]).map((fac) => (
                <button
                  key={fac}
                  type="button"
                  className={progress.playerFaction === fac ? "active" : ""}
                  onClick={() => onSaveProfile(progress.playerLevel, fac)}
                >
                  {fac === "ANY" ? "전체" : fac}
                </button>
              ))}
            </div>
          </div>
        )}
      </div>

      {!clickThrough && (
        <div className="quest-db-bar">
          <span style={{ marginRight: "auto" }}>
            모드: {progress.gameMode === "pve" ? "PvE" : "PvP"}
            {hiddenSet.size > 0 ? ` · 숨김 ${hiddenSet.size}` : ""}
          </span>
          <span>{updatedText ? `DB: ${updatedText}` : "DB 미로드"}</span>
          <button
            type="button"
            className="tool-btn quest-db-btn"
            disabled={syncingLogs || !catalog}
            onClick={onSyncFromLogs}
            title="Logs 폴더의 모든 notifications 로그를 스캔해 퀘스트 시작/완료를 반영합니다"
          >
            {syncingLogs ? "스캔 중..." : "로그 스캔"}
          </button>
          <button
            type="button"
            className="tool-btn quest-db-btn"
            disabled={loading}
            onClick={onRefreshCatalog}
            title="tarkov.dev에서 퀘스트/하이드아웃/프레스티지 DB를 다시 내려받습니다 (패치 후 사용)"
          >
            {loading ? "갱신 중..." : "DB 갱신"}
          </button>
        </div>
      )}

      {error && <div className="quest-banner error">{error}</div>}
      {notice && !error && <div className="quest-banner ok">{notice}</div>}

      <div className="quest-panel-body">
        {!catalog && loading && (
          <div className="quest-empty">
            카탈로그를 불러오는 중입니다... (최초 1회 다운로드)
          </div>
        )}

        {catalog && subTab === "briefing" && (
          <>
            <div className="quest-section">
              <div className="quest-section-head">
                <span className="quest-section-title">
                  ① 지참 필수 ({currentMapLabel.split(" (")[0]})
                </span>
              </div>
              {briefing.bringKeys.length === 0 &&
              briefing.bringItems.length === 0 ? (
                <div className="quest-empty">
                  현재 맵의 진행 중 목표에 필요한 열쇠/마커/설치템이 없습니다.
                </div>
              ) : (
                <div className="packing-grid">
                  {briefing.bringKeys.map((kg) => (
                    <div key={kg.keyGroupId} className="packing-row key-row">
                      <div className="packing-main">
                        <span className="packing-label">
                          🔑 {kg.options.map((o) => o.label).join(" / ")}
                        </span>
                        <span className="packing-sub">
                          {kg.tasks.join(", ")}
                        </span>
                      </div>
                      <span className="packing-badge">
                        {kg.options.length > 1 ? "열쇠 택1" : "열쇠"}
                      </span>
                    </div>
                  ))}
                  {briefing.bringItems.map((it) => (
                    <div key={it.key} className="packing-row">
                      <div className="packing-main">
                        <span className="packing-label">{it.label}</span>
                        <span className="packing-sub">
                          {it.kindLabel} · {it.tasks.join(", ")}
                        </span>
                      </div>
                      <span
                        className={`packing-badge ${it.isChoice ? "choice" : ""}`}
                      >
                        {it.isChoice ? `택1 ×${it.count}` : `×${it.count}`}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>

            <div className="quest-section">
              <div className="quest-section-head">
                <span className="quest-section-title">
                  ② 진행 중 퀘스트 ({briefing.mapTasks.length})
                </span>
                {!clickThrough && (
                  <button
                    type="button"
                    className={`tool-btn ${
                      briefing.checkedFindQuestItemCount > 0 ? "warn" : ""
                    }`}
                    disabled={briefing.checkedFindQuestItemCount === 0}
                    onClick={() => onResetQuestItemsOnMap(currentMapId)}
                    title="주운 퀘스트템을 가지고 나오다 사망했을 때, 이 맵의 '획득' 체크만 한 번에 초기화합니다"
                  >
                    사망 초기화 ({briefing.checkedFindQuestItemCount})
                  </button>
                )}
              </div>

              {briefing.mapTasks.length === 0 ? (
                <div className="quest-empty">
                  현재 맵에 진행 중인 퀘스트가 없습니다. [찾기 / 관리]에서 시작할 퀘스트를 추가해 주세요.
                </div>
              ) : (
                briefing.mapTasks.map((entry) => (
                  <div key={entry.task.id} className="quest-card in-progress">
                    <div className="quest-card-head">
                      <div>
                        {entry.task.wikiLink ? (
                          <button
                            type="button"
                            className="quest-title-link"
                            onClick={() => openWiki(entry.task.wikiLink)}
                            title="타르코프 위키 열기"
                          >
                            {entry.taskTitle} ↗
                          </button>
                        ) : (
                          <div className="quest-card-title">
                            {entry.taskTitle}
                          </div>
                        )}
                        <div className="quest-card-meta">
                          <span className="q-pill">{entry.traderLabel}</span>
                          <span className="q-pill">
                            목표 {entry.totalDoneCount}/
                            {entry.task.objectives.length}
                          </span>
                          {entry.otherMapObjectiveCount > 0 && (
                            <span className="q-pill">
                              타 맵 미완료 {entry.otherMapObjectiveCount}개
                            </span>
                          )}
                        </div>
                      </div>
                      {!clickThrough && (
                        <div className="quest-card-actions">
                          <button
                            type="button"
                            className="tool-btn primary"
                            onClick={() =>
                              onSetTaskStatus(entry.task.id, "completed")
                            }
                          >
                            완료
                          </button>
                          <button
                            type="button"
                            className="tool-btn"
                            onClick={() => onSetTaskHidden(entry.task.id, true)}
                            title="완료 처리 없이 브리핑/지도/아이템 합산에서 숨깁니다"
                          >
                            숨김
                          </button>
                          <button
                            type="button"
                            className="tool-btn"
                            onClick={() =>
                              onSetTaskStatus(entry.task.id, "none")
                            }
                          >
                            해제
                          </button>
                        </div>
                      )}
                    </div>

                    <div className="quest-obj-list">
                      {entry.mapObjectives.map((obj) => {
                        const done = entry.doneSet.has(obj.id);
                        const keysText = formatRequiredKeysSummary(
                          catalog,
                          obj.requiredKeys
                        );
                        const subParts: string[] = [];
                        if (obj.count > 1) subParts.push(`수량 ${obj.count}`);
                        if (obj.questItemId) {
                          subParts.push(
                            `퀘스트템: ${getQuestItemLabel(catalog, obj.questItemId)}`
                          );
                        }
                        if (obj.markerItemId) {
                          subParts.push(
                            `필요: ${getItemLabel(catalog, obj.markerItemId)}`
                          );
                        }
                        if (keysText) subParts.push(`열쇠: ${keysText}`);
                        if (obj.targetNames.length > 0) {
                          subParts.push(`대상: ${obj.targetNames.join(", ")}`);
                        }
                        if (obj.type === "extract") {
                          if (obj.exitNameKo || obj.exitNameEn) {
                            const exitLabel = formatBilingual(
                              {
                                ko: obj.exitNameKo ?? "",
                                en: obj.exitNameEn ?? "",
                              },
                              ""
                            );
                            subParts.push(
                              `탈출구: ${exitLabel}${
                                obj.extractPositions.length === 0
                                  ? " (좌표 미매칭)"
                                  : ""
                              }`
                            );
                          }
                          if (obj.exitStatus.length > 0) {
                            subParts.push(obj.exitStatus.join("/"));
                          }
                        }
                        if (obj.optional) subParts.push("선택 목표");

                        return (
                          <label
                            key={obj.id}
                            className={`quest-obj-row ${done ? "done" : ""}`}
                          >
                            <input
                              type="checkbox"
                              checked={done}
                              disabled={clickThrough}
                              onChange={(e) =>
                                onToggleObjective(
                                  entry.task.id,
                                  obj.id,
                                  e.target.checked
                                )
                              }
                            />
                            <div className="quest-obj-content">
                              <span>
                                <span className="quest-obj-type">
                                  {formatObjectiveTypeKo(obj.type)}
                                </span>
                                {obj.descriptionKo || obj.descriptionEn}
                              </span>
                              {subParts.length > 0 && (
                                <span className="quest-obj-sub">
                                  {subParts.join(" · ")}
                                </span>
                              )}
                            </div>
                          </label>
                        );
                      })}
                    </div>
                  </div>
                ))
              )}
            </div>

            {mapStoryChapters.length > 0 && (
              <div className="quest-section">
                <div className="quest-section-head">
                  <span className="quest-section-title">
                    ③ 이 맵 관련 미완료 스토리 챕터 ({mapStoryChapters.length})
                  </span>
                  <span className="q-pill">좌표 미제공</span>
                </div>
                <div className="packing-grid">
                  {mapStoryChapters.map((ch) => {
                    const leftSteps = ch.steps.filter(
                      (s) => !storyDoneSet.has(s.id)
                    );
                    return (
                      <div key={ch.id} className="packing-row">
                        <div className="packing-main">
                          <span className="packing-label">
                            {ch.titleKo} ({ch.titleEn})
                          </span>
                          <span className="packing-sub">
                            {leftSteps.map((s) => s.label).join(" / ")}
                          </span>
                        </div>
                        <span className="packing-badge choice">
                          {ch.category === "main" ? "메인" : "사이드"}
                        </span>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}

            <div className="quest-section">
              <div className="quest-section-head">
                <span className="quest-section-title">
                  ④ 현재 맵 납품·파밍 참고 (인레이드 지참 주의)
                </span>
              </div>
              {briefing.mapDeliveryItems.length === 0 ? (
                <div className="quest-empty">없음</div>
              ) : (
                <div className="packing-grid">
                  {briefing.mapDeliveryItems.map((row) => (
                    <div key={row.key} className="packing-row">
                      <div className="packing-main">
                        <span className="packing-label">{row.label}</span>
                        <span className="packing-sub">
                          {formatObjectiveTypeKo(row.objType)} · {row.taskTitle}
                        </span>
                      </div>
                      <span className="packing-badge">×{row.count}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>

            <div className="quest-section">
              <button
                type="button"
                className="quest-collapse-btn"
                onClick={() => setShowGlobalDeliveries((v) => !v)}
              >
                <span>
                  ⑤ 전체 맵 공용 납품·파밍 ({briefing.globalDeliveryItems.length})
                </span>
                <span>{showGlobalDeliveries ? "접기 ▲" : "펼치기 ▼"}</span>
              </button>
              {showGlobalDeliveries &&
                (briefing.globalDeliveryItems.length === 0 ? (
                  <div className="quest-empty">없음</div>
                ) : (
                  <div className="packing-grid">
                    {briefing.globalDeliveryItems.map((row) => (
                      <div key={row.key} className="packing-row">
                        <div className="packing-main">
                          <span className="packing-label">{row.label}</span>
                          <span className="packing-sub">
                            {formatObjectiveTypeKo(row.objType)} ·{" "}
                            {row.taskTitle}
                          </span>
                        </div>
                        <span className="packing-badge">×{row.count}</span>
                      </div>
                    ))}
                  </div>
                ))}
            </div>
          </>
        )}

        {catalog && subTab === "manage" && (
          <>
            <div className="quest-section">
              <div className="quest-search-bar">
                <input
                  type="text"
                  className="quest-search-input"
                  value={query}
                  onChange={(e) => {
                    setQuery(e.target.value);
                    setDisplayLimit(60);
                  }}
                  placeholder="퀘스트명(한/영), 상인, 목표 검색 (입력 시 '진행 가능' 무시)"
                />

                <div className="quest-filter-row-fixed">
                  {(
                    [
                      ["available", "진행 가능"],
                      ["in_progress", "진행 중"],
                      ["completed", "완료"],
                      ["hidden", "숨김"],
                      ["all", "전체"],
                    ] as [StatusFilter, string][]
                  ).map(([k, label]) => (
                    <button
                      key={k}
                      type="button"
                      className={`filter-chip ${statusFilter === k ? "on" : ""}`}
                      onClick={() => {
                        setStatusFilter(k);
                        setDisplayLimit(60);
                      }}
                    >
                      {label}
                    </button>
                  ))}
                  <span className="quest-result-count">
                    {filteredTasks.length}개
                  </span>
                </div>

                <div className="quest-filter-row-fixed">
                  <select
                    className="quest-filter-select"
                    value={traderFilter}
                    onChange={(e) => setTraderFilter(e.target.value)}
                  >
                    <option value="ALL">전체 상인</option>
                    {traderOptions.map((tr) => (
                      <option key={tr.id} value={tr.id}>
                        {tr.label}
                      </option>
                    ))}
                  </select>

                  <select
                    className="quest-filter-select"
                    value={mapFilter}
                    onChange={(e) => setMapFilter(e.target.value)}
                  >
                    <option value="ALL">전체 맵</option>
                    <option value="CURRENT">
                      현재 맵 ({currentMapLabel.split(" (")[0]})
                    </option>
                    {maps.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.nameKo}
                      </option>
                    ))}
                  </select>

                  <button
                    type="button"
                    className={`filter-chip ${kappaOnly ? "on" : ""}`}
                    onClick={() => setKappaOnly((v) => !v)}
                  >
                    카파만
                  </button>
                </div>
              </div>
            </div>

            {visibleTasks.length === 0 ? (
              <div className="quest-empty">조건에 맞는 퀘스트가 없습니다.</div>
            ) : (
              visibleTasks.map((task) => {
                const status = progress.taskStatuses[task.id];
                const isHidden = hiddenSet.has(task.id);
                const traderLabel = formatBilingual(
                  catalog.traders[task.traderId],
                  task.traderId
                );
                const unmetPrereqs = getUnmetPrereqs(task, progress);
                const mapLabel = resolveTaskMapLabel(task, mapNameById);
                const levelText =
                  task.minPlayerLevel > 0 ? `Lv.${task.minPlayerLevel}` : "Lv.1+";

                return (
                  <div
                    key={task.id}
                    className={`quest-card ${
                      status === "in_progress"
                        ? "in-progress"
                        : status === "completed"
                          ? "completed"
                          : ""
                    }`}
                  >
                    <div className="quest-card-head">
                      <div>
                        {task.wikiLink ? (
                          <button
                            type="button"
                            className="quest-title-link"
                            onClick={() => openWiki(task.wikiLink)}
                            title="타르코프 위키 열기"
                          >
                            {formatTaskTitle(task)} ↗
                          </button>
                        ) : (
                          <div className="quest-card-title">
                            {formatTaskTitle(task)}
                          </div>
                        )}
                        <div className="quest-card-meta">
                          <span className="q-pill">{traderLabel}</span>
                          <span className="q-pill">{mapLabel}</span>
                          <span className="q-pill">{levelText}</span>
                          {task.factionName !== "Any" && (
                            <span className="q-pill faction">
                              {task.factionName}
                            </span>
                          )}
                          {task.kappaRequired && (
                            <span className="q-pill kappa">카파</span>
                          )}
                          {goalReqs.active &&
                            goalReqs.requiredTaskIds.has(task.id) && (
                              <span className="q-pill faction">목표 필수</span>
                            )}
                          {unmetPrereqs.length > 0 &&
                            status !== "completed" &&
                            !isHidden && (
                              <span className="q-pill warn">
                                미완료 선행퀘 {unmetPrereqs.length}
                              </span>
                            )}
                        </div>
                      </div>

                      {!clickThrough && (
                        <div className="quest-card-actions">
                          {isHidden ? (
                            <button
                              type="button"
                              className="tool-btn primary"
                              onClick={() => onSetTaskHidden(task.id, false)}
                            >
                              다시 표시
                            </button>
                          ) : (
                            <>
                              {unmetPrereqs.length > 0 &&
                                status !== "completed" && (
                                  <button
                                    type="button"
                                    className="tool-btn"
                                    onClick={() =>
                                      onCompletePrerequisites(task.id)
                                    }
                                    title="이 퀘스트의 모든 선행 퀘스트를 완료 처리합니다"
                                  >
                                    선행퀘 일괄 완료
                                  </button>
                                )}
                              {status !== "in_progress" && (
                                <button
                                  type="button"
                                  className="tool-btn primary"
                                  onClick={() =>
                                    onSetTaskStatus(task.id, "in_progress")
                                  }
                                >
                                  {status === "completed"
                                    ? "진행 중 복귀"
                                    : "시작"}
                                </button>
                              )}
                              {status !== "completed" && (
                                <button
                                  type="button"
                                  className="tool-btn"
                                  onClick={() =>
                                    onSetTaskStatus(task.id, "completed")
                                  }
                                >
                                  완료
                                </button>
                              )}
                              <button
                                type="button"
                                className="tool-btn"
                                onClick={() => onSetTaskHidden(task.id, true)}
                                title="완료 처리 없이 목록/브리핑/지도에서 숨깁니다"
                              >
                                숨김
                              </button>
                              {status && (
                                <button
                                  type="button"
                                  className="tool-btn"
                                  onClick={() =>
                                    onSetTaskStatus(task.id, "none")
                                  }
                                >
                                  초기화
                                </button>
                              )}
                            </>
                          )}
                        </div>
                      )}
                    </div>
                  </div>
                );
              })
            )}

            {filteredTasks.length > displayLimit && (
              <button
                type="button"
                className="tool-btn"
                onClick={() => setDisplayLimit((n) => n + 60)}
              >
                더 보기 ({filteredTasks.length - displayLimit}개 남음)
              </button>
            )}
          </>
        )}
      </div>
    </div>
  );
}