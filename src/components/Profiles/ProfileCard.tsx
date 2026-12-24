import { useState } from "react";
import { Avatar } from "@/components/shared/Avatar";
import { IconButton } from "@/components/shared/IconButton";
import { IcCheck, IcEdit, IcGlobe, IcKey, IcTrash } from "@/components/shared/icons";
import { useProfilesStore } from "@/store/profiles";
import { useUiStore } from "@/store/ui";
import type { Account } from "@/types";

export function ProfileCard({ account, active }: { account: Account; active: boolean }) {
  const switchAccount = useProfilesStore((s) => s.switchAccount);
  const openEditAccount = useUiStore((s) => s.openEditAccount);
  const openDeleteAccount = useUiStore((s) => s.openDeleteAccount);
  const showToast = useUiStore((s) => s.showToast);
  const [switching, setSwitching] = useState(false);

  const activate = async () => {
    setSwitching(true);
    try {
      await switchAccount(account.id);
      showToast({
        title: `Active identity → ${account.label}`,
        sub: `Commits now use ${account.email}`,
        color: account.color,
      });
    } catch (e) {
      showToast({ title: "Failed to switch identity", sub: String(e), color: "#e8506e" });
    } finally {
      setSwitching(false);
    }
  };

  return (
    <article
      className="flex-none flex items-center gap-4 bg-surface border border-border rounded-xl px-4 py-3.5"
      style={active ? { borderColor: account.color } : undefined}
    >
      <Avatar acc={account} size={42} />
      <div className="flex-1 min-w-0">
        <h2 className="text-[14px] font-semibold truncate">{account.label}</h2>
        <p className="text-[12.5px] text-text-2 truncate select-text">
          {account.name} · {account.email}
        </p>
        <p className="flex items-center gap-3.5 mt-1 text-[11.5px] text-text-3 font-mono">
          <span className="flex items-center gap-1.25 flex-none">
            <IcGlobe s={12} /> {account.host}
          </span>
          <span className="flex items-center gap-1.25 min-w-0" title={account.fp}>
            <IcKey s={12} className="flex-none" /> <span className="truncate">{account.key}</span>
          </span>
        </p>
      </div>
      {active ? (
        <span className="flex items-center gap-1.5 px-3 text-[12.5px] font-semibold text-teal">
          <IcCheck s={14} sw={2.4} /> Active
        </span>
      ) : (
        <button
          className="px-3.5 py-1.75 rounded-lg border border-border bg-surface-2 text-[12.5px] font-semibold text-text-2 transition-colors enabled:hover:border-indigo enabled:hover:text-text disabled:opacity-60"
          disabled={switching}
          onClick={activate}
        >
          {switching ? "Switching…" : "Switch"}
        </button>
      )}
      <div className="flex gap-1">
        <IconButton
          className="w-8 h-8 rounded-lg text-text-3 hover:bg-surface-2 hover:text-text"
          title="Edit profile"
          aria-label={`Edit ${account.label}`}
          onClick={() => openEditAccount(account.id)}
        >
          <IcEdit s={14} />
        </IconButton>
        <IconButton
          className="w-8 h-8 rounded-lg text-text-3 hover:bg-red/10 hover:text-red"
          title="Delete profile"
          aria-label={`Delete ${account.label}`}
          onClick={() => openDeleteAccount(account.id)}
        >
          <IcTrash s={14} />
        </IconButton>
      </div>
    </article>
  );
}
