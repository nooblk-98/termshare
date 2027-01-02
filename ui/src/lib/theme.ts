// Colours of the app and the terminal. Components use them as CSS variables.

import type { TerminalTheme } from "./bindings/TerminalTheme";

export type Tokens = {
  dark: boolean;
  /** Window background, input fields. */
  bg: string;
  /** Sidebars, cards, dialogs. */
  side: string;
  /** Terminal and code blocks. */
  term: string;
  /** Hover and selection. */
  raise: string;
  line: string;
  fg: string;
  /** Secondary text and icons. */
  mut: string;
  /** Command output. */
  out: string;
  ok: string;
  ask: string;
  onask: string;
  no: string;
  /** Main button. */
  solid: string;
  onsolid: string;
  /** Everything an agent does. */
  agent: string;
  onagent: string;
};

const AGENT = { agent: "#8FA8FF", onagent: "#10162B" };

export const APP_THEMES: { id: string; name: string; tokens: Tokens }[] = [
  {
    id: "graphite",
    name: "Graphite",
    tokens: { dark: true, bg: "#171A20", side: "#1C2027", term: "#0F1217", raise: "#272C36", line: "#2E343F", fg: "#E8EBF1", mut: "#9BA4B4", out: "#C3CAD6", ok: "#6FD3A0", ask: "#F2C14E", onask: "#1B1606", no: "#FF8A80", solid: "#E8EBF1", onsolid: "#14171D", ...AGENT },
  },
  {
    id: "paper",
    name: "Paper",
    tokens: { dark: false, bg: "#EEF1F5", side: "#F7F8FA", term: "#FFFFFF", raise: "#DFE4EB", line: "#CFD6E0", fg: "#171B22", mut: "#566072", out: "#3A4352", ok: "#176B41", ask: "#855600", onask: "#FFFFFF", no: "#B3261E", solid: "#171B22", onsolid: "#FFFFFF", agent: "#3A51C4", onagent: "#FFFFFF" },
  },
  {
    id: "spruce",
    name: "Spruce",
    tokens: { dark: true, bg: "#10211F", side: "#152927", term: "#0A1716", raise: "#21403C", line: "#294A46", fg: "#E3EFEC", mut: "#96B0AB", out: "#BED0CC", ok: "#7FD9A8", ask: "#F2C14E", onask: "#1B1606", no: "#FF9388", solid: "#E3EFEC", onsolid: "#0A1716", ...AGENT },
  },
  {
    id: "high-contrast",
    name: "High contrast",
    tokens: { dark: true, bg: "#000000", side: "#000000", term: "#000000", raise: "#333333", line: "#8C8C8C", fg: "#FFFFFF", mut: "#D0D0D0", out: "#FFFFFF", ok: "#5CFF9D", ask: "#FFE14D", onask: "#000000", no: "#FF8080", solid: "#FFFFFF", onsolid: "#000000", ...AGENT },
  },
];

export const AGENT_COLORS = [
  { id: "periwinkle", name: "Periwinkle", dark: "#8FA8FF", light: "#3A51C4" },
  { id: "coral", name: "Coral", dark: "#FF9E7A", light: "#B0431C" },
  { id: "sky", name: "Sky", dark: "#6CC7F2", light: "#0F6690" },
  { id: "rose", name: "Rose", dark: "#F29AC0", light: "#A82F68" },
];

/** Tokens for a theme and an agent colour. Unknown ids use the first of each. */
export function tokens(theme: string, agent: string): Tokens {
  const t = (APP_THEMES.find((x) => x.id === theme) ?? APP_THEMES[0]!).tokens;
  const a = AGENT_COLORS.find((x) => x.id === agent) ?? AGENT_COLORS[0]!;
  return { ...t, agent: t.dark ? a.dark : a.light };
}

export function applyTokens(t: Tokens) {
  const root = document.documentElement.style;
  for (const [k, v] of Object.entries(t)) if (typeof v === "string") root.setProperty(`--${k}`, v);
  root.colorScheme = t.dark ? "dark" : "light";
}

const GROUP_DARK = ["#E58FB0", "#7CC4D8", "#B7A2F2", "#E8B36B", "#8FCB8B", "#E8957A", "#8FB2F0", "#C9C177"];
const GROUP_LIGHT = ["#A83E68", "#1F7187", "#6B4FC0", "#8A5A10", "#2F7A3B", "#A5492B", "#2F5FB3", "#6E6620"];

/** Colour of a top-level folder. Without an index: a neutral grey. */
export function groupColor(index: number | null, dark: boolean): string {
  if (index === null) return dark ? "#AEB6C4" : "#6A7485";
  return (dark ? GROUP_DARK : GROUP_LIGHT)[index % 8]!;
}

const channels = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));

/** Blend from a to b; k runs from 0 to 1. */
export function mix(a: string, b: string, k: number): string {
  const [x, y] = [channels(a), channels(b)];
  return "#" + x.map((v, i) => Math.round(v + (y[i]! - v) * k).toString(16).padStart(2, "0")).join("").toUpperCase();
}

