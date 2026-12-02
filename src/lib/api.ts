import type {
  AddonInfo,
  CreateInstanceRequest,
  ExistingServerProbe,
  FileContent,
  FileList,
  ImportInstanceRequest,
  InstallProgress,
  Instance,
  JavaInfo,
  JvmPreset,
  LaunchSettingsUpdate,
  RemoteAccessInfo,
  RuntimeStats,
  ServerType,
  VersionInfo,
} from "./types";
import { isDesktop } from "./platform";

export interface LogPage {
  lines: { id: number; stream: string; line: string }[];
}

async function http<T>(path: string, init?: RequestInit): Promise<T> {
  let res: Response;
  try {
    res = await fetch(path, { credentials: "same-origin", ...init });
  } catch {
    throw new Error(
      "無法連線到伺服器。請確認桌面程式仍在執行、遠端已開啟，並重新整理頁面。",
    );
  }
  const text = await res.text();
  let data: unknown = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      if (!res.ok) throw new Error(text || res.statusText);
      throw new Error("伺服器回應格式錯誤");
    }
  }
  if (!res.ok) {
    const message =
      data && typeof data === "object" && data !== null && "error" in data
        ? String((data as { error: unknown }).error)
        : text || res.statusText;
    throw new Error(message);
  }
  return data as T;
}

function jsonInit(method: string, body: unknown): RequestInit {
  return {
    method,
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  };
}

export function listInstances(): Promise<Instance[]> {
  return http("/api/instances");
}

export function createInstance(req: CreateInstanceRequest): Promise<Instance> {
  return http("/api/instances", jsonInit("POST", req));
}

export function probeExistingServer(path: string): Promise<ExistingServerProbe> {
  return http("/api/instances/probe", jsonInit("POST", { path }));
}

export function importInstance(req: ImportInstanceRequest): Promise<Instance> {
  return http("/api/instances/import", jsonInit("POST", req));
}

export function deleteInstance(id: string, removeFiles = false): Promise<void> {
  return http(`/api/instances/${encodeURIComponent(id)}/delete`, jsonInit("POST", { removeFiles }));
}

export function updateInstanceMemory(id: string, memoryMb: number): Promise<Instance> {
  return http(`/api/instances/${encodeURIComponent(id)}/memory`, jsonInit("POST", { memoryMb }));
}

export function updateLaunchSettings(id: string, settings: LaunchSettingsUpdate): Promise<Instance> {
  return http(`/api/instances/${encodeURIComponent(id)}/launch`, jsonInit("POST", settings));
}

export function listJvmPresets(serverType: ServerType): Promise<JvmPreset[]> {
  return http(`/api/jvm-presets?serverType=${encodeURIComponent(serverType)}`);
}

export function fetchVersions(serverType: ServerType): Promise<VersionInfo[]> {
  return http(`/api/versions?serverType=${encodeURIComponent(serverType)}`);
}

export function installServer(id: string): Promise<Instance> {
  return http(`/api/instances/${encodeURIComponent(id)}/install`, { method: "POST" });
}

export function installProgress(id: string): Promise<InstallProgress | null> {
  return http(`/api/instances/${encodeURIComponent(id)}/install-progress`);
}

export function detectJava(): Promise<JavaInfo> {
  return http("/api/java");
}

export function startServer(id: string): Promise<void> {
  return http(`/api/instances/${encodeURIComponent(id)}/start`, { method: "POST" });
}

export function stopServer(id: string): Promise<void> {
  return http(`/api/instances/${encodeURIComponent(id)}/stop`, { method: "POST" });
}

export function runningServers(): Promise<string[]> {
  return http("/api/running");
}

export function sendConsoleCommand(id: string, command: string): Promise<void> {
  return http(`/api/instances/${encodeURIComponent(id)}/command`, jsonInit("POST", { command }));
}

export function getRuntimeStats(id: string): Promise<RuntimeStats> {
  return http(`/api/instances/${encodeURIComponent(id)}/stats`);
}

export function refreshRuntimeStats(id: string): Promise<RuntimeStats> {
  return getRuntimeStats(id);
}

