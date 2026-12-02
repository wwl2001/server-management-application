export type ServerType =
  | "vanilla"
  | "paper"
  | "fabric"
  | "quilt"
  | "forge"
  | "neoforge";

export interface Instance {
  id: string;
  name: string;
  serverType: ServerType;
  version: string;
  path: string;
  jarFile: string;
  memoryMb: number;
  equalMemory: boolean;
  jvmExtra: string;
  programArgs: string;
  eulaAccepted: boolean;
  installed: boolean;
  createdAt: string;
}

export interface LaunchSettingsUpdate {
  memoryMb: number;
  equalMemory: boolean;
  jvmExtra: string;
  programArgs: string;
}

export interface JvmPreset {
  id: string;
  name: string;
  description: string;
  equalMemory: boolean;
  jvmExtra: string;
  recommendedFor: string[];
}

export interface CreateInstanceRequest {
  name: string;
  serverType: ServerType;
  version: string;
  path: string;
  memoryMb: number;
  eulaAccepted: boolean;
}

export interface ImportInstanceRequest {
  name: string;
  serverType: ServerType;
  version: string;
  path: string;
  jarFile: string;
  memoryMb: number;
  eulaAccepted: boolean;
}

export interface ExistingServerProbe {
  path: string;
  jarFile: string | null;
  hasJar: boolean;
  eulaAccepted: boolean;
  suggestedName: string;
  suggestedType: ServerType;
  suggestedVersion: string;
  suggestedMemoryMb: number;
  notes: string[];
}

export interface VersionInfo {
  id: string;
  release: boolean;
}

export interface JavaInfo {
  found: boolean;
  path: string | null;
  version: string | null;
}

export interface InstallProgress {
  instanceId: string;
  stage: string;
  percent: number | null;
  message: string;
}

export interface ServerLogEvent {
  instanceId: string;
  stream: string;
  line: string;
}

export interface ServerExitEvent {
  instanceId: string;
  code: number | null;
}

export interface ServerStatus {
  instanceId: string;
  running: boolean;
}

export type TpsState = "pending" | "ok" | "unsupported";

export interface RuntimeStats {
  running: boolean;
  memoryUsedMb: number;
  memoryLimitMb: number;
  players: string[];
  playerCount: number;
  maxPlayers: number | null;
  tps1m: number | null;
  tps5m: number | null;
  tps15m: number | null;
  msptAvg: number | null;
  tpsState: TpsState;
}

export interface AddonInfo {
  kind: string;
  folder: string;
  fileName: string;
  enabled: boolean;
  sizeBytes: number;
}

export interface FileEntry {
  name: string;
  path: string;
  isDir: boolean;
  sizeBytes: number;
  modifiedMs: number | null;
}

export interface FileList {
  path: string;
  entries: FileEntry[];
}

export interface FileContent {
  path: string;
  editable: boolean;
  content: string | null;
  sizeBytes: number;
}

export interface RemoteAccessInfo {
  enabled: boolean;
  port: number;
  password: string;
  serversRoot: string;
  running: boolean;
  error: string | null;
  urls: string[];
}

export type View =
  | { page: "list" }
  | { page: "create" }
  | { page: "import" }
  | { page: "remote" }
  | { page: "detail"; id: string };
