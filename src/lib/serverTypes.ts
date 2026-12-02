import type { ServerType } from "./types";

export const SERVER_TYPE_OPTIONS: { value: ServerType; label: string }[] = [
  { value: "vanilla", label: "Vanilla" },
  { value: "paper", label: "Paper" },
  { value: "fabric", label: "Fabric" },
  { value: "quilt", label: "Quilt" },
  { value: "forge", label: "Forge" },
  { value: "neoforge", label: "NeoForge" },
];

export function serverTypeLabel(type: ServerType): string {
  return SERVER_TYPE_OPTIONS.find((o) => o.value === type)?.label ?? type;
}
