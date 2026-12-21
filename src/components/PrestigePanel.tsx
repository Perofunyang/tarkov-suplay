import { ChangeEvent, useMemo, useRef, useState } from "react";
import "./QuestPanel.css";
import {
  isChapterCompleted,
  PRESTIGE_EXTRAS,
  STORY_CHAPTERS,
} from "../data/storyEndings";
import { ImportProfilePayload } from "../hooks/useQuests";
import { PrestigeCondition, QuestCatalog, QuestProgress } from "../types/quest";
import {
  extractTarkovAccountId,
  formatItemFull,
  ParsedTarkovProfile,
  parseTarkovDevProfileJson,
} from "../utils/itemHelpers";
import { formatTaskTitle } from "../utils/questHelpers";

interface PrestigePanelProps {
  catalog: QuestCatalog | null;
  progress: QuestProgress;
  clickThrough: boolean;
  error: string | null;
  notice: string;
  onSetPrestigeLevel: (level: number) => void;
  onToggleCondition: (conditionId: string, done: boolean) => void;
  onSetSkillLevel: (skillName: string, level: number) => void;
  onOpenProfilePage: (accountId: string) => Promise<void>;
  onApplyImportedProfile: (payload: ImportProfilePayload) => void;
  onResetForPrestige: () => void;
  onRestorePrestigeBackup: () => void;
}

const ACCOUNT_ID_KEY = "tarkovSuplayAccountId";

function koreanSkillName(skill: string): string {
  switch (skill.toLowerCase()) {
    case "strength":
      return "힘 (Strength)";
    case "endurance":
      return "지구력 (Endurance)";
    case "charisma":
      return "카리스마 (Charisma)";
    case "attention":
      return "주의력 (Attention)";
    case "perception":
      return "인지력 (Perception)";
    default:
      return skill;
  }
}

