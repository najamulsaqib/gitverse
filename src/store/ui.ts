import { create } from "zustand";
import type { ToastMessage } from "@/types";

interface UiState {
  addAccountModalOpen: boolean;
  editAccountId: string | null;
  deleteAccountId: string | null;
  /** `null` when the system manages the widget (macOS). */
  widgetVisible: boolean | null;
  toast: ToastMessage | null;
  openAddAccount: () => void;
  closeAddAccount: () => void;
  openEditAccount: (id: string) => void;
  closeEditAccount: () => void;
  openDeleteAccount: (id: string) => void;
  closeDeleteAccount: () => void;
  setWidgetVisible: (visible: boolean | null) => void;
  showToast: (toast: Omit<ToastMessage, "id">) => void;
}

let toastTimer: ReturnType<typeof setTimeout> | null = null;

export const useUiStore = create<UiState>((set) => ({
  addAccountModalOpen: false,
  editAccountId: null,
  deleteAccountId: null,
  widgetVisible: null,
  toast: null,

  openAddAccount: () => set({ addAccountModalOpen: true }),
  closeAddAccount: () => set({ addAccountModalOpen: false }),
  openEditAccount: (id) => set({ editAccountId: id }),
  closeEditAccount: () => set({ editAccountId: null }),
  openDeleteAccount: (id) => set({ deleteAccountId: id }),
  closeDeleteAccount: () => set({ deleteAccountId: null }),
  setWidgetVisible: (visible) => set({ widgetVisible: visible }),

  showToast: (toast) => {
    if (toastTimer) clearTimeout(toastTimer);
    set({ toast: { ...toast, id: Date.now() } });
    toastTimer = setTimeout(() => set({ toast: null }), 3400);
  },
}));
