import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { BackendSettings, CableStatus, OutputStatus } from "./api";

export const onDevicesChanged = (handler: (outputs: OutputStatus[]) => void): Promise<UnlistenFn> =>
  listen<OutputStatus[]>("devices-changed", (e) => handler(e.payload));

export const onCableStatusChanged = (handler: (status: CableStatus) => void): Promise<UnlistenFn> =>
  listen<CableStatus>("cable-status", (e) => handler(e.payload));

export const onSettingsChanged = (handler: (settings: BackendSettings) => void): Promise<UnlistenFn> =>
  listen<BackendSettings>("settings-changed", (e) => handler(e.payload));

export const onSpectrum = (handler: (bins: number[]) => void): Promise<UnlistenFn> =>
  listen<number[]>("spectrum", (e) => handler(e.payload));

export const onLevels = (handler: (levels: Record<string, number>) => void): Promise<UnlistenFn> =>
  listen<Record<string, number>>("levels", (e) => handler(e.payload));

export const onEngineError = (handler: (message: string) => void): Promise<UnlistenFn> =>
  listen<string>("error", (e) => handler(e.payload));
