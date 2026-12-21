import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  FeedEvent,
  LoggingStatus,
  MarkerFilters,
  PlayerPosition,
  RaidSnapshot,
  ToastNotice,
} from "../types/raid";

interface RaidMapDetectedPayload {
  mapId: string;
  source: string;
}

interface UseRaidTrackerOptions {
  onMapDetected: (mapId: string, sourceLabel: string) => void;
}

const ALERT_DURATION_MS = 6000;

const DEFAULT_FILTERS: MarkerFilters = {
  boss: true,
  pmc: true,
  blackdiv: true,
  vsrf: true,
  rogue: true,
  raider: true,
  special: true,
  sniper: true,
  scav: false,
  civilian: false,
  btr: true,
  dead: true,
  quest: true,
};

const SPECIAL_SPAWN_TOAST_CATS = new Set([
  "boss",
  "special",
  "blackdiv",
  "vsrf",
  "rogue",
  "raider",
]);

export function useRaidTracker({ onMapDetected }: UseRaidTrackerOptions) {
  const [loggingStatus, setLoggingStatus] = useState<LoggingStatus | null>(null);
  const [raidSnapshot, setRaidSnapshot] = useState<RaidSnapshot | null>(null);
  const [playerPosition, setPlayerPosition] = useState<PlayerPosition | null>(
    null
  );
  const [filters, setFilters] = useState<MarkerFilters>(DEFAULT_FILTERS)
  const [toastEnabled, setToastEnabled] = useState(true);
  const [toasts, setToasts] = useState<ToastNotice[]>([]);
  const [recentDeathProfiles, setRecentDeathProfiles] = useState<string[]>([]);

  const onMapDetectedRef = useRef(onMapDetected);
  onMapDetectedRef.current = onMapDetected;
  const lastRaidKeyRef = useRef<string>("");
  const seenFeedIdsRef = useRef<Set<string>>(new Set());
  const initializedFeedRef = useRef(false);
  const toastEnabledRef = useRef(toastEnabled);
  toastEnabledRef.current = toastEnabled;
  const toastSeqRef = useRef(0);
  const toastTimersRef = useRef<Set<number>>(new Set());
  const deathTimersRef = useRef<Set<number>>(new Set());

  const refreshLoggingStatus = useCallback(() => {
    invoke<LoggingStatus>("get_logging_status")
      .then(setLoggingStatus)
      .catch(console.error);
  }, []);

  const rescanLogs = useCallback(async () => {
    await invoke("rescan_logs").catch(console.error);
  }, []);

  const toggleFilter = useCallback((key: keyof MarkerFilters) => {
    setFilters((prev) => ({ ...prev, [key]: !prev[key] }));
  }, []);

  const toggleToast = useCallback(() => {
    setToastEnabled((v) => !v);
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const markRecentDeaths = (events: FeedEvent[]) => {
      const profiles = events
        .filter((ev) => ev.kind === "death" && ev.id.startsWith("dd_"))
        .map((ev) => ev.id.slice(3))
        .filter(Boolean);
      if (profiles.length === 0) return;

      setRecentDeathProfiles((prev) =>
        Array.from(new Set([...prev, ...profiles]))
      );

      for (const profile of profiles) {
        const timerId = window.setTimeout(() => {
          deathTimersRef.current.delete(timerId);
          setRecentDeathProfiles((prev) => prev.filter((p) => p !== profile));
        }, ALERT_DURATION_MS);
        deathTimersRef.current.add(timerId);
      }
    };

    const pushToasts = (events: FeedEvent[]) => {
      const popupTargets = events.filter(
        (ev) =>
          ev.kind === "death" ||
          ev.kind === "plan" ||
          (ev.kind === "spawn" && SPECIAL_SPAWN_TOAST_CATS.has(ev.category))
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
        }, ALERT_DURATION_MS);
        toastTimersRef.current.add(timerId);
      }
    };

    const handleSnapshot = (snap: RaidSnapshot, fromInitialMount: boolean) => {
      if (disposed) return;
      setRaidSnapshot(snap);

      const prevRaidKey = lastRaidKeyRef.current;
      const raidChanged =
        Boolean(snap.raidKey) && snap.raidKey !== prevRaidKey;
      if (raidChanged) {
        lastRaidKeyRef.current = snap.raidKey;
        seenFeedIdsRef.current.clear();
        setRecentDeathProfiles([]);
        if (prevRaidKey !== "") {
          setPlayerPosition(null);
          invoke("clear_player_position").catch(console.error);
        }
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

      if (snap.raidEnded || newEvents.length === 0) {
        return;
      }

      markRecentDeaths(newEvents);
      if (toastEnabledRef.current) {
        pushToasts(newEvents);
      }
    };

    refreshLoggingStatus();

    invoke<RaidSnapshot | null>("get_raid_snapshot")
      .then((snap) => {
        if (!snap || disposed) return;
        handleSnapshot(snap, true);
        if (snap.mapId && !snap.raidEnded) {
          onMapDetectedRef.current(
            snap.mapId,
            `자동 감지 (${snap.hasAiData ? "PvE 상세 로그" : "레이드 로그"})`
          );
        }
      })
      .catch(console.error);

    invoke<PlayerPosition | null>("get_player_position")
      .then((pos) => {
        if (pos && !disposed) setPlayerPosition(pos);
      })
      .catch(console.error);

    const bind = (promise: Promise<() => void>) => {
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

    bind(
      listen<RaidMapDetectedPayload>("raid-map-detected", (e) => {
        onMapDetectedRef.current(e.payload.mapId, `자동 감지 (${e.payload.source})`);
      })
    );

    bind(
      listen<RaidSnapshot>("raid-state-updated", (e) => {
        handleSnapshot(e.payload, false);
      })
    );

    bind(
      listen<PlayerPosition>("player-position-updated", (e) => {
        if (!disposed) setPlayerPosition(e.payload);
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
      for (const timerId of deathTimersRef.current) {
        window.clearTimeout(timerId);
      }
      deathTimersRef.current.clear();
    };
  }, [refreshLoggingStatus]);

  return {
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
  };
}