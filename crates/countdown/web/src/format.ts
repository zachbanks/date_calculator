/**
 * Pure helpers: time math, labels and text parsing. No DOM access, so
 * they run under `node --test`.
 */

/** Days, hours, minutes and seconds in a span of seconds (sign dropped). */
export type DurationParts = [days: number, hours: number, minutes: number, seconds: number];

export const pad = (n: number): string => String(n).padStart(2, "0");

/** Splits `seconds` (sign dropped) into days, hours, minutes, seconds. */
export function durationParts(seconds: number): DurationParts {
  const s = Math.abs(Math.round(seconds));
  return [Math.floor(s / 86400), Math.floor(s / 3600) % 24, Math.floor(s / 60) % 60, s % 60];
}

/** "3d 15:47:52", or "15:47:52" with no whole days. Past spans read as 0. */
export function countdownText(seconds: number): string {
  const [days, h, m, s] = durationParts(Math.max(0, seconds));
  const hms = `${pad(h)}:${pad(m)}:${pad(s)}`;
  return days ? `${days}d ${hms}` : hms;
}

/** An Intl "longOffset" name as a label: "GMT-04:00" is "UTC−4", "GMT" is "UTC±0". */
export function utcOffset(gmt: string | undefined): string {
  const m = /GMT([+-])(\d{2}):?(\d{2})?/.exec(gmt ?? "");
  if (!m) return "UTC±0";
  const sign = m[1] === "-" ? "−" : "+";
  const minutes = m[3] && m[3] !== "00" ? `:${m[3]}` : "";
  return `UTC${sign}${Number(m[2])}${minutes}`;
}

/** The day of the year and the ISO 8601 week of a calendar date. */
export function dayAndWeek(year: number, month: number, day: number): { day: number; week: number } {
  const date = Date.UTC(year, month - 1, day);
  const dayOfYear = Math.round((date - Date.UTC(year, 0, 1)) / 86400000) + 1;
  // The ISO week is the week of the Thursday in the same Monday-first week.
  const thursday = new Date(date);
  thursday.setUTCDate(thursday.getUTCDate() + 4 - (thursday.getUTCDay() || 7));
  const yearStart = Date.UTC(thursday.getUTCFullYear(), 0, 1);
  const week = Math.ceil(((thursday.getTime() - yearStart) / 86400000 + 1) / 7);
  return { day: dayOfYear, week };
}

/** A typed date's "YYYY-MM-DD" for a date input, or "" when it isn't a plain date. */
export function textToIso(text: string): string {
  const yearFirst = /^(\d{4})[-/](\d{1,2})[-/](\d{1,2})/.exec(text.trim());
  if (yearFirst) return isoDate(yearFirst[1], yearFirst[2], yearFirst[3]);
  const monthFirst = /^(\d{1,2})[/.-](\d{1,2})[/.-](\d{2,4})/.exec(text.trim());
  if (monthFirst) {
    const year = monthFirst[3]?.length === 2 ? `20${monthFirst[3]}` : monthFirst[3];
    return isoDate(year, monthFirst[1], monthFirst[2]);
  }
  return "";
}

function isoDate(year = "", month = "", day = ""): string {
  return `${year}-${month.padStart(2, "0")}-${day.padStart(2, "0")}`;
}

/** A time typed after (or instead of) a date: "9pm", "21:30", "at 9:30am PST". */
const TYPED_TIME = /(?:^|\s)((?:at\s+|@\s*)?(?:\d{1,2}(?::\d{2})?\s*(?:am|pm)|\d{1,2}:\d{2}|\d{4}hrs)\b.*)$/i;

/** The field's new text after a date is picked: the picked date plus any typed time. */
export function withPickedDate(fieldText: string, pickedIso: string): string {
  const [year, month, day] = pickedIso.split("-").map(Number);
  const time = TYPED_TIME.exec(fieldText.trim())?.[1] ?? "";
  return `${month}/${day}/${year}${time ? ` ${time}` : ""}`;
}

/** How well `text` matches the lowercased query: 3 prefix, 2 substring, 1 in order, 0 none. */
export function score(text: string, query: string): number {
  const haystack = text.toLowerCase();
  if (!query) return 1;
  if (haystack.startsWith(query)) return 3;
  if (haystack.includes(query)) return 2;
  let matched = 0;
  for (const ch of haystack) if (ch === query[matched]) matched++;
  return matched === query.length ? 1 : 0;
}

/**
 * The text of a shown value made of pieces, as it reads: ":07" joins the
 * piece before it, other pieces get one space ("2:32:07 PM").
 */
export function shownText(pieces: string[]): string {
  return pieces
    .map((p) => p.replace(/\s+/g, " ").trim())
    .filter(Boolean)
    .reduce((text, p) => (!text ? p : p.startsWith(":") ? text + p : `${text} ${p}`), "");
}
