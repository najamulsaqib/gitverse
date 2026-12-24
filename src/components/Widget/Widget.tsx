import { useEffect, useState } from "react";
import "@/App.css";
import { Avatar } from "@/components/shared/Avatar";
import { IconButton } from "@/components/shared/IconButton";
import { IcCheck, IcSettings, IcX } from "@/components/shared/icons";
import { openMainWindow, setWidgetVisible } from "@/hooks/useWidget";
import { syncProfiles, useProfilesStore } from "@/store/profiles";

const HEADER_BUTTON = "w-6 h-6 rounded-md text-text-3 hover:bg-surface-2 hover:text-text";

/** The desktop widget: one click on a profile makes it the active identity.
 * Row and header heights are mirrored in src-tauri/src/commands/widget.rs,
 * which sizes the window. */
export function Widget() {
  const accounts = useProfilesStore((s) => s.accounts);
  const activeId = useProfilesStore((s) => s.activeId);
  const switchAccount = useProfilesStore((s) => s.switchAccount);
  const [pendingId, setPendingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    useProfilesStore.getState().loadProfiles();
    const unlisten = syncProfiles();
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const run = async (action: () => Promise<void>) => {
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
  };

  const activate = async (id: string) => {
    setPendingId(id);
    await run(() => switchAccount(id));
    setPendingId(null);
  };

  return (
    <div
      data-widget
      className="h-screen flex flex-col bg-bg border border-border rounded-xl overflow-hidden"
      onContextMenu={(e) => e.preventDefault()}
    >
      <header data-tauri-drag-region className="flex-none h-8.5 flex items-center gap-0.5 pl-3 pr-1.5 cursor-grab">
        <span
          className={`flex-1 truncate text-[11.5px] font-semibold pointer-events-none ${error ? "text-red" : "text-text-3"}`}
        >
          {error ? "Something went wrong" : "GitVerse"}
        </span>
        <IconButton
          className={HEADER_BUTTON}
          title="Manage profiles"
          aria-label="Manage profiles"
          onClick={() => run(openMainWindow)}
        >
          <IcSettings s={13} />
        </IconButton>
        <IconButton
          className={HEADER_BUTTON}
          title="Hide widget"
          aria-label="Hide widget"
          onClick={() => run(() => setWidgetVisible(false))}
        >
          <IcX s={13} />
        </IconButton>
      </header>
      {error && (
        <p className="flex-none px-3 pb-1.5 text-[11px] text-red line-clamp-2" title={error}>
          {error}
        </p>
      )}
      <div className="flex-1 min-h-0 overflow-y-auto scrollbar-none px-1.5 pb-1.5">
        {accounts.map((a) => {
          const active = a.id === activeId;
          return (
            <button
              key={a.id}
              aria-pressed={active}
              title={active ? `${a.label} is active` : `Switch to ${a.label}`}
              className={`w-full h-11.5 flex items-center gap-2.5 px-2 rounded-lg text-left transition-colors ${active ? "bg-surface-2" : "hover:bg-surface"} ${pendingId === a.id ? "animate-pulse" : ""}`}
              disabled={pendingId !== null}
              onClick={() => !active && activate(a.id)}
            >
              <Avatar acc={a} size={28} />
              <span className="flex-1 min-w-0">
                <span className="block text-[12.5px] font-semibold truncate">{a.label}</span>
                <span className="block text-[11px] text-text-3 truncate">{a.email}</span>
              </span>
              {active && <IcCheck s={14} sw={2.4} className="flex-none text-teal" />}
            </button>
          );
        })}
      </div>
    </div>
  );
}
