import { invoke } from "@tauri-apps/api/core";

export type ChannelLayout =
  | "mono"
  | "stereo"
  | "surround51"
  | "surround71"
  | { other: number };

export interface DeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
  is_connected: boolean;
  channels: number;
  layout: ChannelLayout;
}

export async function listOutputs(): Promise<DeviceInfo[]> {
  return invoke<DeviceInfo[]>("list_outputs");
}

export async function getBypass(): Promise<boolean> {
  return invoke<boolean>("get_bypass");
}

export async function setBypass(enabled: boolean): Promise<void> {
  return invoke<void>("set_bypass", { enabled });
}
