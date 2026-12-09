import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export function useOverlayWindow(
  resizeDeps: [unknown, unknown] = [null, null]
) {
  const [depA, depB] = resizeDeps;
  const [clickThrough, setClickThrough] = useState(false);
  const [compactMode, setCompactMode] = useState(false);
  const [shortcutWarnings, setShortcutWarnings] = useState<string[]>([]);
  const compactContainerRef = useRef<HTMLDivElement>(null);
  const lastCompactHeightRef = useRef<number>(0);

  const toggleCompact = useCallback(async () => {
    await invoke<boolean>("toggle_compact_mode").catch(console.error);
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    invoke<string[]>("get_shortcut_warnings")
      .then((warnings) => {
        if (!disposed) setShortcutWarnings(warnings);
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
      listen<boolean>("overlay-click-through", (e) => {
        setClickThrough(e.payload);
      })
    );

    bind(
      listen<boolean>("overlay-compact-mode", (e) => {
        setCompactMode(e.payload);
      })
    );

    return () => {
      disposed = true;
      for (const fn of unlisteners) {
        fn();
      }
    };
  }, []);

  useEffect(() => {
    if (!compactMode) {
      lastCompactHeightRef.current = 0;
      return;
    }
    const raf = requestAnimationFrame(() => {
      const el = compactContainerRef.current;
      if (!el) return;
      const h = Math.ceil(el.getBoundingClientRect().height) + 4;
      if (Math.abs(h - lastCompactHeightRef.current) < 1) return;
      lastCompactHeightRef.current = h;
      invoke("set_compact_height", { height: h }).catch(console.error);
    });
    return () => cancelAnimationFrame(raf);
  }, [compactMode, clickThrough, depA, depB]);

  return {
    clickThrough,
    compactMode,
    shortcutWarnings,
    compactContainerRef,
    toggleCompact,
  };
}