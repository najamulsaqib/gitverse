import { create } from "zustand";
import {
  addProfile,
  getProfiles,
  onProfilesChanged,
  removeProfile,
  setActiveProfile,
  updateProfile,
} from "@/hooks/useProfile";
import type { Account, ProfilesData } from "@/types";

interface ProfilesState {
  accounts: Account[];
  activeId: string;
  loaded: boolean;
  /** Why the profiles could not be read, if they couldn't. */
  loadError: string | null;
  loadProfiles: () => Promise<void>;
  switchAccount: (id: string) => Promise<void>;
  addAccount: (account: Account) => Promise<void>;
  updateAccount: (account: Account) => Promise<void>;
  deleteAccount: (id: string) => Promise<void>;
}

const fromData = (data: ProfilesData) => ({
  accounts: data.profiles,
  activeId: data.activeId ?? "",
  loaded: true,
  loadError: null,
});

export const useProfilesStore = create<ProfilesState>((set, get) => ({
  accounts: [],
  activeId: "",
  loaded: false,
  loadError: null,

  loadProfiles: async () => {
    try {
      set(fromData(await getProfiles()));
    } catch (e) {
      set({ loadError: String(e) });
    }
  },

  switchAccount: async (id) => {
    if (id === get().activeId) return;
    set(fromData(await setActiveProfile(id)));
  },

  addAccount: async (account) => set(fromData(await addProfile(account))),
  updateAccount: async (account) => set(fromData(await updateProfile(account))),
  deleteAccount: async (id) => set(fromData(await removeProfile(id))),
}));

/** Keep this window in step with changes made from the other one. */
export const syncProfiles = () => onProfilesChanged((data) => useProfilesStore.setState(fromData(data)));
