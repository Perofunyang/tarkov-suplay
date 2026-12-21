import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import "./SettingsModal.css";
import { GameMode } from "../types/quest";
import { AppConfigDto, LoggingStatus } from "../types/raid";

interface SettingsModalProps {
  onClose: () => void;
  onConfigChanged: () => void;
  onGameModeChanged: () => void;
}

export function SettingsModal({
  onClose,
  onConfigChanged,
  onGameModeChanged,
}: SettingsModalProps) {
  const [status, setStatus] = useState<LoggingStatus | null>(null);
  const [appConfig, setAppConfig] = useState<AppConfigDto | null>(null);
  const [discovered, setDiscovered] = useState<string[]>([]);
  const [message, setMessage] = useState<string>("");
  const [isError, setIsError] = useState<boolean>(false);
  const [busy, setBusy] = useState<boolean>(false);

  const refresh = async () => {
    try {
      const [s, cfg] = await Promise.all([
        invoke<LoggingStatus>("get_logging_status"),
        invoke<AppConfigDto>("get_app_config"),
      ]);
      setStatus(s);
      setAppConfig(cfg);
    } catch (err) {
      setIsError(true);
      setMessage(String(err));
    }
  };

  useEffect(() => {
    refresh();
    invoke<string[]>("discover_game_paths").then(setDiscovered).catch(() => {});
  }, []);

  const handleSelectFolder = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "EscapeFromTarkov.exe가 있는 타르코프 설치 폴더를 선택하세요",
    });
    if (typeof selected === "string") {
      try {
        await invoke("set_game_or_logs_dir", { path: selected });
        setIsError(false);
        setMessage("폴더를 저장했습니다.");
        await refresh();
        onConfigChanged();
      } catch (err) {
        setIsError(true);
        setMessage(String(err));
      }
    }
  };

  const handleSelectScreenshotsFolder = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "타르코프 Screenshots 폴더를 선택하세요",
    });
    if (typeof selected === "string") {
      try {
        const cfg = await invoke<AppConfigDto>("set_screenshots_dir", {
          path: selected,
        });
        setAppConfig(cfg);
        setIsError(false);
        setMessage("스크린샷 폴더를 저장했습니다.");
      } catch (err) {
        setIsError(true);
        setMessage(String(err));
      }
    }
  };

  const handleToggleAutoDelete = async (enabled: boolean) => {
    try {
      const cfg = await invoke<AppConfigDto>("set_auto_delete_screenshots", {
        enabled,
      });
      setAppConfig(cfg);
      setIsError(false);
    } catch (err) {
      setIsError(true);
      setMessage(String(err));
    }
  };

  const handleSetGameMode = async (mode: GameMode) => {
    try {
      const cfg = await invoke<AppConfigDto>("set_game_mode", { mode });
      setAppConfig(cfg);
      setIsError(false);
      setMessage(
        `게임 모드를 ${mode === "pve" ? "PvE" : "PvP"}(으)로 전환했습니다. (진행도 별도 보관)`
      );
      onGameModeChanged();
    } catch (err) {
      setIsError(true);
      setMessage(String(err));
    }
  };

  const handlePickCandidate = async (path: string) => {
    try {
      await invoke("set_game_or_logs_dir", { path });
      setIsError(false);
      setMessage("설치 폴더를 선택했습니다.");
      await refresh();
      onConfigChanged();
    } catch (err) {
      setIsError(true);
      setMessage(String(err));
    }
  };

  const runAction = async (cmd: string) => {
    setBusy(true);
    setMessage("");
    try {
      const res = await invoke<string>(cmd);
      setIsError(false);
      setMessage(res);
      await refresh();
      onConfigChanged();
    } catch (err) {
      setIsError(true);
      setMessage(String(err));
    } finally {
      setBusy(false);
    }
  };

  const curMode: GameMode = appConfig?.gameMode === "regular" ? "regular" : "pve";

  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.stopPropagation()}>
      <div className="modal-card">
        <div className="modal-header">
          <span>설정 · 게임 연결</span>
          <button type="button" className="modal-close" onClick={onClose}>
            ✕
          </button>
        </div>

        <div className="modal-body">
          <div className="setting-section">
            <div className="setting-label">게임 모드 (PvE / PvP)</div>
            <div className="setting-actions">
              <button
                type="button"
                className={`tool-btn ${curMode === "pve" ? "primary" : ""}`}
                onClick={() => handleSetGameMode("pve")}
              >
                PvE (기본)
              </button>
              <button
                type="button"
                className={`tool-btn ${curMode === "regular" ? "primary" : ""}`}
                onClick={() => handleSetGameMode("regular")}
              >
                PvP
              </button>
            </div>
            <div className="setting-hint">
              모드별로 퀘스트/카파템/하이드아웃/프레스티지 진행도가 DB에 따로 저장됩니다.
            </div>
          </div>

          <div className="setting-section">
            <div className="setting-label">타르코프 설치 폴더</div>
            <div className="setting-path">
              {status?.gameRoot ?? status?.logsDir ?? "지정되지 않음"}
            </div>
            <div className="setting-actions">
              <button type="button" className="tool-btn" onClick={handleSelectFolder}>
                폴더 직접 선택
              </button>
              <button
                type="button"
                className="tool-btn"
                onClick={() =>
                  invoke<string[]>("discover_game_paths").then(setDiscovered)
                }
              >
                자동 재탐색
              </button>
            </div>
            {discovered.length > 0 && (
              <div className="candidate-list">
                {discovered.map((p) => (
                  <button
                    key={p}
                    type="button"
                    className={`candidate-chip ${status?.gameRoot === p ? "active" : ""}`}
                    onClick={() => handlePickCandidate(p)}
                  >
                    {p}
                  </button>
                ))}
              </div>
            )}
          </div>

          <div className="setting-section">
            <div className="setting-label">
              Logging.config 상세 AI 로그 (aiData)
            </div>
            <div className="setting-meta">
              <span>
                현재 상태:{" "}
                <strong className={status?.traceReady ? "ok-text" : "warn-text"}>
                  {!status?.hasLoggingConfig
                    ? "Logging.config 없음"
                    : status.traceReady
                      ? `활성화 (${status.aiDataLevel})`
                      : `비활성 (${status.aiDataLevel ?? "알 수 없음"})`}
                </strong>
              </span>
              <span>
                게임 상태:{" "}
                <strong className={status?.gameRunning ? "warn-text" : "ok-text"}>
                  {status?.gameRunning ? "실행 중 (종료 후 변경)" : "종료됨"}
                </strong>
              </span>
            </div>
            <div className="setting-hint">
              ※ 보스/스캐브 좌표·사망 로그를 받으려면 게임을 끈 상태에서 상세 로그를 적용한 뒤 실행해야 합니다. BSG 런처 업데이트 전에는 [원본 복구]를 눌러 주세요.
            </div>
            <div className="setting-actions">
              <button
                type="button"
                className="tool-btn primary"
                disabled={busy || !status?.hasLoggingConfig || status?.gameRunning}
                onClick={() => runAction("apply_trace_logging")}
              >
                상세 로그 켜기 (백업 후 적용)
              </button>
              <button
                type="button"
                className="tool-btn"
                disabled={busy || !status?.hasBackupToRestore || status?.gameRunning}
                onClick={() => runAction("restore_logging_config")}
              >
                원본 복구
              </button>
            </div>
          </div>

          <div className="setting-section">
            <div className="setting-label">
              스크린샷 내 위치 추적 (PrintScreen)
            </div>
            <div className="setting-path">
              {appConfig?.screenshotsDir ??
                "감지되지 않음 (기본: Documents\\Escape from Tarkov\\Screenshots)"}
            </div>
            <div className="setting-actions">
              <button
                type="button"
                className="tool-btn"
                onClick={handleSelectScreenshotsFolder}
              >
                스크린샷 폴더 선택
              </button>
            </div>
            <label className="setting-toggle">
              <input
                type="checkbox"
                checked={Boolean(appConfig?.autoDeleteScreenshots)}
                onChange={(e) => handleToggleAutoDelete(e.target.checked)}
              />
              <span>좌표 읽은 스크린샷 자동 삭제 (1.5초 후 정리)</span>
            </label>
          </div>

          <div className="setting-section">
            <div className="setting-label">
              로그 용량 관리 (현재 약 {status ? status.logSizeGb.toFixed(2) : "0.00"} GB)
            </div>
            <div className="setting-actions">
              <button
                type="button"
                className="tool-btn"
                disabled={busy || !status?.logsDir || status?.gameRunning}
                onClick={() => runAction("cleanup_old_logs")}
              >
                7일 초과 오래된 로그 삭제
              </button>
            </div>
          </div>

          <div className="setting-section">
            <div className="setting-label">단축키</div>
            <div className="shortcut-list">
              <div className="shortcut-row">
                <kbd>Alt + O</kbd>
                <span>편집 / 플레이(클릭 투과) 수동 전환</span>
              </div>
              <div className="shortcut-row">
                <kbd>Alt + H</kbd>
                <span>오버레이 숨기기 / 보이기</span>
              </div>
              <div className="shortcut-row">
                <kbd>Alt + M</kbd>
                <span>간소화 모드 전환</span>
              </div>
              <div className="shortcut-row">
                <kbd>Esc</kbd>
                <span>설정 창 닫기 / 지도 탭 복귀</span>
              </div>
            </div>
          </div>

          {message && (
            <div className={`setting-msg ${isError ? "error" : "ok"}`}>{message}</div>
          )}
        </div>
      </div>
    </div>
  );
}