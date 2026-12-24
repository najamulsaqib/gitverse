import { ProfileCard } from "@/components/Profiles/ProfileCard";
import { Button } from "@/components/shared/Button";
import { IcPlus } from "@/components/shared/icons";
import { setWidgetVisible } from "@/hooks/useWidget";
import { useProfilesStore } from "@/store/profiles";
import { useUiStore } from "@/store/ui";

function WidgetToggle() {
  const visible = useUiStore((s) => s.widgetVisible);
  const showToast = useUiStore((s) => s.showToast);

  // macOS has no floating widget to toggle.
  if (visible === null) return null;

  const toggle = async () => {
    try {
      await setWidgetVisible(!visible);
    } catch (e) {
      showToast({ title: "Failed to update the widget", sub: String(e), color: "#e8506e" });
    }
  };

  return (
    <button
      role="switch"
      aria-checked={visible}
      className="flex items-center gap-2.25 text-[13px] text-text-2 transition-colors hover:text-text"
      onClick={toggle}
    >
      Desktop widget
      <span className={`w-8 h-4.5 rounded-full p-0.5 transition-colors ${visible ? "bg-teal" : "bg-surface-3"}`}>
        <span
          className={`block w-3.5 h-3.5 rounded-full bg-white transition-transform ${visible ? "translate-x-3.5" : ""}`}
        />
      </span>
    </button>
  );
}

export function ProfilesView() {
  const accounts = useProfilesStore((s) => s.accounts);
  const activeId = useProfilesStore((s) => s.activeId);
  const openAddAccount = useUiStore((s) => s.openAddAccount);

  return (
    <div className="h-full flex flex-col">
      <header className="flex-none flex items-center gap-3 px-6 py-4 border-b border-border-soft">
        <img src="/mark.svg" alt="" width={34} height={34} />
        <h1 className="flex-1 text-[17px] font-semibold tracking-[-0.01em]">Profiles</h1>
        <WidgetToggle />
        <Button
          className="flex items-center gap-1.75 ml-3 px-3.5 py-2 rounded-lg text-[13px]"
          onClick={openAddAccount}
        >
          <IcPlus s={14} sw={2} /> Add profile
        </Button>
      </header>
      <main className="flex-1 min-h-0 overflow-y-auto px-6 py-5 flex flex-col gap-2.5">
        {accounts.map((a) => (
          <ProfileCard key={a.id} account={a} active={a.id === activeId} />
        ))}
      </main>
    </div>
  );
}
