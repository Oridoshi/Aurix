import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { DeviceInfo } from "./api";

export async function onDevicesChanged(
  handler: (devices: DeviceInfo[]) => void,
): Promise<UnlistenFn> {
  return listen<DeviceInfo[]>("devices-changed", (event) => {
    handler(event.payload);
  });
}
