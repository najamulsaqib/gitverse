// Shared types for GitVerse — mirrors the Rust models in
// src-tauri/src/models.rs (camelCase on both sides via serde rename_all).

export interface Account {
  id: string;
  label: string;
  kind: string;
  name: string;
  handle: string;
  email: string;
  color: string;
  icon: string;
  host: string;
  key: string;
  fp: string;
}

export interface SshKeyInfo {
  name: string;
  keyType: string;
  publicKey: string;
  comment: string;
  fingerprint: string;
}

export interface ProfilesData {
  profiles: Account[];
  activeId: string | null;
}

export interface ToastMessage {
  id: number;
  title: string;
  sub?: string;
  color?: string;
}
