import { invoke } from "@tauri-apps/api/core";
import type {
  AudioDevice,
  OutputMode,
  QueuedConversion,
  RecordingProfile,
  Settings,
} from "../types";

export async function getAudioDevices(): Promise<AudioDevice[]> {
  return invoke<AudioDevice[]>("get_audio_devices");
}

export async function startRecording(
  micId: string | null,
  loopbackId: string | null,
  mode: OutputMode,
  sampleRate: number
): Promise<void> {
  return invoke("start_recording", {
    micId,
    loopbackId,
    mode,
    sampleRate,
  });
}

export async function pauseRecording(): Promise<void> {
  return invoke("pause_recording");
}

export async function resumeRecording(): Promise<void> {
  return invoke("resume_recording");
}

/** Resolves to what happens to the recording next: its conversion, if any. */
export async function stopRecording(): Promise<QueuedConversion> {
  return invoke<QueuedConversion>("stop_recording");
}

/**
 * How many recordings the last run of the app left to convert. Answered once;
 * later calls resolve to 0.
 */
export async function conversionsLeftOver(): Promise<number> {
  return invoke<number>("conversions_left_over");
}

/**
 * Tells the backend that the window listens to the conversion events, so
 * conversions may run.
 */
export async function startConversions(): Promise<void> {
  return invoke("start_conversions");
}

export async function setMicVolume(volume: number): Promise<void> {
  return invoke("set_mic_volume", { volume });
}

export async function setLoopbackVolume(volume: number): Promise<void> {
  return invoke("set_loopback_volume", { volume });
}

export async function loadSettings(): Promise<Settings> {
  return invoke<Settings>("load_settings");
}

export async function takeSettingsNotice(): Promise<string | null> {
  return invoke<string | null>("take_settings_notice");
}

export async function saveSettings(settings: Settings): Promise<void> {
  return invoke("save_settings", { settings });
}

export async function setSoundEnabled(enabled: boolean): Promise<void> {
  return invoke("set_sound_enabled", { enabled });
}

export async function setHotkey(shortcut: string): Promise<void> {
  return invoke("set_hotkey", { shortcut });
}

export async function unregisterHotkey(): Promise<void> {
  return invoke("unregister_hotkey");
}

export async function cmdListProfiles(): Promise<RecordingProfile[]> {
  return invoke<RecordingProfile[]>("cmd_list_profiles");
}

export async function cmdSaveProfile(profile: RecordingProfile): Promise<void> {
  return invoke("cmd_save_profile", { profile });
}

export async function cmdDeleteProfile(id: string): Promise<string> {
  return invoke<string>("cmd_delete_profile", { id });
}

export async function cmdSelectProfile(id: string): Promise<void> {
  return invoke("cmd_select_profile", { id });
}

export async function cmdGetActiveProfile(): Promise<RecordingProfile> {
  return invoke<RecordingProfile>("cmd_get_active_profile");
}

export async function getRecordingsDir(): Promise<string> {
  return invoke<string>("get_recordings_dir");
}

/** Opens the active profile's recordings folder in Explorer, as the tray menu does. */
export async function openRecordingsFolder(): Promise<void> {
  return invoke("cmd_open_recordings_folder");
}

/**
 * The full path of a profile's recordings folder: a relative folder lies in
 * the data folder. The profile keeps the folder as it is.
 */
export async function fullFolderPath(folder: string): Promise<string> {
  return invoke<string>("cmd_full_folder_path", { folder });
}

export async function refreshDevices(): Promise<AudioDevice[]> {
  return invoke<AudioDevice[]>("refresh_devices");
}

export async function quitApp(): Promise<void> {
  return invoke("quit_app");
}
