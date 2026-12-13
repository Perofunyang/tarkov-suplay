import { useEffect, useMemo, useState } from "react";
import "./App.css";
import { MapViewer } from "./components/MapViewer";
import { RaidHud } from "./components/RaidHud";
import { SettingsModal } from "./components/SettingsModal";
import { useMapCatalog } from "./hooks/useMapCatalog";
import { useOverlayWindow } from "./hooks/useOverlayWindow";
import { useRaidTracker } from "./hooks/useRaidTracker";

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

  const [showSettings, setShowSettings] = useState(false);

  useEffect(() => {
    if (clickThrough || compactMode) {
      setShowSettings(false);
    }
  }, [clickThrough, compactMode]);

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

  const handleOpenSettings = async () => {
    if (compactMode) {
      await toggleCompact();
    }
    setShowSettings(true);
  };

  return (
    <div
      ref={compactContainerRef}
      className={`overlay-container ${clickThrough ? "play-mode" : "edit-mode"} ${
        compactMode ? "compact-mode" : ""
      }`}
    >
      {!clickThrough && (
        <div className="toolbar">
          <span
            className="drag-grip"
            data-tauri-drag-region
            title="여기를 드래그하여 창 이동"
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
                title="타르코프 설치 폴더 및 상세 AI 로그(Logging.config) 설정"
              >
                {loggingStatus?.traceReady ? "설정 (Trace ON)" : "설정 / Trace 켜기"}
              </button>

              <button
                className="tool-btn"
                onClick={rescanLogs}
                title="최신 세션 로그를 처음부터 다시 스캔합니다"
              >
                재스캔
              </button>
            </>
          )}
        </div>
      )}

      {!compactMode && (!clickThrough || shortcutWarnings.length > 0) && (
        <div className="status-bar">
          {shortcutWarnings.length > 0 ? (
            <span className="warn-text">
              단축키 충돌 ({shortcutWarnings.join(", ")})
            </span>
          ) : (
            <span className={raidSnapshot?.hasAiData ? "badge-auto" : ""}>
              {raidSnapshot ? raidSnapshot.diagnostic : `상태: ${mapSourceMode}`}
              {raidSnapshot?.poolMapId &&
                raidSnapshot.poolMapId !== raidSnapshot.mapId &&
                ` · 변칙 스폰(${raidSnapshot.poolMapId})`}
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

      <RaidHud
        snapshot={raidSnapshot}
        clickThrough={clickThrough}
        compactMode={compactMode}
        filters={filters}
        onToggleFilter={toggleFilter}
        toastEnabled={toastEnabled}
        onToggleToast={toggleToast}
        toasts={toasts}
      />

      <div
        style={{
          display: compactMode ? "none" : "flex",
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
        />
      )}
    </div>
  );
}

export default App;