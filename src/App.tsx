import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { MapViewer } from "./components/MapViewer";
import { RaidHud } from "./components/RaidHud";
import { SettingsModal } from "./components/SettingsModal";
import { MapConfig } from "./types/map";
import {
  FeedEvent,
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
  const [shortcutWarnings, setShortcutWarnings] = useState<string[]>([]);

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

  const mapsRef = useRef<MapConfig[]>([]);
  mapsRef.current = maps;
  const lastRaidKeyRef = useRef<string>("");
  const seenFeedIdsRef = useRef<Set<string>>(new Set());
  const initializedFeedRef = useRef(false);
  const toastEnabledRef = useRef(toastEnabled);
  toastEnabledRef.current = toastEnabled;
  const toastSeqRef = useRef(0);
  const toastTimersRef = useRef<Set<number>>(new Set());
  const compactContainerRef = useRef<HTMLDivElement>(null);

  const resolveMapId = (rawMapId: string, list: MapConfig[]) => {
    const target = list.find(
      (m) => m.id === rawMapId || m.aliases.includes(rawMapId)
    );
    return target ? target.id : rawMapId;
  };

  const pushToasts = (events: FeedEvent[]) => {
    const popupTargets = events.filter(
      (ev) =>
        ev.kind === "death" ||
        ev.kind === "plan" ||
        (ev.kind === "spawn" &&
          (ev.category === "boss" || ev.category === "special"))
    );
    if (popupTargets.length === 0) return;

    const priority = (ev: FeedEvent) =>
      ev.kind === "death" ? 0 : ev.category === "boss" || ev.kind === "plan" ? 1 : 2;
    const ordered = [...popupTargets]
      .sort((a, b) => priority(a) - priority(b))
      .slice(0, 4);

    const created: ToastNotice[] = ordered.map((ev) => {
      toastSeqRef.current += 1;
      return {
        id: `${ev.id}_${toastSeqRef.current}`,
        kind: ev.kind,
        category: ev.category,
        text: ev.text,
        time: ev.time,
        killedByMe: ev.killedByMe,
      };
    });

    setToasts((prev) => [...created, ...prev].slice(0, 4));

    for (const item of created) {
      const timerId = window.setTimeout(() => {
        toastTimersRef.current.delete(timerId);
        setToasts((prev) => prev.filter((t) => t.id !== item.id));
      }, 4500);
      toastTimersRef.current.add(timerId);
    }
  };

  const handleSnapshot = (snap: RaidSnapshot, fromInitialMount: boolean) => {
    setRaidSnapshot(snap);

    const raidChanged =
      Boolean(snap.raidKey) && snap.raidKey !== lastRaidKeyRef.current;
    if (raidChanged) {
      lastRaidKeyRef.current = snap.raidKey;
      seenFeedIdsRef.current.clear();
    }

    if (snap.feed.length === 0) {
      seenFeedIdsRef.current.clear();
      initializedFeedRef.current = true;
      return;
    }

    const newEvents = snap.feed.filter(
      (ev) => !seenFeedIdsRef.current.has(ev.id)
    );
    for (const ev of snap.feed) {
      seenFeedIdsRef.current.add(ev.id);
    }

    if (fromInitialMount || !initializedFeedRef.current) {
      initializedFeedRef.current = true;
      return;
    }

    if (!toastEnabledRef.current || snap.raidEnded || newEvents.length === 0) {
      return;
    }

    pushToasts(newEvents);
  };

  const refreshLoggingStatus = () => {
    invoke<LoggingStatus>("get_logging_status")
      .then(setLoggingStatus)
      .catch(console.error);
  };

  useEffect(() => {
    setLoading(true);
    invoke<MapConfig[]>("get_map_configs")
      .then((list) => {
        mapsRef.current = list;
        setMaps(list);
        if (list.length > 0) {
          setSelectedMapId((prev) => {
            const matched = list.find(
              (m) => m.id === prev || m.aliases.includes(prev)
            );
            return matched ? matched.id : list[0].id;
          });
        }
        setError(null);
      })
      .catch((err) => setError(`맵 설정 로드 실패: ${err}`))
      .finally(() => setLoading(false));

    refreshLoggingStatus();
    invoke<string[]>("get_shortcut_warnings")
      .then(setShortcutWarnings)
      .catch(console.error);

    invoke<RaidSnapshot | null>("get_raid_snapshot")
      .then((snap) => {
        if (!snap) return;
        handleSnapshot(snap, true);
        if (snap.mapId && !snap.raidEnded) {
          setSelectedMapId(resolveMapId(snap.mapId, mapsRef.current));
          setMapSourceMode(
            `자동 감지 (${snap.hasAiData ? "PvE 상세 로그" : "레이드 로그"})`
          );
        }
      })
      .catch(console.error);
  }, []);

  const currentMap = useMemo(
    () => maps.find((m) => m.id === selectedMapId) ?? null,
    [maps, selectedMapId]
  );

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const bindListener = (promise: Promise<() => void>) => {
      promise
        .then((unlisten) => {
          if (disposed) {
            unlisten();
          } else {
            unlisteners.push(unlisten);
          }
        })
        .catch(console.error);
    };

    bindListener(
      listen<boolean>("overlay-click-through", (e) => {
        setClickThrough(e.payload);
        if (e.payload) setShowSettings(false);
      })
    );

    bindListener(
      listen<boolean>("overlay-compact-mode", (e) => {
        setCompactMode(e.payload);
        if (e.payload) setShowSettings(false);
      })
    );

    bindListener(
      listen<RaidMapDetectedPayload>("raid-map-detected", (e) => {
        setSelectedMapId(resolveMapId(e.payload.mapId, mapsRef.current));
        setMapSourceMode(`자동 감지 (${e.payload.source})`);
      })
    );

    bindListener(
      listen<RaidSnapshot>("raid-state-updated", (e) => {
        handleSnapshot(e.payload, false);
      })
    );

    return () => {
      disposed = true;
      for (const fn of unlisteners) {
        fn();
      }
      for (const timerId of toastTimersRef.current) {
        window.clearTimeout(timerId);
      }
      toastTimersRef.current.clear();
    };
  }, []);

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
        <span>TARKOV SUPLAY · {currentMap?.nameKo ?? selectedMapId}</span>
        <span>
          {compactMode ? "간소 (Alt+M) · " : ""}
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