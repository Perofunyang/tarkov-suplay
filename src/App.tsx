import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";
import { CollectorPanel } from "./components/CollectorPanel";
import { HideoutPanel } from "./components/HideoutPanel";
import { ItemsPanel } from "./components/ItemsPanel";
import { MapViewer } from "./components/MapViewer";
import { PrestigePanel } from "./components/PrestigePanel";
import { QuestPanel } from "./components/QuestPanel";
import { RaidHud } from "./components/RaidHud";
import { SettingsModal } from "./components/SettingsModal";
import { StoryPanel } from "./components/StoryPanel";
import { ENDING_SPECS } from "./data/storyEndings";
import { useMapCatalog } from "./hooks/useMapCatalog";
import { useOverlayWindow } from "./hooks/useOverlayWindow";
import { useQuests } from "./hooks/useQuests";
import { useRaidTracker } from "./hooks/useRaidTracker";
import { EndingType } from "./types/quest";
import { computeGoalRequirements } from "./utils/goalHelpers";
import { buildQuestMapOverlays } from "./utils/questHelpers";

interface UpdateInfoDto {
  currentVersion: string;
  latestVersion: string;
  releaseUrl: string;
  releaseName: string;
}

type MainTab =
  | "map"
  | "quest"
  | "items"
  | "collector"
  | "hideout"
  | "story"
  | "prestige";

