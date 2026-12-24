import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Account, ProfilesData, SshKeyInfo } from "@/types";

export function generateSshKey(name: string, email: string): Promise<SshKeyInfo> {
  return invoke<SshKeyInfo>("generate_ssh_key", { name, email });
}

export function listSshKeys(): Promise<SshKeyInfo[]> {
  return invoke<SshKeyInfo[]>("list_ssh_keys");
}

export function getProfiles(): Promise<ProfilesData> {
  return invoke<ProfilesData>("get_profiles");
}

export function addProfile(profile: Account): Promise<ProfilesData> {
  return invoke<ProfilesData>("add_profile", { profile });
}

export function updateProfile(profile: Account): Promise<ProfilesData> {
  return invoke<ProfilesData>("update_profile", { profile });
}

export function removeProfile(id: string): Promise<ProfilesData> {
  return invoke<ProfilesData>("remove_profile", { id });
}

export function setActiveProfile(id: string): Promise<ProfilesData> {
  return invoke<ProfilesData>("set_active_profile", { id });
}

/** Fires in every window whenever the saved profiles or the active one change. */
export function onProfilesChanged(handler: (data: ProfilesData) => void): Promise<UnlistenFn> {
  return listen<ProfilesData>("profiles-changed", (e) => handler(e.payload));
}
