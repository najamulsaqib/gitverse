import { Button } from "@/components/shared/Button";
import { IconButton } from "@/components/shared/IconButton";
import { Modal } from "@/components/shared/Modal";
import { IcKey, IcTrash, IcX } from "@/components/shared/icons";
import { useProfilesStore } from "@/store/profiles";
import { useUiStore } from "@/store/ui";

export function DeleteAccountModal() {
  const id = useUiStore((s) => s.deleteAccountId);
  const close = useUiStore((s) => s.closeDeleteAccount);
  const showToast = useUiStore((s) => s.showToast);
  const account = useProfilesStore((s) => s.accounts.find((a) => a.id === id));

  if (!account) return null;

  const confirmDelete = async () => {
    try {
      await useProfilesStore.getState().deleteAccount(account.id);
      close();
      showToast({ title: `${account.label} removed`, sub: "Profile deleted", color: account.color });
    } catch (e) {
      showToast({ title: "Failed to delete profile", sub: String(e), color: "#e8506e" });
    }
  };

  return (
    <Modal onClose={close} className="w-100 max-w-[calc(100%-40px)]">
      <div className="relative">
        <IconButton
          className="absolute top-3.5 right-3.5 w-7.5 h-7.5 rounded-lg z-2 text-text-3 hover:bg-surface-2 hover:text-text"
          onClick={close}
        >
          <IcX s={15} />
        </IconButton>
        <div className="pt-6.5 px-7 pb-5 flex flex-col gap-3.5">
          <h2 className="text-[19px] font-semibold tracking-[-0.01em]">Delete {account.label}?</h2>
          <p className="text-[13px] text-text-2 leading-[1.55] -mt-1">
            This removes the profile from GitVerse. If it is active, your current git and SSH config stay as they are
            until you switch to another profile.
          </p>
          <div className="flex items-start gap-2.25 text-[12.5px] text-text-2 leading-normal bg-bg border border-border-soft rounded-[10px] py-2.75 px-3.25">
            <span className="flex-none mt-px text-teal">
              <IcKey s={14} />
            </span>
            <span>
              The SSH key <code className="font-mono text-[11.5px] text-indigo-light">~/.ssh/{account.key}</code> is not
              deleted — it stays in place and can be reused for another profile or removed manually.
            </span>
          </div>
        </div>
      </div>
      <div className="flex items-center justify-end gap-2.25 px-6 py-3.5 border-t border-border-soft bg-[#13111f]">
        <Button variant="ghost" onClick={close}>
          Cancel
        </Button>
        <button
          className="flex items-center gap-1.75 px-4.5 py-2.25 rounded-lg text-[13px] font-semibold text-white bg-linear-to-b from-red to-[#c43d57] transition-all shadow-[0_6px_18px_-8px_rgba(232,80,110,0.6)] hover:brightness-110"
          onClick={confirmDelete}
        >
          <IcTrash s={14} /> Delete profile
        </button>
      </div>
    </Modal>
  );
}
