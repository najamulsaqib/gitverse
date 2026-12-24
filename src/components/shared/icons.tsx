// GitVerse — icon set, built on lucide-react (https://lucide.dev/icons/).

import {
  Check,
  ChevronDown,
  Copy,
  Globe,
  KeyRound,
  Lock,
  Pencil,
  Plus,
  RefreshCw,
  Settings,
  Terminal,
  Trash2,
  X,
  type LucideIcon,
} from "lucide-react";

interface IconProps {
  s?: number;
  sw?: number;
  className?: string;
}

function icon(Lucide: LucideIcon) {
  return ({ s = 16, sw = 1.6, className }: IconProps) => (
    <Lucide size={s} strokeWidth={sw} className={className} aria-hidden="true" />
  );
}

export const IcSync = icon(RefreshCw);
export const IcChevron = icon(ChevronDown);
export const IcCheck = icon(Check);
export const IcPlus = icon(Plus);
export const IcLock = icon(Lock);
export const IcGlobe = icon(Globe);
export const IcCopy = icon(Copy);
export const IcKey = icon(KeyRound);
export const IcX = icon(X);
export const IcTerminal = icon(Terminal);
export const IcSettings = icon(Settings);
export const IcEdit = icon(Pencil);
export const IcTrash = icon(Trash2);
