import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  CompletePrereqsResult,
  GoalConfig,
  ObjectiveToggleResult,
  PlayerFaction,
  QuestCatalog,
  QuestLogSyncResult,
  QuestProgress,
  ResetQuestItemsResult,
} from "../types/quest";
import { formatTaskTitle } from "../utils/questHelpers";

const DEFAULT_PROGRESS: QuestProgress = {
  gameMode: "pve",
  playerLevel: 1,
  playerFaction: "ANY",
  prestigeLevel: 0,
  skills: {},
  prestigeManualDone: [],
  taskStatuses: {},
  completedObjectives: {},
  collectorFoundIds: [],
  hideoutLevels: {},
  hasPrestigeBackup: false,
  goals: {
    kappa: false,
    prestige: false,
    ending: "none",
    filterOnly: false,
  },
  storyDoneIds: [],
  hiddenTaskIds: [],
};

export interface ImportProfilePayload {
  level: number;
  faction: PlayerFaction | null;
  prestigeLevel: number | null;
  skills: Record<string, number>;
  resetProgress: boolean;
}

export function useQuests() {
  const [catalog, setCatalog] = useState<QuestCatalog | null>(null);
  const [progress, setProgress] = useState<QuestProgress>(DEFAULT_PROGRESS);
  const [loading, setLoading] = useState<boolean>(false);
  const [syncingLogs, setSyncingLogs] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string>("");
  const noticeTimerRef = useRef<number | null>(null);

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    if (noticeTimerRef.current !== null) {
      window.clearTimeout(noticeTimerRef.current);
    }
    noticeTimerRef.current = window.setTimeout(() => {
      setNotice("");
      noticeTimerRef.current = null;
    }, 5000);
  }, []);

  const loadCatalog = useCallback(
    async (forceRefresh: boolean) => {
      setLoading(true);
      setError(null);
      try {
        const cat = await invoke<QuestCatalog>("get_quest_catalog", {
          forceRefresh,
        });
        setCatalog(cat);
        if (forceRefresh) {
          showNotice(
            `DB 갱신 완료 (${cat.gameMode === "pve" ? "PvE" : "PvP"} · 퀘스트 ${cat.tasks.length}개)`
          );
        }
      } catch (err) {
        setError(String(err));
      } finally {
        setLoading(false);
      }
    },
    [showNotice]
  );

  const reloadForMode = useCallback(async () => {
    try {
      const p = await invoke<QuestProgress>("get_quest_progress");
      setProgress(p);
    } catch (err) {
      setError(String(err));
    }
    await loadCatalog(false);
  }, [loadCatalog]);

  useEffect(() => {
    let cancelled = false;
    invoke<QuestProgress>("get_quest_progress")
      .then((p) => {
        if (!cancelled) setProgress(p);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      });

    loadCatalog(false);

    return () => {
      cancelled = true;
      if (noticeTimerRef.current !== null) {
        window.clearTimeout(noticeTimerRef.current);
      }
    };
  }, [loadCatalog]);

  const saveProfile = useCallback(
    async (level: number, faction: PlayerFaction) => {
      try {
        const next = await invoke<QuestProgress>("set_player_profile", {
          level,
          faction,
        });
        setProgress(next);
        setError(null);
      } catch (err) {
        setError(String(err));
      }
    },
    []
  );

  const setTaskStatus = useCallback(
    async (taskId: string, status: "none" | "in_progress" | "completed") => {
      try {
        const next = await invoke<QuestProgress>("set_task_status", {
          taskId,
          status,
        });
        setProgress(next);
        setError(null);
      } catch (err) {
        setError(String(err));
      }
    },
    []
  );

  const toggleObjective = useCallback(
    async (taskId: string, objectiveId: string, done: boolean) => {
      try {
        const res = await invoke<ObjectiveToggleResult>("set_objective_done", {
          taskId,
          objectiveId,
          done,
        });
        setProgress(res.progress);
        setError(null);
        if (res.autoCompleted) {
          const task = catalog?.tasks.find((t) => t.id === taskId);
          const title = task ? formatTaskTitle(task) : taskId;
          showNotice(`자동 완료: ${title} (완료 탭에서 복구 가능)`);
        }
      } catch (err) {
        setError(String(err));
      }
    },
    [catalog, showNotice]
  );

  const completePrerequisites = useCallback(
    async (taskId: string) => {
      try {
        const res = await invoke<CompletePrereqsResult>(
          "complete_prerequisites",
          { taskId }
        );
        setProgress(res.progress);
        setError(null);
        showNotice(
          res.completedTaskIds.length > 0
            ? `선행 퀘스트 ${res.completedTaskIds.length}개를 완료 처리했습니다.`
            : "이미 모든 선행 퀘스트가 완료되어 있습니다."
        );
      } catch (err) {
        setError(String(err));
      }
    },
    [showNotice]
  );

  const resetQuestItemsOnMap = useCallback(
    async (mapId: string) => {
      try {
        const res = await invoke<ResetQuestItemsResult>(
          "reset_quest_items_on_map",
          { mapId }
        );
        setProgress(res.progress);
        setError(null);
        showNotice(
          res.resetCount > 0
            ? `사망 초기화: 획득 체크 ${res.resetCount}건을 해제했습니다.`
            : "초기화할 획득 체크가 없습니다."
        );
      } catch (err) {
        setError(String(err));
      }
    },
    [showNotice]
  );

  const syncFromLogs = useCallback(async () => {
    setSyncingLogs(true);
    setError(null);
    try {
      const res = await invoke<QuestLogSyncResult>("scan_quest_logs");
      setProgress(res.progress);
      showNotice(
        `로그 스캔 완료: 파일 ${res.scannedFiles}개 (시작 ${res.matchedStarted} · 완료 ${res.matchedCompleted}) → 신규 반영 ${res.updatedCount}건`
      );
    } catch (err) {
      setError(String(err));
    } finally {
      setSyncingLogs(false);
    }
  }, [showNotice]);

  const setCollectorItem = useCallback(async (itemId: string, found: boolean) => {
    try {
      const next = await invoke<QuestProgress>("set_collector_item", {
        itemId,
        found,
      });
      setProgress(next);
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, []);

  const setHideoutLevel = useCallback(
    async (stationId: string, level: number) => {
      try {
        const next = await invoke<QuestProgress>("set_hideout_level", {
          stationId,
          level,
        });
        setProgress(next);
        setError(null);
      } catch (err) {
        setError(String(err));
      }
    },
    []
  );

  const setPrestigeLevel = useCallback(async (prestigeLevel: number) => {
    try {
      const next = await invoke<QuestProgress>("set_prestige_level", {
        prestigeLevel,
      });
      setProgress(next);
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, []);

  const setPrestigeConditionDone = useCallback(
    async (conditionId: string, done: boolean) => {
      try {
        const next = await invoke<QuestProgress>(
          "set_prestige_condition_done",
          { conditionId, done }
        );
        setProgress(next);
        setError(null);
      } catch (err) {
        setError(String(err));
      }
    },
    []
  );

  const setSkillLevel = useCallback(
    async (skillName: string, level: number) => {
      try {
        const next = await invoke<QuestProgress>("set_skill_level", {
          skillName,
          level,
        });
        setProgress(next);
        setError(null);
      } catch (err) {
        setError(String(err));
      }
    },
    []
  );

  const resetForPrestige = useCallback(
    async (nextPrestigeLevel?: number) => {
      try {
        const next = await invoke<QuestProgress>("reset_for_prestige", {
          nextPrestigeLevel: nextPrestigeLevel ?? null,
        });
        setProgress(next);
        setError(null);
        showNotice(
          `프레스티지 ${next.prestigeLevel} 기준으로 초기화했습니다. (직전 상태 복구 가능)`
        );
      } catch (err) {
        setError(String(err));
      }
    },
    [showNotice]
  );

  const restorePrestigeBackup = useCallback(async () => {
    try {
      const next = await invoke<QuestProgress>("restore_prestige_backup");
      setProgress(next);
      setError(null);
      showNotice("직전 프레스티지 초기화 이전 상태로 복구했습니다.");
    } catch (err) {
      setError(String(err));
    }
  }, [showNotice]);

  const openTarkovDevProfile = useCallback(async (accountId: string) => {
    return invoke<void>("open_tarkov_dev_profile", { accountId });
  }, []);

  const applyImportedProfile = useCallback(
    async (payload: ImportProfilePayload) => {
      try {
        const next = await invoke<QuestProgress>("apply_imported_profile", {
          level: payload.level,
          faction: payload.faction,
          prestigeLevel: payload.prestigeLevel,
          skills: payload.skills,
          resetProgress: payload.resetProgress,
        });
        setProgress(next);
        setError(null);
        showNotice(
          `프로필 반영 완료 (Lv.${next.playerLevel} · ${next.playerFaction} · P${next.prestigeLevel})`
        );
      } catch (err) {
        setError(String(err));
      }
    },
    [showNotice]
  );

  const setGoalConfig = useCallback(async (goals: GoalConfig) => {
    try {
      const next = await invoke<QuestProgress>("set_goal_config", { goals });
      setProgress(next);
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, []);

  const toggleStoryStep = useCallback(
    async (stepId: string, done: boolean) => {
      try {
        const next = await invoke<QuestProgress>("set_story_step_done", {
          stepId,
          done,
        });
        setProgress(next);
        setError(null);
      } catch (err) {
        setError(String(err));
      }
    },
    []
  );

  const setTaskHidden = useCallback(async (taskId: string, hidden: boolean) => {
  try {
    const next = await invoke<QuestProgress>("set_task_hidden", {
      taskId,
      hidden,
    });
    setProgress(next);
    setError(null);
  } catch (err) {
    setError(String(err));
  }
}, []);

  return {
    catalog,
    progress,
    loading,
    syncingLogs,
    error,
    notice,
    refreshCatalog: () => loadCatalog(true),
    reloadForMode,
    saveProfile,
    setTaskStatus,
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
    setTaskHidden,
  };
}