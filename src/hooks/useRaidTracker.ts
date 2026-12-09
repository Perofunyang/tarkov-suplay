import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  FeedEvent,
  LoggingStatus,
  MarkerFilters,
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

export function useRaidTracker({ onMapDetected }: UseRaidTrackerOptions) {
  const [loggingStatus, setLoggingStatus] = useState<LoggingStatus | null>(null);
  const [raidSnapshot, setRaidSnapshot] = useState<RaidSnapshot | null>(null);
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

  const onMapDetectedRef = useRef(onMapDetected);
  onMapDetectedRef.current = onMapDetected;
  const lastRaidKeyRef = useRef<string>("");
  const seenFeedIdsRef = useRef<Set<string>>(new Set());
  const initializedFeedRef = useRef(false);
  const toastEnabledRef = useRef(toastEnabled);
  toastEnabledRef.current = toastEnabled;
  const toastSeqRef = useRef(0);
  const toastTimersRef = useRef<Set<number>>(new Set());

  const refreshLoggingStatus = useCallback(() => {
    invoke<LoggingStatus>("get_logging_status")
      .then(setLoggingStatus)
      .catch(console.error);
  }, []);

  const rescanLogs = useCallback(async () => {
    await invoke("rescan_logs").catch(console.error);
  }, []);

  const selectBtrSpawnSide = useCallback(
    async (raidKey: string, side: "west" | "east" | "auto") => {
      await invoke("set_btr_spawn_side", { raidKey, side }).catch(console.error);
    },
    []
  );

  const toggleFilter = useCallback((key: keyof MarkerFilters) => {
    setFilters((prev) => ({ ...prev, [key]: !prev[key] }));
  }, []);

  const toggleToast = useCallback(() => {
    setToastEnabled((v) => !v);
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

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
      if (disposed) return;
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
  }, [refreshLoggingStatus]);

  return {
    loggingStatus,
    raidSnapshot,
    filters,
    toastEnabled,
    toasts,
    refreshLoggingStatus,
    rescanLogs,
    selectBtrSpawnSide,
    toggleFilter,
    toggleToast,
  };
}