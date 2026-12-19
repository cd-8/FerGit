// FerGit as a panel inside another program's window (the host): on one repository, without tabs, and
// with the host's own shortcuts handed back to it. The backend's side is src-tauri/src/panel.rs.

/** What the panel shows; `null` when FerGit runs in a window of its own. */
export interface Panel {
  repository: string;
}

/** Reads the query the backend opens a panel's page with. */
export function parsePanel(search: string): Panel | null {
  const repository = new URLSearchParams(search).get("panel");
  return repository ? { repository } : null;
}

export const panel: Panel | null = parsePanel(globalThis.location?.search ?? "");

/** What `hostChord` needs from a keyboard event. */
export interface ChordPress {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  /** AltGr is down: it types characters, though it reports Ctrl and Alt. */
  altGraph: boolean;
  /** The press targets a text field. */
  editable: boolean;
}

const KEY_NAMES: Record<string, string> = {
  ArrowLeft: "left",
  ArrowRight: "right",
  ArrowUp: "up",
  ArrowDown: "down",
  Enter: "enter",
  End: "end",
  Home: "home",
  PageDown: "pagedown",
  PageUp: "pageup",
  Tab: "tab",
  " ": "space",
};
/** Ctrl chords that are about tabs and settings, which a panel leaves to its host. */
const HOST_CTRL_KEYS = new Set(["tab", "t", "w", ","]);
/** Ctrl+Shift chords that edit text, and stay in a text field. */
const EDITING_KEYS = new Set(["v", "z", "left", "right", "up", "down", "home", "end"]);

/**
 * The chord to hand to the host for a press, like `ctrl+shift+g`, or `null` for one that is FerGit's.
 * The host's are those FerGit has no use for in a panel: every Alt and Ctrl+Shift chord, the tab and
 * settings chords, and F11. The host does nothing for those it has no use for either.
 */
export function hostChord(press: ChordPress): string | null {
  const { ctrlKey: ctrl, shiftKey: shift, altKey: alt } = press;
  if (press.metaKey || press.altGraph) return null;
  const key = KEY_NAMES[press.key] ?? (/^(.|F\d{1,2})$/u.test(press.key) ? press.key.toLowerCase() : null);
  if (key === null) return null;
  const isHosts = alt || (ctrl && shift) || (ctrl && HOST_CTRL_KEYS.has(key)) || key === "f11";
  if (!isHosts || (press.editable && ctrl && shift && !alt && EDITING_KEYS.has(key))) return null;
  return [ctrl && "ctrl", alt && "alt", shift && "shift", key].filter(Boolean).join("+");
}
