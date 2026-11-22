// Thin wrappers over Tauri IPC. Will be replaced by tauri-specta generated
// bindings (T-602); keep the call sites going through this module.
import { invoke } from '@tauri-apps/api/core';

export interface AppInfo {
	version: string;
	platform: string;
}

export function getAppInfo(): Promise<AppInfo> {
	return invoke<AppInfo>('app_info');
}
