// Small text helpers.

/** A duration in words: "less than a minute", "24 min", "3 h 5 min", "2 days". */
export function ago(ms: number): string {
  const m = Math.floor(ms / 60_000);
  if (m < 1) return "less than a minute";
  if (m < 60) return `${m} min`;
  if (m < 1440) return m % 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m / 60} h`;
  return m < 2880 ? "1 day" : `${Math.floor(m / 1440)} days`;
}

/** Minutes and seconds, such as 1:05. */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** Pasted text as the shell should get it. A program that asked for bracketed paste gets the
 *  markers, and an end marker inside the text is removed so it cannot break out. */
export function pasteBytes(text: string, bracketed: boolean): string {
  let t = text.replace(/\r\n|\n/g, "\r");
  if (!bracketed) return t;
  // Repeat: removing one marker can join two halves into another.
  while (t.includes("\x1b[201~")) t = t.replaceAll("\x1b[201~", "");
  return `\x1b[200~${t}\x1b[201~`;
}

/** More than one line: a shell would run it at once, so the user is asked first. */
export const needsPasteCheck = (text: string) => /[\r\n]/.test(text);

/** Text xterm sends by itself (focus, device and colour reports), not typed by anyone. */
export const isReply = (data: string) => /^\x1b(\[[IO]$|\[[?>]?[\d;]*[cnRy]$|\[\?[\d;]*\$y$|\]|P)/.test(data);
