import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** `null` on macOS, where people add and remove the widget in the system gallery. */
export function getWidgetVisible(): Promise<boolean | null> {
  return invoke<boolean | null>("get_widget_visible");
}

export function setWidgetVisible(visible: boolean): Promise<void> {
  return invoke("set_widget_visible", { visible });
}

export function openMainWindow(): Promise<void> {
  return invoke("open_main_window");
}

/** The widget was shown or hidden, from any window or the app menu. */
export function onWidgetVisibility(handler: (visible: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>("widget-visibility", (e) => handler(e.payload));
}

/** A click in the macOS widget could not switch the profile. */
export function onSwitchFailed(handler: (error: string) => void): Promise<UnlistenFn> {
  return listen<string>("switch-failed", (e) => handler(e.payload));
}

/** "Add Identity…" was picked from the app menu. */
export function onAddIdentity(handler: () => void): Promise<UnlistenFn> {
  return listen("add-identity", handler);
}
