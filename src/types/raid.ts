export interface LoggingStatus {
  gameRoot: string | null;
  logsDir: string | null;
  hasLoggingConfig: boolean;
  traceReady: boolean;
  gameRunning: boolean;
  hasBackupToRestore: boolean;
  aiDataLevel: string | null;
  logSizeGb: number;
}

export interface BossSummary {
  role: string;
  nameKo: string;
  status: "Confirmed" | "Planned" | "NotPlanned" | "Unknown" | string;
  spawnChance: number | null;
  zone: string;
  aliveCount: number;
  deadCount: number;
  guardAlive: number;
  guardDead: number;
}

export interface FactionCounter {
  key: string;
  label: string;
  alive: number;
  dead: number;
}

export interface BtrStatus {
  summary: string;
  detail: string;
  phase:
    | "waiting"
    | "ready"
    | "moving"
    | "stopped"
    | "taxi"
    | "patrol"
    | "ended"
    | string;
  currentStop: string | null;
  nextStop: string | null;
  progress: number;
}

export interface AiMarker {
  id: string;
  category:
    | "boss"
    | "follower"
    | "pmc"
    | "blackdiv"
    | "vsrf"
    | "rogue"
    | "raider"
    | "civilian"
    | "special"
    | "sniper"
    | "scav"
    | string;
  label: string;
  difficulty: string;
  alive: boolean;
  pos: [number, number, number];
  time: string;
  zone: string;
  killedByMe: boolean;
}

export interface FeedEvent {
  id: string;
  time: string;
  kind: "spawn" | "death" | "plan" | "info" | string;
  category: string;
  text: string;
  killedByMe: boolean;
}

export interface ToastNotice {
  id: string;
  kind: string;
  category: string;
  text: string;
  time: string;
  killedByMe: boolean;
}

export interface RaidCounters {
  pmcAlive: number;
  pmcDead: number;
  pmcPlannedWaves: number;
  pmcEasyAlive: number;
  pmcNormalAlive: number;
  pmcHardAlive: number;
  pmcImpossibleAlive: number;
  scavAlive: number;
  scavDead: number;
  sniperAlive: number;
  sniperDead: number;
  playerKills: number;
}

export interface RaidSnapshot {
  raidKey: string;
  mapId: string;
  poolMapId: string;
  raidEnded: boolean;
  hasAiData: boolean;
  diagnostic: string;
  bosses: BossSummary[];
  specialGroups: FactionCounter[];
  btr: BtrStatus | null;
  counters: RaidCounters;
  markers: AiMarker[];
  feed: FeedEvent[];
  isScavRaid: boolean;
}

export type FactionFilterKey =
  | "boss"
  | "pmc"
  | "blackdiv"
  | "vsrf"
  | "rogue"
  | "raider"
  | "special"
  | "sniper"
  | "scav"
  | "civilian"
  | "btr"
  | "dead"
  | "quest";

export type MarkerFilters = Record<FactionFilterKey, boolean>;

export interface AppConfigDto {
  gameRoot: string | null;
  logsDir: string | null;
  screenshotsDir: string | null;
  autoDeleteScreenshots: boolean;
  gameMode: "pve" | "regular";
}

export interface PlayerPosition {
  pos: [number, number, number];
  forward: [number, number];
  time: string;
  fileName: string;
}