export function readProperties(id: string): Promise<Record<string, string>> {
  return http(`/api/instances/${encodeURIComponent(id)}/properties`);
}

export function writeProperties(id: string, props: Record<string, string>): Promise<void> {
  return http(`/api/instances/${encodeURIComponent(id)}/properties`, jsonInit("POST", props));
}

export function defaultServersRoot(): Promise<string> {
  return http("/api/servers-root");
}

export function listAddons(id: string): Promise<AddonInfo[]> {
  return http(`/api/instances/${encodeURIComponent(id)}/addons`);
}

export function uploadAddons(id: string, files: File[]): Promise<AddonInfo[]> {
  const body = new FormData();
  for (const file of files) body.append("files", file, file.name);
  return http(`/api/instances/${encodeURIComponent(id)}/addons`, { method: "POST", body });
}

export function removeAddon(id: string, fileName: string): Promise<AddonInfo[]> {
  return http(
    `/api/instances/${encodeURIComponent(id)}/addons/${encodeURIComponent(fileName)}/delete`,
    { method: "POST" },
  );
}

export function setAddonEnabled(id: string, fileName: string, enabled: boolean): Promise<AddonInfo[]> {
  return http(
    `/api/instances/${encodeURIComponent(id)}/addons/${encodeURIComponent(fileName)}/enabled`,
    jsonInit("POST", { enabled }),
  );
}

export function addonsFolder(id: string): Promise<string> {
  return http<{ path: string }>(`/api/instances/${encodeURIComponent(id)}/addons-folder`).then(
    (data) => data.path,
  );
}

export function listFiles(id: string, path = ""): Promise<FileList> {
  const query = path ? `?path=${encodeURIComponent(path)}` : "";
  return http(`/api/instances/${encodeURIComponent(id)}/files${query}`);
}

export function readFileContent(id: string, path: string): Promise<FileContent> {
  return http(
    `/api/instances/${encodeURIComponent(id)}/files/content?path=${encodeURIComponent(path)}`,
  );
}

export function writeFileContent(id: string, path: string, content: string): Promise<FileContent> {
  return http(
    `/api/instances/${encodeURIComponent(id)}/files/content`,
    jsonInit("POST", { path, content }),
  );
}

export function createServerFolder(id: string, path: string): Promise<FileList> {
  return http(`/api/instances/${encodeURIComponent(id)}/files/mkdir`, jsonInit("POST", { path }));
}

export function createServerFile(id: string, path: string, content = ""): Promise<FileList> {
  return http(
    `/api/instances/${encodeURIComponent(id)}/files/create`,
    jsonInit("POST", { path, content }),
  );
}

export function deleteServerPath(id: string, path: string): Promise<FileList> {
  return http(`/api/instances/${encodeURIComponent(id)}/files/delete`, jsonInit("POST", { path }));
}

export function renameServerPath(id: string, from: string, to: string): Promise<FileList> {
  return http(`/api/instances/${encodeURIComponent(id)}/files/rename`, jsonInit("POST", { from, to }));
}

export function uploadServerFiles(id: string, path: string, files: File[]): Promise<FileList> {
  const body = new FormData();
  for (const file of files) body.append("files", file, file.name);
  const query = path ? `?path=${encodeURIComponent(path)}` : "";
  return http(`/api/instances/${encodeURIComponent(id)}/files/upload${query}`, {
    method: "POST",
    body,
  });
}

export function instanceLogs(id: string, after = 0): Promise<LogPage> {
  return http(`/api/instances/${encodeURIComponent(id)}/logs?after=${after}`);
}

export async function getRemoteAccess(): Promise<RemoteAccessInfo> {
  if (!isDesktop) {
    throw new Error("Remote settings are only available in the desktop app");
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke("get_remote_access");
}

export async function setRemoteAccess(
  enabled: boolean,
  port: number,
  password: string,
  serversRoot: string,
): Promise<RemoteAccessInfo> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke("set_remote_access", { enabled, port, password, serversRoot });
}
