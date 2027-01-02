// Keyboard shortcuts the user can change. Settings store only the changed ones,
// as text such as "Ctrl+Shift+T"; an empty text means "not set".

export const ACTIONS = [
  { id: "connect", group: "Sessions", name: "New connection", combo: "Ctrl+Shift+N" },
  { id: "shell", group: "Sessions", name: "Open a local shell", combo: "Ctrl+Shift+T" },
  { id: "next", group: "Sessions", name: "Next session", combo: "Ctrl+Tab" },
  { id: "prev", group: "Sessions", name: "Previous session", combo: "Ctrl+Shift+Tab" },
  { id: "close", group: "Sessions", name: "Close session", combo: "Ctrl+Shift+W" },
  { id: "split", group: "Sessions", name: "Split view", combo: "Ctrl+Shift+D" },
  { id: "find", group: "Sessions", name: "Search the terminal", combo: "Ctrl+Shift+F" },
  { id: "copy", group: "Sessions", name: "Copy selected text", combo: "Ctrl+Shift+C" },
  { id: "paste", group: "Sessions", name: "Paste", combo: "Ctrl+V" },
  { id: "hosts", group: "Window", name: "Show or hide hosts sidebar", combo: "Ctrl+Shift+B" },
  { id: "panel", group: "Window", name: "Show or hide agent panel", combo: "Ctrl+Shift+E" },
  { id: "palette", group: "Window", name: "Find a host or command", combo: "Ctrl+Shift+P" },
  { id: "view", group: "Agents", name: "Switch between Terminal and Agent view", combo: "Ctrl+Shift+A" },
  { id: "allow", group: "Agents", name: "Allow once", combo: "Ctrl+Shift+Y" },
  { id: "deny", group: "Agents", name: "Deny", combo: "Ctrl+Shift+X" },
  { id: "share", group: "Agents", name: "Share this session", combo: "Ctrl+Shift+S" },
  { id: "pause", group: "Agents", name: "Pause all agents", combo: "Ctrl+Shift+Space" },
] as const;

export type ActionId = (typeof ACTIONS)[number]["id"];

/** Only the shortcuts the user changed: action id to combo text. */
export type Changed = { [id in string]?: string };

const NAMES: Record<string, string> = {
  " ": "Space", Spacebar: "Space", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
  "+": "Plus", "-": "Minus", ",": "Comma", ".": "Period", "/": "Slash", ";": "Semicolon", "'": "Quote", "[": "OpenBracket", "]": "CloseBracket", "\\": "Backslash", "`": "Backtick", "=": "Equals",
};

type KeyPress = Pick<KeyboardEvent, "ctrlKey" | "metaKey" | "altKey" | "shiftKey" | "key" | "code">;

/** Combo text of a key press. Empty for modifier keys alone. */
export function comboOf(e: KeyPress): string {
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "Dead", "Process", "Unidentified"].includes(e.key)) return "";
  // Digits come from the key itself: with Shift they would read as ! or @.
  const digit = /^Digit(\d)$/.exec(e.code)?.[1];
  const key = digit ?? NAMES[e.key] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key);
  return [(e.ctrlKey || e.metaKey) && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", key].filter(Boolean).join("+");
}

const keyOf = (combo: string) => combo.split("+").pop() ?? "";

/** A shortcut must not swallow ordinary typing: it needs Ctrl or Alt, or is a function key. */
export const isUsable = (combo: string) => /^(Ctrl|Alt)\+/.test(combo) || /^F\d{1,2}$/.test(keyOf(combo));

/** True for combos such as Ctrl+R that programs in the shell also use. */
export const stealsFromShell = (combo: string) => /^Ctrl\+.$/.test(combo);

/** The combo in force for an action ("" = not set). */
export function comboFor(changed: Changed, id: ActionId): string {
  return changed[id] ?? ACTIONS.find((a) => a.id === id)!.combo;
}

export function actionFor(changed: Changed, combo: string): ActionId | undefined {
  return combo ? ACTIONS.find((a) => comboFor(changed, a.id) === combo)?.id : undefined;
}

/** Another action that already uses this combo. */
export function clash(changed: Changed, id: ActionId, combo: string): ActionId | undefined {
  return combo ? ACTIONS.find((a) => a.id !== id && comboFor(changed, a.id) === combo)?.id : undefined;
}

/** The changed shortcuts after setting one. The default is not stored. */
export function assign(changed: Changed, id: ActionId, combo: string): Changed {
  const { [id]: _, ...rest } = changed;
  return combo === ACTIONS.find((a) => a.id === id)!.combo ? rest : { ...rest, [id]: combo };
}
