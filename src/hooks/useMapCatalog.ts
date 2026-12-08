import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { MapConfig } from "../types/map";

function resolveMapId(rawMapId: string, list: MapConfig[]): string {
  const target = list.find(
    (m) => m.id === rawMapId || m.aliases.includes(rawMapId)
  );
  return target ? target.id : rawMapId;
}

export function useMapCatalog() {
  const [maps, setMaps] = useState<MapConfig[]>([]);
  const [selectedMapId, setSelectedMapId] = useState<string>("customs");
  const [mapSourceMode, setMapSourceMode] = useState<string>("수동 선택");
  const [svgContent, setSvgContent] = useState<string>("");
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);

  const mapsRef = useRef<MapConfig[]>([]);
  mapsRef.current = maps;

  const selectMapManual = useCallback((mapId: string) => {
    setSelectedMapId(mapId);
    setMapSourceMode("수동 선택");
  }, []);

  const applyDetectedMap = useCallback(
    (rawMapId: string, sourceLabel: string) => {
      if (!rawMapId) return;
      setSelectedMapId(resolveMapId(rawMapId, mapsRef.current));
      setMapSourceMode(sourceLabel);
    },
    []
  );

  useEffect(() => {
    let cancelled = false;
    setLoading(true);

    invoke<MapConfig[]>("get_map_configs")
      .then((list) => {
        if (cancelled) return;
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
      .catch((err) => {
        if (!cancelled) setError(`맵 설정 로드 실패: ${err}`);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, []);

  const currentMap = useMemo(
    () => maps.find((m) => m.id === selectedMapId) ?? null,
    [maps, selectedMapId]
  );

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

  return {
    maps,
    selectedMapId,
    mapSourceMode,
    currentMap,
    svgContent,
    loading,
    error,
    selectMapManual,
    applyDetectedMap,
  };
}