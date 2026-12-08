import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { MapViewer } from "./components/MapViewer";
import { RaidHud } from "./components/RaidHud";
import { SettingsModal } from "./components/SettingsModal";
import { MapConfig } from "./types/map";
import {
  LoggingStatus,
  MarkerFilters,
  RaidSnapshot,
  ToastNotice,
} from "./types/raid";
import "./App.css";

interface RaidMapDetectedPayload {
  mapId: string;
  source: string;
}

function App() {
  const [clickThrough, setClickThrough] = useState(false);
  const [compactMode, setCompactMode] = useState(false);
  const [maps, setMaps] = useState<MapConfig[]>([]);
  const [selectedMapId, setSelectedMapId] = useState<string>("customs");
  const [mapSourceMode, setMapSourceMode] = useState<string>("수동 선택");
  const [svgContent, setSvgContent] = useState<string>("");
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);

  const [loggingStatus, setLoggingStatus] = useState<LoggingStatus | null>(null);
  const [raidSnapshot, setRaidSnapshot] = useState<RaidSnapshot | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  const [filters, setFilters] = useState<MarkerFilters>({
    boss: true,
    pmc: true,
    special: true,
    sniper: true,
    scav: false,
    dead: true,
  });

  const [toastEnabled, setToastEnabled] = useState(true);
  const [toasts, setToasts] = useState<ToastNotice[]>([]);
  const seenFeedIdsRef = useRef<Set<string>>(new Set());
  const initializedFeedRef = useRef(false);
  const toastEnabledRef = useRef(toastEnabled);
  toastEnabledRef.current = toastEnabled;
  const compactContainerRef = useRef<HTMLDivElement>(null);

  const refreshLoggingStatus = () => {
    invoke<LoggingStatus>("get_logging_status")
      .then(setLoggingStatus)
      .catch(console.error);
  };

  useEffect(() => {
    setLoading(true);
    invoke<MapConfig[]>("get_map_configs")
      .then((list) => {
        setMaps(list);
        if (list.length > 0 && !list.some((m) => m.id === selectedMapId)) {
          setSelectedMapId(list[0].id);
        }
        setError(null);
      })
      .catch((err) => setError(`맵 설정 로드 실패: ${err}`))
      .finally(() => setLoading(false));

    refreshLoggingStatus();
    invoke<RaidSnapshot | null>("get_raid_snapshot")
      .then((snap) => {
        if (snap) setRaidSnapshot(snap);
      })
      .catch(console.error);
  }, []);

  const currentMap = useMemo(
    () => maps.find((m) => m.id === selectedMapId) ?? null,
    [maps, selectedMapId]
  );

  useEffect(() => {
    const unlistenClick = listen<boolean>("overlay-click-through", (e) => {
      setClickThrough(e.payload);
      if (e.payload) setShowSettings(false);
    });

    const unlistenCompact = listen<boolean>("overlay-compact-mode", (e) => {
      setCompactMode(e.payload);
      if (e.payload) setShowSettings(false);
    });

    const unlistenRaidMap = listen<RaidMapDetectedPayload>("raid-map-detected", (e) => {
      const target = maps.find(
        (m) => m.id === e.payload.mapId || m.aliases.includes(e.payload.mapId)
      );
      setSelectedMapId(target ? target.id : e.payload.mapId);
      setMapSourceMode(`자동 감지 (${e.payload.source})`);
    });

    const unlistenSnapshot = listen<RaidSnapshot>("raid-state-updated", (e) => {
      const snap = e.payload;
      setRaidSnapshot(snap);

      if (snap.feed.length === 0) {
        seenFeedIdsRef.current.clear();
        initializedFeedRef.current = true;
        return;
      }

      const newEvents = snap.feed.filter((ev) => !seenFeedIdsRef.current.has(ev.id));
      for (const ev of snap.feed) {
        seenFeedIdsRef.current.add(ev.id);
      }

      if (!initializedFeedRef.current) {
        initializedFeedRef.current = true;
        return;
      }

      if (!toastEnabledRef.current || newEvents.length === 0 || newEvents.length > 5) {
        return;
      }

      const popupTargets = newEvents.filter(
        (ev) =>
          ev.kind === "death" ||
          ev.kind === "plan" ||
          (ev.kind === "spawn" && (ev.category === "boss" || ev.category === "special"))
      );

      if (popupTargets.length === 0) return;

      const created: ToastNotice[] = popupTargets.map((ev) => ({
        id: `${ev.id}_${Date.now()}`,
        kind: ev.kind,
        category: ev.category,
        text: ev.text,
        time: ev.time,
        killedByMe: ev.killedByMe,
      }));

      setToasts((prev) => [...created, ...prev].slice(0, 4));

      for (const item of created) {
        setTimeout(() => {
          setToasts((prev) => prev.filter((t) => t.id !== item.id));
        }, 4500);
      }
    });

    return () => {
      unlistenClick.then((fn) => fn());
      unlistenCompact.then((fn) => fn());
      unlistenRaidMap.then((fn) => fn());
      unlistenSnapshot.then((fn) => fn());
    };
  }, [maps]);

  // 간소화 모드일 때 내용 높이에 맞춰 창 높이를 자동으로 딱 맞게 조절
  useEffect(() => {
    if (!compactMode) return;
    const raf = requestAnimationFrame(() => {
      const el = compactContainerRef.current;
      if (!el) return;
      const h = Math.ceil(el.getBoundingClientRect().height) + 4;
      invoke("set_compact_height", { height: h }).catch(console.error);
    });
    return () => cancelAnimationFrame(raf);
  }, [compactMode, raidSnapshot, toasts, clickThrough]);

  useEffect(() => {
    if (!currentMap) return;

    if (!currentMap.svgPath) {
      setSvgContent("");
      setLoading(false);
      setError(null);
      return;
    }

    let cancelled = false;
    setLoading(true);
    setError(null);

    invoke<string>("get_map_svg", {
      mapId: currentMap.id,
      svgUrl: currentMap.svgPath,
    })
      .then((svg) => {
        if (!cancelled) setSvgContent(svg);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [currentMap]);

  const visibleMarkers = useMemo(() => {
    if (!raidSnapshot || !currentMap) return [];
    const matchesCurrentMap =
      raidSnapshot.mapId === currentMap.id ||
      currentMap.aliases.includes(raidSnapshot.mapId);
    return matchesCurrentMap ? raidSnapshot.markers : [];
  }, [raidSnapshot, currentMap]);

  const handleToggleFilter = (key: keyof MarkerFilters) => {
    setFilters((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  const handleRescan = async () => {
    await invoke("rescan_logs").catch(console.error);
  };

  const handleToggleCompact = async () => {
    await invoke<boolean>("toggle_compact_mode").catch(console.error);
  };

  const handleOpenSettings = async () => {
    if (compactMode) {
      await handleToggleCompact();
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
      <div className="drag-bar" data-tauri-drag-region>
        <span>TARKOV SUPLAY — {currentMap?.nameKo ?? selectedMapId}</span>
        <span>
          {compactMode ? "간소 (Alt+M)" : ""}
          {compactMode ? " · " : ""}
          {clickThrough ? "플레이 (Alt+O)" : "편집 (Alt+O)"}
        </span>
      </div>

      {!clickThrough && (
        <div className="toolbar">
          {!compactMode && (
            <select
              className="map-select"
              value={selectedMapId}
              onChange={(e) => {
                setSelectedMapId(e.target.value);
                setMapSourceMode("수동 선택");
              }}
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
            onClick={handleToggleCompact}
            title="지도 접고 숫자/킬알람만 보기 (단축키: Alt+M)"
          >
            {compactMode ? "지도 펴기 (Alt+M)" : "간소화"}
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
                onClick={handleRescan}
                title="최신 세션 로그를 처음부터 다시 스캔합니다"
              >
                재스캔
              </button>
            </>
          )}
        </div>
      )}

      {!compactMode && (
        <div className="status-bar">
          <span className={raidSnapshot?.hasAiData ? "badge-auto" : ""}>
            {raidSnapshot ? raidSnapshot.diagnostic : `상태: ${mapSourceMode}`}
            {raidSnapshot?.poolMapId &&
              raidSnapshot.poolMapId !== raidSnapshot.mapId &&
              ` · 변칙 스폰(${raidSnapshot.poolMapId})`}
          </span>
          <span>
            {loggingStatus?.logsDir
              ? loggingStatus.traceReady
                ? "aiData Trace ON"
                : "aiData 미설정"
              : "경로 미지정"}
          </span>
        </div>
      )}

      <RaidHud
        snapshot={raidSnapshot}
        clickThrough={clickThrough}
        compactMode={compactMode}
        filters={filters}
        onToggleFilter={handleToggleFilter}
        toastEnabled={toastEnabled}
        onToggleToast={() => setToastEnabled((v) => !v)}
        toasts={toasts}
      />

      {/* 간소화 모드일 때도 MapViewer를 언마운트하지 않고 숨겨두어, 다시 펼칠 때 층/배율이 그대로 유지됨 */}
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
          markers={visibleMarkers}
          filters={filters}
          toasts={compactMode ? [] : toasts}
        />
      </div>

      {showSettings && !clickThrough && (
        <SettingsModal
          onClose={() => setShowSettings(false)}
          onConfigChanged={() => {
            refreshLoggingStatus();
            handleRescan();
          }}
        />
      )}
    </div>
  );
}

export default App;