/** WCAG contrast ratio between two opaque colours. */
export function contrast(a: string, b: string): number {
  const lum = (c: string) => {
    const [r, g, bl] = channels(c).map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r! + 0.7152 * g! + 0.0722 * bl!;
  };
  const [x, y] = [lum(a), lum(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

// ---------- terminal ----------

export type TerminalColors = { fg: string; bg: string; cursor: string; selection: string; search: string; searchCurrent: string; palette: string[] };

const preset = (id: string, name: string, c: TerminalColors) => ({ id, name, colors: c });

/** Fixed terminal themes. "app" follows the app theme and is made by `terminalColors`. */
export const TERMINAL_THEMES = [
  preset("harbor", "Harbor", {
    fg: "#E7E3DD", bg: "#111010", cursor: "#E7E3DD", selection: "#2F4A47", search: "#52431F", searchCurrent: "#926B1D",
    palette: ["#242220", "#E07A6B", "#4FAE7E", "#D99A4E", "#6C9FD4", "#C58BD6", "#5FB5AC", "#D6D0C7", "#7C766D", "#EE9586", "#6FC797", "#E8B56E", "#8DBBE8", "#D8A9E5", "#7FC9C0", "#FFFDF9"],
  }),
  preset("material-dark", "Material Dark", {
    fg: "#E2E2E9", bg: "#0C0E13", cursor: "#DCDCDC", selection: "#345CA0", search: "#4A4820", searchCurrent: "#946A1A",
    palette: ["#000000", "#CD3131", "#0DBC79", "#E5E510", "#2472C8", "#BC3FBC", "#11A8CD", "#E5E5E5", "#666666", "#F14C4C", "#23D18B", "#F5F543", "#3B8EEA", "#D670D6", "#29B8DB", "#FFFFFF"],
  }),
  preset("paper-light", "Paper Light", {
    fg: "#1D1B18", bg: "#FFFEFC", cursor: "#1D1B18", selection: "#BFDDD9", search: "#FFE58F", searchCurrent: "#FFB300",
    palette: ["#1D1B18", "#B8402F", "#2E7D4F", "#9A6B1C", "#23658F", "#8E3A8E", "#1F6F6B", "#6A655D", "#9C968C", "#D05442", "#3C9963", "#B58226", "#2F7CAE", "#A84FA8", "#2A8580", "#4A453E"],
  }),
  preset("high-contrast", "High Contrast", {
    fg: "#FFFFFF", bg: "#000000", cursor: "#FFFFFF", selection: "#333333", search: "#5A4E23", searchCurrent: "#9A6B1C",
    palette: ["#000000", "#FF5C5C", "#48FF8B", "#FFE14D", "#4DC3FF", "#FF7AFF", "#4DFFFF", "#FFFFFF", "#808080", "#FF5C5C", "#48FF8B", "#FFE14D", "#4DC3FF", "#FF7AFF", "#4DFFFF", "#FFFFFF"],
  }),
];

/** Colours of a theme: a fixed one, one the user loaded, or (any other id) those of the app. */
export function terminalColors(id: string, t: Tokens, own: TerminalTheme[] = []): TerminalColors {
  const fixed = TERMINAL_THEMES.find((x) => x.id === id);
  if (fixed) return fixed.colors;
  const o = own.find((x) => x.id === id);
  if (o) {
    const yellow = o.palette[3]!;
    return { fg: o.fg, bg: o.bg, cursor: o.cursor, selection: o.selection, search: mix(o.bg, yellow, 0.35), searchCurrent: mix(o.bg, yellow, 0.62), palette: o.palette };
  }
  const [blue, magenta, cyan] = t.dark ? ["#7FB2FF", "#D9A0E8", "#74CFDB"] : ["#1F5FB5", "#8A3A9C", "#126E80"];
  const lift = (c: string) => mix(c, t.fg, 0.25);
  const [black, white] = t.dark ? [mix(t.term, t.fg, 0.14), t.out] : [t.fg, mix(t.mut, t.term, 0.25)];
  return {
    fg: t.out,
    bg: t.term,
    cursor: t.fg,
    selection: mix(t.term, t.agent, 0.38),
    search: mix(t.term, t.ask, 0.35),
    searchCurrent: mix(t.term, t.ask, 0.62),
    palette: [black, t.no, t.ok, t.ask, blue!, magenta!, cyan!, white, t.mut, lift(t.no), lift(t.ok), lift(t.ask), lift(blue!), lift(magenta!), lift(cyan!), t.fg],
  };
}

export const TERMINAL_FONTS = [
  { id: "jetbrains-mono", name: "JetBrains Mono", css: '"JetBrains Mono"' },
  { id: "red-hat-mono", name: "Red Hat Mono", css: '"Red Hat Mono"' },
  { id: "cascadia-mono", name: "Cascadia Mono", css: '"Cascadia Mono", "Cascadia Code"' },
  { id: "consolas", name: "Consolas", css: "Consolas" },
  { id: "dejavu-sans-mono", name: "DejaVu Sans Mono", css: '"DejaVu Sans Mono", "Liberation Mono"' },
  { id: "system", name: "System monospace", css: "ui-monospace" },
];

export const fontStack = (id: string) => `${(TERMINAL_FONTS.find((f) => f.id === id) ?? TERMINAL_FONTS[0]!).css}, Consolas, monospace`;
