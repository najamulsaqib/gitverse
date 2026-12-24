import { useEffect } from "react";
import "@/App.css";
import { AddAccountWizard } from "@/components/ProfileSetup/AddAccountWizard";
import { EditAccountModal } from "@/components/ProfileSetup/EditAccountModal";
import { DeleteAccountModal } from "@/components/Profiles/DeleteAccountModal";
import { ProfilesView } from "@/components/Profiles/ProfilesView";
import { SetupGate } from "@/components/SetupGate/SetupGate";
import { Toast } from "@/components/shared/Toast";
import { getWidgetVisible, onAddIdentity, onSwitchFailed, onWidgetVisibility } from "@/hooks/useWidget";
import { syncProfiles, useProfilesStore } from "@/store/profiles";
import { useUiStore } from "@/store/ui";

const BACKDROP =
  "relative h-screen w-screen overflow-hidden bg-[radial-gradient(1200px_700px_at_18%_-10%,#1a1636_0%,#0a0913_55%,#07060d_100%)]";

function App() {
  const addAccountModalOpen = useUiStore((s) => s.addAccountModalOpen);
  const editAccountId = useUiStore((s) => s.editAccountId);
  const deleteAccountId = useUiStore((s) => s.deleteAccountId);
  const toast = useUiStore((s) => s.toast);
  const loaded = useProfilesStore((s) => s.loaded);
  const loadError = useProfilesStore((s) => s.loadError);
  const hasAccounts = useProfilesStore((s) => s.accounts.length > 0);

  useEffect(() => {
    const ui = useUiStore.getState();
    useProfilesStore.getState().loadProfiles();
    getWidgetVisible().then(ui.setWidgetVisible);

    const unlisteners = [
      syncProfiles(),
      onWidgetVisibility(ui.setWidgetVisible),
      onAddIdentity(ui.openAddAccount),
      onSwitchFailed((e) => ui.showToast({ title: "Failed to switch identity", sub: e, color: "#e8506e" })),
    ];
    return () => unlisteners.forEach((u) => u.then((fn) => fn()));
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      // Always swallow Escape so the webview's default action (exiting macOS
      // native fullscreen) never fires. Then close the topmost overlay, if any.
      e.preventDefault();
      const ui = useUiStore.getState();
      if (ui.deleteAccountId) ui.closeDeleteAccount();
      else if (ui.editAccountId) ui.closeEditAccount();
      else if (ui.addAccountModalOpen) ui.closeAddAccount();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  if (loadError) {
    return (
      <div className={`${BACKDROP} grid place-items-center`}>
        <div className="max-w-110 text-center">
          <h1 className="text-[16px] font-semibold">Couldn't read your profiles</h1>
          <p className="mt-2 text-[13px] text-text-2">
            Check <code className="font-mono text-indigo-light">~/.gitverse/profiles.json</code>, then reopen GitVerse.
          </p>
          <p className="mt-2 text-[12px] font-mono text-red select-text">{loadError}</p>
        </div>
      </div>
    );
  }

  if (!loaded) return <div className={BACKDROP} />;
  if (!hasAccounts) return <SetupGate />;

  return (
    <div className={BACKDROP} onContextMenu={(e) => e.preventDefault()}>
      <ProfilesView />
      {addAccountModalOpen && <AddAccountWizard />}
      {editAccountId && <EditAccountModal />}
      {deleteAccountId && <DeleteAccountModal />}
      <Toast toast={toast} />
    </div>
  );
}

export default App;
