export interface LocalizedName {
  ko: string;
  en: string;
  shortKo?: string;
  shortEn?: string;
}

export interface QuestZone {
  id: string;
  mapId: string | null;
  position: [number, number, number];
  outline: [number, number][];
  top: number | null;
  bottom: number | null;
}

export interface QuestPossibleLocation {
  mapId: string;
  positions: [number, number, number][];
}

export interface QuestExtractMatch {
  mapId: string;
  nameKo: string;
  nameEn: string;
  pos: [number, number, number];
}

export interface QuestObjective {
  id: string;
  type: string;
  descriptionKo: string;
  descriptionEn: string;
  optional: boolean;
  count: number;
  maps: string[];
  zones: QuestZone[];
  possibleLocations: QuestPossibleLocation[];
  targetNames: string[];
  questItemId: string | null;
  markerItemId: string | null;
  useAnyItemIds: string[];
  itemIds: string[];
  requiredKeys: string[][];
  foundInRaid: boolean;
  exitNameKo: string | null;
  exitNameEn: string | null;
  exitStatus: string[];
  extractPositions: QuestExtractMatch[];
}

export interface QuestTask {
  id: string;
  nameKo: string;
  nameEn: string;
  traderId: string;
  mapId: string | null;
  minPlayerLevel: number;
  factionName: "Any" | "BEAR" | "USEC" | string;
  kappaRequired: boolean;
  lightkeeperRequired: boolean;
  prereqTaskIds: string[];
  objectives: QuestObjective[];
  wikiLink?: string;
}

export interface HideoutItemReq {
  itemId: string;
  count: number;
  foundInRaid: boolean;
}

export interface HideoutStationReq {
  stationId: string;
  level: number;
}

export interface HideoutTraderReq {
  traderId: string;
  value: number;
  compareMethod: string;
  requirementType: string;
}

export interface HideoutSkillReq {
  skill: string;
  level: number;
}

export interface HideoutLevel {
  id: string;
  level: number;
  constructionTime: number;
  itemRequirements: HideoutItemReq[];
  stationRequirements: HideoutStationReq[];
  traderRequirements: HideoutTraderReq[];
  skillRequirements: HideoutSkillReq[];
}

export interface HideoutStation {
  id: string;
  nameKo: string;
  nameEn: string;
  normalizedName: string;
  areaType: number;
  levels: HideoutLevel[];
}

export interface PrestigeCondition {
  id: string;
  condType: string;
  descriptionKo: string;
  descriptionEn: string;
  optional: boolean;
  count: number;
  playerLevel: number | null;
  taskId: string | null;
  stationId: string | null;
  skillName: string | null;
  itemIds: string[];
  foundInRaid: boolean;
}

export interface PrestigeLevel {
  id: string;
  prestigeLevel: number;
  nameKo: string;
  nameEn: string;
  conditions: PrestigeCondition[];
  transferGridW?: number | null;
  transferGridH?: number | null;
  skillTransferRate?: number | null;
  masteringTransferRate?: number | null;
}

export interface ExtractPoint {
  id: string;
  rawName: string;
  nameKo: string;
  nameEn: string;
  faction: string;
  pos: [number, number, number];
}

export type GameMode = "pve" | "regular";

export interface QuestCatalog {
  schemaVersion: number;
  gameMode: GameMode;
  fetchedAtUtc: string;
  traders: Record<string, LocalizedName>;
  items: Record<string, LocalizedName>;
  questItems: Record<string, LocalizedName>;
  extracts: Record<string, ExtractPoint[]>;
  tasks: QuestTask[];
  collectorItemIds: string[];
  hideout: HideoutStation[];
  prestige: PrestigeLevel[];
  playerLevels?: number[];
}

export type PlayerFaction = "ANY" | "BEAR" | "USEC";
export type TaskProgressStatus = "in_progress" | "completed";
export type EndingType = "none" | "survivor" | "savior" | "debtor" | "fallen";

export interface GoalConfig {
  kappa: boolean;
  prestige: boolean;
  ending: EndingType;
  filterOnly: boolean;
}

export interface QuestProgress {
  gameMode: GameMode;
  playerLevel: number;
  playerFaction: PlayerFaction;
  prestigeLevel: number;
  skills: Record<string, number>;
  prestigeManualDone: string[];
  taskStatuses: Record<string, TaskProgressStatus>;
  completedObjectives: Record<string, string[]>;
  collectorFoundIds: string[];
  hideoutLevels: Record<string, number>;
  hasPrestigeBackup: boolean;
  goals: GoalConfig;
  storyDoneIds: string[];
  hiddenTaskIds: string[];
}

export interface ObjectiveToggleResult {
  progress: QuestProgress;
  autoCompleted: boolean;
}

export interface CompletePrereqsResult {
  progress: QuestProgress;
  completedTaskIds: string[];
}

export interface ResetQuestItemsResult {
  progress: QuestProgress;
  resetCount: number;
}

export interface QuestLogSyncResult {
  progress: QuestProgress;
  scannedFiles: number;
  matchedStarted: number;
  matchedCompleted: number;
  matchedFailed: number;
  updatedCount: number;
}

export type QuestPinKind =
  | "item"
  | "plant"
  | "mark"
  | "use"
  | "visit"
  | "shoot"
  | "extract";

export interface QuestPinItem {
  key: string;
  kind: QuestPinKind;
  taskId: string;
  taskTitle: string;
  objectiveDesc: string;
  objectiveType: string;
  itemLabel: string | null;
  keyHint: string | null;
  pos: [number, number, number];
}

export interface QuestPolygonItem {
  key: string;
  kind: "visit" | "shoot" | "other";
  taskTitle: string;
  objectiveDesc: string;
  outline: [number, number][];
}