export function PrestigePanel({
  catalog,
  progress,
  clickThrough,
  error,
  notice,
  onSetPrestigeLevel,
  onToggleCondition,
  onSetSkillLevel,
  onOpenProfilePage,
  onApplyImportedProfile,
  onResetForPrestige,
  onRestorePrestigeBackup,
}: PrestigePanelProps) {
  const fileRef = useRef<HTMLInputElement>(null);
  const [selectedTier, setSelectedTier] = useState<number | null>(null);
  const [accountInput, setAccountInput] = useState<string>(() => {
    try {
      return window.localStorage.getItem(ACCOUNT_ID_KEY) ?? "";
    } catch {
      return "";
    }
  });
  const [showPasteBox, setShowPasteBox] = useState(false);
  const [pasteText, setPasteText] = useState("");
  const [confirmReset, setConfirmReset] = useState(false);
  const [importError, setImportError] = useState<string>("");
  const [pendingProfile, setPendingProfile] =
    useState<ParsedTarkovProfile | null>(null);

  const tiers = catalog?.prestige ?? [];
  const maxPrestige =
    tiers.reduce((m, t) => Math.max(m, t.prestigeLevel), 0) || 6;
  const clampedCurPrestige = Math.min(progress.prestigeLevel, maxPrestige);

  const defaultTargetTier = useMemo(() => {
    if (tiers.length === 0) return null;
    const next = tiers.find((t) => t.prestigeLevel > clampedCurPrestige);
    return next ? next.prestigeLevel : tiers[tiers.length - 1].prestigeLevel;
  }, [tiers, clampedCurPrestige]);

  const activeTierNum = selectedTier ?? defaultTargetTier;
  const activeTier = tiers.find((t) => t.prestigeLevel === activeTierNum) ?? null;

  const manualDoneSet = useMemo(
    () => new Set(progress.prestigeManualDone),
    [progress.prestigeManualDone]
  );

  const storyDoneSet = useMemo(
    () => new Set(progress.storyDoneIds),
    [progress.storyDoneIds]
  );

  const taskById = useMemo(() => {
    const rec: Record<string, string> = {};
    if (catalog) {
      for (const t of catalog.tasks) rec[t.id] = formatTaskTitle(t);
    }
    return rec;
  }, [catalog]);

  const stationById = useMemo(() => {
    const rec: Record<string, string> = {};
    if (catalog) {
      for (const s of catalog.hideout) rec[s.id] = s.nameKo || s.nameEn;
    }
    return rec;
  }, [catalog]);

  const evaluateCondition = (
    c: PrestigeCondition
  ): { mode: "auto" | "manual"; done: boolean; title: string; detail: string } => {
    const rawDesc = (c.descriptionKo || c.descriptionEn).trim();

    if (c.playerLevel !== null || c.condType === "playerLevel") {
      const req = c.playerLevel ?? c.count;
      return {
        mode: "auto",
        done: progress.playerLevel >= req,
        title: rawDesc || `PMC 레벨 ${req} 이상`,
        detail: `현재 Lv.${progress.playerLevel} / 필요 Lv.${req}`,
      };
    }
    if (c.taskId) {
      const tName = taskById[c.taskId] ?? c.taskId;
      return {
        mode: "auto",
        done: progress.taskStatuses[c.taskId] === "completed",
        title: rawDesc || `퀘스트 완료: ${tName}`,
        detail: `대상 퀘스트: ${tName}`,
      };
    }
    if (c.stationId) {
      const cur = progress.hideoutLevels[c.stationId] ?? 0;
      const req = Math.max(1, c.count);
      const sName = stationById[c.stationId] ?? c.stationId;
      return {
        mode: "auto",
        done: cur >= req,
        title: rawDesc || `하이드아웃: ${sName} Lv.${req}`,
        detail: `현재 Lv.${cur} / 필요 Lv.${req}`,
      };
    }
    if (c.skillName) {
      const cur = progress.skills[c.skillName] ?? 0;
      const req = Math.max(1, c.count);
      const skLabel = koreanSkillName(c.skillName);
      return {
        mode: "auto",
        done: cur >= req,
        title: rawDesc || `스킬: ${skLabel} Lv.${req}`,
        detail: `현재 ${cur} / 필요 ${req}`,
      };
    }

    const itemText =
      c.itemIds.length > 0 && catalog
        ? `${c.itemIds.map((id) => formatItemFull(catalog.items[id], id)).join(" / ")} ×${c.count.toLocaleString()}${c.foundInRaid ? " (FIR)" : ""}`
        : "";
    return {
      mode: "manual",
      done: manualDoneSet.has(c.id),
      title: rawDesc || itemText || c.condType,
      detail: rawDesc ? itemText : "",
    };
  };

  const applyParsedText = (text: string) => {
    const parsed = parseTarkovDevProfileJson(text, catalog?.playerLevels);
    const parsedPrestige =
      parsed.prestigeLevel !== null
        ? Math.min(parsed.prestigeLevel, maxPrestige)
        : null;
    if (parsedPrestige !== null && parsedPrestige > clampedCurPrestige) {
      setPendingProfile({ ...parsed, prestigeLevel: parsedPrestige });
      return;
    }
    onApplyImportedProfile({
      level: parsed.level,
      faction: parsed.faction,
      prestigeLevel: parsedPrestige,
      skills: parsed.skills,
      resetProgress: false,
    });
  };

  const handleOpenBrowser = async () => {
    const id = extractTarkovAccountId(accountInput);
    if (!id) {
      setImportError("숫자 계정 ID 또는 tarkov.dev 프로필 URL을 입력해 주세요.");
      return;
    }
    setImportError("");
    try {
      window.localStorage.setItem(ACCOUNT_ID_KEY, id);
    } catch {
      // ignore storage error
    }
    setAccountInput(id);
    try {
      await onOpenProfilePage(id);
    } catch (err) {
      setImportError(String(err));
    }
  };

  const handleFileChange = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    setImportError("");
    try {
      applyParsedText(await file.text());
    } catch (err) {
      setImportError(`프로필 JSON 파싱 실패: ${err}`);
    }
  };

  const handlePasteApply = () => {
    setImportError("");
    try {
      applyParsedText(pasteText);
      setPasteText("");
      setShowPasteBox(false);
    } catch (err) {
      setImportError(`JSON 붙여넣기 파싱 실패: ${err}`);
    }
  };

  const activeExtra = activeTier
    ? PRESTIGE_EXTRAS[activeTier.prestigeLevel] ?? null
    : null;
  const extraCount = activeExtra
    ? activeExtra.requiredChapterIds.length +
      (activeExtra.newBeginningNote ? 1 : 0)
    : 0;

  return (
    <div className="quest-panel" onPointerDown={(e) => e.stopPropagation()}>
      <div className="quest-panel-top">
        <span className="quest-section-title">
          프레스티지 추적 · 현재 P{clampedCurPrestige}
        </span>

        {!clickThrough && (
          <select
            className="quest-filter-select"
            style={{ flex: "none", width: 64 }}
            value={clampedCurPrestige}
            onChange={(e) => onSetPrestigeLevel(Number(e.target.value))}
            title="현재 프레스티지 단계 직접 선택"
          >
            {Array.from({ length: maxPrestige + 1 }, (_, i) => (
              <option key={i} value={i}>
                P{i}
              </option>
            ))}
          </select>
        )}
      </div>

      {importError && <div className="quest-banner error">{importError}</div>}
      {error && !importError && <div className="quest-banner error">{error}</div>}
      {notice && !error && !importError && (
        <div className="quest-banner ok">{notice}</div>
      )}

      {pendingProfile && (
        <div
          className="quest-section"
          style={{ margin: "6px 10px 0", borderColor: "rgba(251,191,36,0.75)" }}
        >
          <span className="quest-section-title">
            프레스티지 상승 감지 (P{clampedCurPrestige} → P
            {pendingProfile.prestigeLevel})
          </span>
          <span className="packing-sub">
            {pendingProfile.nickname ? `${pendingProfile.nickname} · ` : ""}Lv.
            {pendingProfile.level} · 진행도도 함께 초기화할까요? (직전 백업 자동 저장)
          </span>
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
            <button
              type="button"
              className="tool-btn primary"
              onClick={() => {
                onApplyImportedProfile({
                  level: pendingProfile.level,
                  faction: pendingProfile.faction,
                  prestigeLevel: pendingProfile.prestigeLevel,
                  skills: pendingProfile.skills,
                  resetProgress: true,
                });
                setPendingProfile(null);
              }}
            >
              초기화 + 반영
            </button>
            <button
              type="button"
              className="tool-btn"
              onClick={() => {
                onApplyImportedProfile({
                  level: pendingProfile.level,
                  faction: pendingProfile.faction,
                  prestigeLevel: pendingProfile.prestigeLevel,
                  skills: pendingProfile.skills,
                  resetProgress: false,
                });
                setPendingProfile(null);
              }}
            >
              프로필만 반영
            </button>
            <button
              type="button"
              className="tool-btn"
              onClick={() => setPendingProfile(null)}
            >
              취소
            </button>
          </div>
        </div>
      )}

      <div className="quest-panel-body">
        {!clickThrough && (
          <div className="quest-section">
            <span className="quest-section-title">
              프로필 연동 (tarkov.dev) & 초기화
            </span>
            <div className="quest-filter-row-fixed">
              <input
                type="text"
                className="quest-search-input"
                style={{ flex: 1, minWidth: 0, padding: "4px 7px", fontSize: 11 }}
                value={accountInput}
                onChange={(e) => setAccountInput(e.target.value)}
                placeholder="계정 ID 또는 tarkov.dev URL"
              />
              <button
                type="button"
                className="tool-btn"
                onClick={handleOpenBrowser}
                title="브라우저에서 내 tarkov.dev 프로필을 엽니다"
              >
                웹 열기
              </button>
              <input
                ref={fileRef}
                type="file"
                accept=".json"
                style={{ display: "none" }}
                onChange={handleFileChange}
              />
              <button
                type="button"
                className="tool-btn primary"
                onClick={() => fileRef.current?.click()}
              >
                JSON 파일
              </button>
              <button
                type="button"
                className="tool-btn"
                onClick={() => setShowPasteBox((v) => !v)}
              >
                붙여넣기
              </button>
            </div>
            <span className="packing-sub">
              ※ tarkov.dev 보안 차단(403)으로 자동 요청이 막혀 있어, 웹에서 JSON 다운로드/복사 후 불러오기 해 주세요.
            </span>

            {showPasteBox && (
              <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                <textarea
                  rows={3}
                  className="quest-search-input"
                  value={pasteText}
                  onChange={(e) => setPasteText(e.target.value)}
                  placeholder='{"info":{"level":...}} 프로필 JSON 텍스트 붙여넣기'
                />
                <div style={{ display: "flex", gap: 6 }}>
                  <button
                    type="button"
                    className="tool-btn primary"
                    onClick={handlePasteApply}
                  >
                    적용
                  </button>
                  <button
                    type="button"
                    className="tool-btn"
                    onClick={() => setShowPasteBox(false)}
                  >
                    닫기
                  </button>
                </div>
              </div>
            )}

            <div className="quest-filter-row-fixed" style={{ flexWrap: "wrap" }}>
              {clampedCurPrestige >= maxPrestige ? (
                <span className="q-pill kappa">
                  최대 프레스티지(P{maxPrestige}) 도달
                </span>
              ) : !confirmReset ? (
                <button
                  type="button"
                  className="tool-btn warn"
                  onClick={() => setConfirmReset(true)}
                >
                  프레스티지 초기화 (P{clampedCurPrestige} → P
                  {clampedCurPrestige + 1})
                </button>
              ) : (
                <>
                  <button
                    type="button"
                    className="tool-btn warn"
                    onClick={() => {
                      onResetForPrestige();
                      setConfirmReset(false);
                    }}
                  >
                    정말 초기화
                  </button>
                  <button
                    type="button"
                    className="tool-btn"
                    onClick={() => setConfirmReset(false)}
                  >
                    취소
                  </button>
                </>
              )}

              {progress.hasPrestigeBackup && (
                <button
                  type="button"
                  className="tool-btn"
                  onClick={onRestorePrestigeBackup}
                  title="직전에 실행한 프레스티지 초기화 이전 상태로 모든 진행도를 되돌립니다"
                >
                  직전 초기화 복구
                </button>
              )}
            </div>
          </div>
        )}

        {!catalog ? (
          <div className="quest-empty">카탈로그를 불러오는 중입니다...</div>
        ) : tiers.length === 0 ? (
          <div className="quest-empty">
            프레스티지 데이터가 없습니다. [퀘스트] 탭에서 [DB 갱신]을 눌러 주세요.
          </div>
        ) : (
          <>
            <div className="quest-section">
              <div className="quest-filter-row-fixed" style={{ overflowX: "auto" }}>
                {tiers.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    className={`filter-chip ${
                      activeTierNum === t.prestigeLevel ? "on" : ""
                    }`}
                    onClick={() => setSelectedTier(t.prestigeLevel)}
                  >
                    P{t.prestigeLevel}
                    {clampedCurPrestige >= t.prestigeLevel ? " ✓" : ""}
                  </button>
                ))}
              </div>
            </div>

            {activeTier && (
              <div className="quest-section">
                <div className="quest-section-head">
                  <span className="quest-section-title">
                    {activeTier.nameKo}
                    {activeTier.nameEn &&
                    activeTier.nameEn !== activeTier.nameKo &&
                    !activeTier.nameKo.includes(activeTier.nameEn)
                      ? ` (${activeTier.nameEn})`
                      : ""}
                  </span>
                  <span className="q-pill">
                    조건 {activeTier.conditions.length + extraCount}개
                  </span>
                </div>

                {(activeTier.transferGridW ||
                  activeTier.skillTransferRate ||
                  activeTier.masteringTransferRate) && (
                  <div className="quest-card-meta">
                    {activeTier.transferGridW && activeTier.transferGridH && (
                      <span className="q-pill kappa">
                        이월 창고 {activeTier.transferGridW}×
                        {activeTier.transferGridH}
                      </span>
                    )}
                    {activeTier.skillTransferRate !== null &&
                      activeTier.skillTransferRate !== undefined && (
                        <span className="q-pill">
                          스킬 유지{" "}
                          {Math.round(activeTier.skillTransferRate * 100)}%
                        </span>
                      )}
                    {activeTier.masteringTransferRate !== null &&
                      activeTier.masteringTransferRate !== undefined && (
                        <span className="q-pill">
                          무기 마스터리{" "}
                          {Math.round(activeTier.masteringTransferRate * 100)}%
                        </span>
                      )}
                  </div>
                )}

                <div className="packing-grid">
                  {activeExtra?.requiredChapterIds.map((cid) => {
                    const ch = STORY_CHAPTERS.find((c) => c.id === cid);
                    const chTitle = ch ? `${ch.titleKo} (${ch.titleEn})` : cid;
                    const manualKey = `extra_p${activeTier.prestigeLevel}_ch_${cid}`;
                    const autoDone = isChapterCompleted(cid, storyDoneSet);
                    const done = autoDone || manualDoneSet.has(manualKey);
                    return (
                      <div
                        key={manualKey}
                        className="packing-row"
                        style={{
                          borderColor: done
                            ? "rgba(74, 222, 128, 0.45)"
                            : undefined,
                        }}
                      >
                        <div
                          style={{
                            display: "flex",
                            alignItems: "flex-start",
                            gap: 7,
                            minWidth: 0,
                          }}
                        >
                          <input
                            type="checkbox"
                            checked={done}
                            disabled={clickThrough || autoDone}
                            onChange={(e) =>
                              onToggleCondition(manualKey, e.target.checked)
                            }
                            style={{ marginTop: 2, accentColor: "#d4a853" }}
                          />
                          <div className="packing-main">
                            <span
                              className="packing-label"
                              style={{
                                textDecoration: done ? "line-through" : "none",
                                opacity: done ? 0.65 : 1,
                              }}
                            >
                              스토리 챕터 완료: {chTitle}
                            </span>
                            <span className="packing-sub">
                              [스토리] 탭에서 모든 단계 완료 시 자동 연동
                            </span>
                          </div>
                        </div>
                        <span
                          className={`packing-badge ${autoDone ? "choice" : ""}`}
                        >
                          {autoDone ? "연동" : "스토리"}
                        </span>
                      </div>
                    );
                  })}

                  {activeExtra?.newBeginningNote &&
                    (() => {
                      const nbKey = `extra_p${activeTier.prestigeLevel}_new_beginning`;
                      const done = manualDoneSet.has(nbKey);
                      return (
                        <div
                          key={nbKey}
                          className="packing-row"
                          style={{
                            borderColor: done
                              ? "rgba(74, 222, 128, 0.45)"
                              : undefined,
                          }}
                        >
                          <div
                            style={{
                              display: "flex",
                              alignItems: "flex-start",
                              gap: 7,
                              minWidth: 0,
                            }}
                          >
                            <input
                              type="checkbox"
                              checked={done}
                              disabled={clickThrough}
                              onChange={(e) =>
                                onToggleCondition(nbKey, e.target.checked)
                              }
                              style={{ marginTop: 2, accentColor: "#d4a853" }}
                            />
                            <div className="packing-main">
                              <span
                                className="packing-label"
                                style={{
                                  textDecoration: done
                                    ? "line-through"
                                    : "none",
                                  opacity: done ? 0.65 : 1,
                                }}
                              >
                                퀘스트 완료: New Beginning (펜스)
                              </span>
                              <span className="packing-sub">
                                {activeExtra.newBeginningNote}
                              </span>
                            </div>
                          </div>
                          <span className="packing-badge">수동</span>
                        </div>
                      );
                    })()}

                  {activeTier.conditions.map((c) => {
                    const ev = evaluateCondition(c);
                    return (
                      <div
                        key={c.id}
                        className="packing-row"
                        style={{
                          borderColor: ev.done
                            ? "rgba(74, 222, 128, 0.45)"
                            : undefined,
                        }}
                      >
                        <div
                          style={{
                            display: "flex",
                            alignItems: "flex-start",
                            gap: 7,
                            minWidth: 0,
                          }}
                        >
                          {ev.mode === "manual" ? (
                            <input
                              type="checkbox"
                              checked={ev.done}
                              disabled={clickThrough}
                              onChange={(e) =>
                                onToggleCondition(c.id, e.target.checked)
                              }
                              style={{ marginTop: 2, accentColor: "#d4a853" }}
                            />
                          ) : (
                            <span
                              style={{
                                fontWeight: 800,
                                color: ev.done ? "#4ade80" : "#f87171",
                                marginTop: 1,
                              }}
                            >
                              {ev.done ? "✓" : "✕"}
                            </span>
                          )}
                          <div className="packing-main">
                            <span
                              className="packing-label"
                              style={{
                                textDecoration: ev.done ? "line-through" : "none",
                                opacity: ev.done ? 0.65 : 1,
                              }}
                            >
                              {ev.title}
                            </span>
                            {ev.detail && (
                              <span className="packing-sub">{ev.detail}</span>
                            )}
                          </div>
                        </div>

                        {c.skillName && !clickThrough ? (
                          <input
                            type="number"
                            min={0}
                            max={51}
                            className="quest-level-input"
                            value={progress.skills[c.skillName] ?? 0}
                            onChange={(e) => {
                              const n = Number.parseInt(e.target.value, 10);
                              if (Number.isFinite(n) && c.skillName) {
                                onSetSkillLevel(c.skillName, n);
                              }
                            }}
                            title={`${c.skillName} 레벨 직접 입력`}
                          />
                        ) : (
                          <span
                            className={`packing-badge ${
                              ev.mode === "auto" ? "choice" : ""
                            }`}
                          >
                            {ev.mode === "auto" ? "자동" : "수동"}
                          </span>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}