function App() {
  const {
    maps,
    selectedMapId,
    mapSourceMode,
    currentMap,
    currentBtrStops,
    svgContent,
    loading,
    error,
    selectMapManual,
    applyDetectedMap,
  } = useMapCatalog();

  const {
    loggingStatus,
    raidSnapshot,
    playerPosition,
    filters,
    toastEnabled,
    toasts,
    recentDeathProfiles,
    refreshLoggingStatus,
    rescanLogs,
    toggleFilter,
    toggleToast,
  } = useRaidTracker({ onMapDetected: applyDetectedMap });

  const {
    clickThrough,
    compactMode,
    shortcutWarnings,
    compactContainerRef,
    toggleCompact,
  } = useOverlayWindow([raidSnapshot, toasts]);

  const {
    catalog: questCatalog,
    progress: questProgress,
    loading: questLoading,
    syncingLogs,
    error: questError,
    notice: questNotice,
    refreshCatalog,
    reloadForMode,
    saveProfile,
    setTaskStatus,
    setTaskHidden,
    toggleObjective,
    completePrerequisites,
    resetQuestItemsOnMap,
    syncFromLogs,
    setCollectorItem,
    setHideoutLevel,
    setPrestigeLevel,
    setPrestigeConditionDone,
    setSkillLevel,
    resetForPrestige,
    restorePrestigeBackup,
    openTarkovDevProfile,
    applyImportedProfile,
    setGoalConfig,
    toggleStoryStep,
  } = useQuests();

  const [activeTab, setActiveTab] = useState<MainTab>("map");
  const [showSettings, setShowSettings] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfoDto | null>(null);
  const prevRaidEndedRef = useRef<boolean>(false);

  useEffect(() => {
    invoke<UpdateInfoDto | null>("check_app_update")
      .then((info) => {
        if (info) setUpdateInfo(info);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    const curEnded = Boolean(raidSnapshot?.raidEnded);
    const justEnded = curEnded && !prevRaidEndedRef.current;
    prevRaidEndedRef.current = curEnded;
    if (justEnded && questCatalog && !syncingLogs) {
      syncFromLogs();
    }
  }, [raidSnapshot?.raidEnded, questCatalog, syncingLogs, syncFromLogs]);

  useEffect(() => {
    if (clickThrough || compactMode) {
      setShowSettings(false);
    }
  }, [clickThrough, compactMode]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (showSettings) {
        setShowSettings(false);
      } else if (activeTab !== "map") {
        setActiveTab("map");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [showSettings, activeTab]);

  const goalReqs = useMemo(
    () => computeGoalRequirements(questCatalog, questProgress),
    [questCatalog, questProgress]
  );

  const visibleMarkers = useMemo(() => {
    if (!raidSnapshot || !currentMap) return [];
    const matchesCurrentMap =
      raidSnapshot.mapId === currentMap.id ||
      currentMap.aliases.includes(raidSnapshot.mapId);
    return matchesCurrentMap ? raidSnapshot.markers : [];
  }, [raidSnapshot, currentMap]);

  const visiblePlayerPosition = useMemo(() => {
    if (!playerPosition || !currentMap) return null;
    if (
      raidSnapshot?.mapId &&
      raidSnapshot.mapId !== currentMap.id &&
      !currentMap.aliases.includes(raidSnapshot.mapId)
    ) {
      return null;
    }
    return playerPosition;
  }, [playerPosition, currentMap, raidSnapshot]);

  const questOverlays = useMemo(
    () =>
      buildQuestMapOverlays(
        questCatalog,
        questProgress,
        currentMap?.id ?? "",
        goalReqs
      ),
    [questCatalog, questProgress, currentMap?.id, goalReqs]
  );

  const hasQuestPins =
    questOverlays.pins.length > 0 || questOverlays.polygons.length > 0;
  const questOverlayCount =
    questOverlays.pins.length + questOverlays.polygons.length;

  const isActiveScavRaid = Boolean(
    raidSnapshot && raidSnapshot.isScavRaid && !raidSnapshot.raidEnded
  );

  const isSolidPanel = !compactMode && activeTab !== "map";
  const maxPrestigeNum =
    questCatalog?.prestige.reduce((m, p) => Math.max(m, p.prestigeLevel), 0) ||
    6;
  const nextPrestigeNum =
    goalReqs.nextPrestigeLevel ??
    Math.min(maxPrestigeNum, questProgress.prestigeLevel + 1);

  const handleOpenSettings = async () => {
    if (compactMode) {
      await toggleCompact();
    }
    setShowSettings(true);
  };

  const handleRescanAll = () => {
    rescanLogs();
    if (questCatalog) {
      syncFromLogs();
    }
  };

  const handleCloseApp = () => {
    invoke("close_app").catch(console.error);
  };

  return (
    <div
      ref={compactContainerRef}
      className={`overlay-container ${clickThrough ? "play-mode" : "edit-mode"} ${
        compactMode ? "compact-mode" : ""
      } ${isSolidPanel ? "solid-panel" : ""}`}
    >
      {!clickThrough && (
        <div className="toolbar" data-tauri-drag-region>
          <span
            className="drag-grip"
            data-tauri-drag-region
            title="상단 바 빈 공간이나 여기를 드래그하여 창 이동"
          >
            <span>⋮⋮</span>
          </span>

          {!compactMode && (
            <select
              className="map-select"
              value={selectedMapId}
              onChange={(e) => selectMapManual(e.target.value)}
            >
              {maps.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.nameKo}
                </option>
              ))}
            </select>
          )}

          <button
            className={`tool-btn ${compactMode ? "primary" : ""}`}
            onClick={toggleCompact}
            title="지도 접고 숫자/킬알람만 보기 (단축키: Alt+M)"
          >
            {compactMode ? "지도 열기 (Alt+M)" : "간소화"}
          </button>

          {!compactMode && (
            <>
              <button
                className={`tool-btn ${
                  loggingStatus && !loggingStatus.traceReady ? "warn" : ""
                }`}
                onClick={handleOpenSettings}
                title={
                  loggingStatus?.traceReady
                    ? "설정 (Trace ON)"
                    : "타르코프 설치 폴더 및 상세 AI 로그(Logging.config) 설정"
                }
              >
                설정
              </button>

              <button
                className="tool-btn"
                onClick={handleRescanAll}
                title="최신 레이드 로그와 퀘스트 진행 현황을 함께 다시 스캔합니다"
              >
                재스캔
              </button>
            </>
          )}

          <button
            className="tool-btn close-btn"
            onClick={handleCloseApp}
            title="오버레이 종료 (숨기기/보이기는 Alt+H)"
          >
            ✕
          </button>
        </div>
      )}

      {updateInfo && !clickThrough && !compactMode && (
        <div className="update-bar" onPointerDown={(e) => e.stopPropagation()}>
          <span>
            새 버전 v{updateInfo.latestVersion} (현재 v
            {updateInfo.currentVersion})
          </span>
          <div className="update-bar-actions">
            <button
              type="button"
              className="tool-btn primary"
              onClick={() =>
                invoke("open_external_url", {
                  url: updateInfo.releaseUrl,
                }).catch(console.error)
              }
            >
              받기
            </button>
            <button
              type="button"
              className="tool-btn"
              onClick={() => setUpdateInfo(null)}
              title="이번 실행 동안 숨기기"
            >
              ✕
            </button>
          </div>
        </div>
      )}

      {!clickThrough && !compactMode && (
        <div className="tab-bar" data-tauri-drag-region>
          <button
            type="button"
            className={`main-tab-btn ${activeTab === "map" ? "active" : ""}`}
            onClick={() => setActiveTab("map")}
          >
            지도
          </button>
          <button
            type="button"
            className={`main-tab-btn ${activeTab === "quest" ? "active" : ""}`}
            onClick={() => setActiveTab("quest")}
          >
            퀘스트{hasQuestPins ? ` (${questOverlayCount})` : ""}
          </button>
          <button
            type="button"
            className={`main-tab-btn ${activeTab === "items" ? "active" : ""}`}
            onClick={() => setActiveTab("items")}
          >
            아이템
          </button>
          <button
            type="button"
            className={`main-tab-btn ${activeTab === "collector" ? "active" : ""}`}
            onClick={() => setActiveTab("collector")}
          >
            카파템
          </button>
          <button
            type="button"
            className={`main-tab-btn ${activeTab === "hideout" ? "active" : ""}`}
            onClick={() => setActiveTab("hideout")}
          >
            하이드아웃
          </button>
          <button
            type="button"
            className={`main-tab-btn ${activeTab === "story" ? "active" : ""}`}
            onClick={() => setActiveTab("story")}
          >
            스토리
          </button>
          <button
            type="button"
            className={`main-tab-btn ${activeTab === "prestige" ? "active" : ""}`}
            onClick={() => setActiveTab("prestige")}
          >
            프레스티지
          </button>
          <div className="tab-bar-spacer" data-tauri-drag-region />
        </div>
      )}

      {!clickThrough && !compactMode && activeTab !== "map" && (
        <div className="goal-bar" onPointerDown={(e) => e.stopPropagation()}>
          <span className="goal-bar-label">목표:</span>
          <button
            type="button"
            className={`filter-chip ${questProgress.goals.kappa ? "on" : ""}`}
            onClick={() =>
              setGoalConfig({
                ...questProgress.goals,
                kappa: !questProgress.goals.kappa,
              })
            }
          >
            카파
          </button>
          <button
            type="button"
            className={`filter-chip ${questProgress.goals.prestige ? "on" : ""}`}
            onClick={() =>
              setGoalConfig({
                ...questProgress.goals,
                prestige: !questProgress.goals.prestige,
              })
            }
          >
            P{nextPrestigeNum}
          </button>
          <select
            className="goal-ending-select"
            value={questProgress.goals.ending}
            onChange={(e) =>
              setGoalConfig({
                ...questProgress.goals,
                ending: e.target.value as EndingType,
              })
            }
          >
            <option value="none">엔딩 없음</option>
            {ENDING_SPECS.map((ed) => (
              <option key={ed.id} value={ed.id}>
                {ed.titleKo}
              </option>
            ))}
          </select>
          <button
            type="button"
            disabled={!goalReqs.active}
            className={`filter-chip goal-chip-right ${
              questProgress.goals.filterOnly && goalReqs.active ? "on" : ""
            }`}
            onClick={() =>
              setGoalConfig({
                ...questProgress.goals,
                filterOnly: !questProgress.goals.filterOnly,
              })
            }
            title="체크한 목표(카파/프레스티지/엔딩)에 필요한 퀘스트·아이템·시설·핀만 표시합니다"
          >
            목표만
          </button>
        </div>
      )}

      {!compactMode &&
        (shortcutWarnings.length > 0 ||
          (activeTab === "map" && !clickThrough)) && (
          <div className="status-bar">
            {shortcutWarnings.length > 0 ? (
              <span className="warn-text">
                단축키 충돌 ({shortcutWarnings.join(", ")})
              </span>
            ) : (
              <span className={raidSnapshot?.hasAiData ? "badge-auto" : ""}>
                {questNotice
                  ? questNotice
                  : raidSnapshot
                    ? raidSnapshot.diagnostic
                    : `상태: ${mapSourceMode}`}
                {!questNotice &&
                  raidSnapshot?.poolMapId &&
                  raidSnapshot.poolMapId !== raidSnapshot.mapId &&
                  ` · 변칙 스폰(${raidSnapshot.poolMapId})`}
                {!questNotice && isActiveScavRaid && " · 스캐브 (퀘스트 숨김)"}
              </span>
            )}
            {!clickThrough && (
              <span>
                {loggingStatus?.logsDir
                  ? loggingStatus.traceReady
                    ? "aiData Trace ON"
                    : "aiData 미설정"
                  : "경로 미지정"}
              </span>
            )}
          </div>
        )}

      {(compactMode || activeTab === "map") && (
        <RaidHud
          snapshot={raidSnapshot}
          hasQuestPins={!isActiveScavRaid && hasQuestPins}
          clickThrough={clickThrough}
          compactMode={compactMode}
          filters={filters}
          onToggleFilter={toggleFilter}
          toastEnabled={toastEnabled}
          onToggleToast={toggleToast}
          toasts={toasts}
        />
      )}

      {!compactMode && activeTab === "quest" && (
        <QuestPanel
          maps={maps}
          currentMap={currentMap}
          clickThrough={clickThrough}
          catalog={questCatalog}
          progress={questProgress}
          goalReqs={goalReqs}
          loading={questLoading}
          syncingLogs={syncingLogs}
          error={questError}
          notice={questNotice}
          onRefreshCatalog={refreshCatalog}
          onSyncFromLogs={syncFromLogs}
          onSaveProfile={saveProfile}
          onSetTaskStatus={setTaskStatus}
          onSetTaskHidden={setTaskHidden}
          onToggleObjective={toggleObjective}
          onCompletePrerequisites={completePrerequisites}
          onResetQuestItemsOnMap={resetQuestItemsOnMap}
        />
      )}

      {!compactMode && activeTab === "items" && (
        <ItemsPanel
          catalog={questCatalog}
          progress={questProgress}
          goalReqs={goalReqs}
          error={questError}
        />
      )}

      {!compactMode && activeTab === "collector" && (
        <CollectorPanel
          catalog={questCatalog}
          progress={questProgress}
          clickThrough={clickThrough}
          error={questError}
          onToggleItem={setCollectorItem}
        />
      )}

      {!compactMode && activeTab === "hideout" && (
        <HideoutPanel
          catalog={questCatalog}
          progress={questProgress}
          goalReqs={goalReqs}
          clickThrough={clickThrough}
          error={questError}
          onSetHideoutLevel={setHideoutLevel}
        />
      )}

      {!compactMode && activeTab === "story" && (
        <StoryPanel
          maps={maps}
          progress={questProgress}
          goalReqs={goalReqs}
          clickThrough={clickThrough}
          error={questError}
          onSetGoalConfig={setGoalConfig}
          onToggleStoryStep={toggleStoryStep}
        />
      )}

      {!compactMode && activeTab === "prestige" && (
        <PrestigePanel
          catalog={questCatalog}
          progress={questProgress}
          clickThrough={clickThrough}
          error={questError}
          notice={questNotice}
          onSetPrestigeLevel={setPrestigeLevel}
          onToggleCondition={setPrestigeConditionDone}
          onSetSkillLevel={setSkillLevel}
          onOpenProfilePage={openTarkovDevProfile}
          onApplyImportedProfile={applyImportedProfile}
          onResetForPrestige={() => resetForPrestige()}
          onRestorePrestigeBackup={restorePrestigeBackup}
        />
      )}

      <div
        style={{
          display: compactMode || activeTab !== "map" ? "none" : "flex",
          flex: 1,
          minHeight: 0,
          flexDirection: "column",
        }}
      >
        <MapViewer
          mapConfig={currentMap}
          svgContent={svgContent}
          loading={loading}
          error={error}
          clickThrough={clickThrough}
          markers={compactMode ? [] : visibleMarkers}
          recentDeathProfiles={compactMode ? [] : recentDeathProfiles}
          playerPosition={compactMode ? null : visiblePlayerPosition}
          btr={compactMode ? null : (raidSnapshot?.btr ?? null)}
          btrStops={currentBtrStops}
          questPins={compactMode || isActiveScavRaid ? [] : questOverlays.pins}
          questPolygons={
            compactMode || isActiveScavRaid ? [] : questOverlays.polygons
          }
          filters={filters}
          toasts={compactMode ? [] : toasts}
        />
      </div>

      {showSettings && !clickThrough && (
        <SettingsModal
          onClose={() => setShowSettings(false)}
          onConfigChanged={() => {
            refreshLoggingStatus();
            rescanLogs();
          }}
          onGameModeChanged={reloadForMode}
        />
      )}
    </div>
  );
}

export default App;