/** The live timers: the entry page's countdown and the clock banner. */
import { $, $$, store } from "./dom.ts";
import { countdownText, dayAndWeek, durationParts, pad, utcOffset } from "./format.ts";

const TWELVE_HOUR_KEY = "clock:12h";

let entryTimer: ReturnType<typeof setInterval> | undefined;
let clockTimer: ReturnType<typeof setTimeout> | undefined;

/** Ticks the entry page timer (days, hours, minutes, seconds), if there is one. */
export function startEntryTimer(): void {
  clearInterval(entryTimer);
  const timer = $(".timer[data-target]");
  if (!timer) return;
  const target = Date.parse(timer.dataset["target"] ?? "");
  const blocks = $$(".block .num", timer);
  const tick = (): void => {
    const diff = Math.round((target - Date.now()) / 1000);
    timer.classList.toggle("past", diff < 0);
    durationParts(diff).forEach((v, i) => {
      const block = blocks[i];
      if (block) block.textContent = i === 0 ? String(v) : pad(v);
    });
  };
  tick();
  entryTimer = setInterval(tick, 1000);
}

/** Ticks the clock banner, waking just after each whole second. */
export function startClock(): void {
  clearTimeout(clockTimer);
  const clock = $(".clock[data-zone]");
  if (!clock) return;
  const tick = (): void => {
    if (!document.body.contains(clock)) return;
    renderClock(clock);
    clockTimer = setTimeout(tick, 1000 - (Date.now() % 1000) + 15);
  };
  tick();
}

/** Flips the clock between 12 and 24 hour and saves the choice. */
export function toggleTwelveHour(clock: HTMLElement): void {
  store.set(TWELVE_HOUR_KEY, store.get(TWELVE_HOUR_KEY) === "1" ? "0" : "1");
  renderClock(clock);
}

type Parts = Partial<Record<Intl.DateTimeFormatPartTypes, string>>;

function zoneParts(zone: string, now: Date, twelveHour: boolean): Parts {
  const format = new Intl.DateTimeFormat("en-US", {
    timeZone: zone,
    hourCycle: twelveHour ? "h12" : "h23",
    year: "numeric",
    month: "numeric",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    timeZoneName: "short",
  });
  return Object.fromEntries(format.formatToParts(now).map((p) => [p.type, p.value]));
}

function zoneOffset(zone: string, now: Date): string | undefined {
  return new Intl.DateTimeFormat("en-US", { timeZone: zone, timeZoneName: "longOffset" })
    .formatToParts(now)
    .find((p) => p.type === "timeZoneName")?.value;
}

function renderClock(clock: HTMLElement): void {
  const zone = clock.dataset["zone"] ?? "UTC";
  const twelveHour = store.get(TWELVE_HOUR_KEY) === "1";
  const now = new Date();
  const parts = zoneParts(zone, now, twelveHour);
  const set = (selector: string, text: string): void => {
    const el = $(selector, clock);
    if (el) el.textContent = text;
  };
  const hour = twelveHour ? String(Number(parts.hour)) : (parts.hour ?? "");
  set(".clock-hm", `${hour}:${parts.minute ?? ""}`);
  set(".clock-sec", `:${parts.second ?? ""}`);
  set(".clock-ampm", twelveHour ? (parts.dayPeriod ?? "") : "");
  set(".clock-date", new Intl.DateTimeFormat("en-US", { timeZone: zone, dateStyle: "full" }).format(now));
  set(".clock-abbr", parts.timeZoneName ?? "");
  set(".clock-offset", utcOffset(zoneOffset(zone, now)));
  set(".clock-zulu", `${now.toISOString().slice(11, 19)}Z`);
  const { day, week } = dayAndWeek(Number(parts.year), Number(parts.month), Number(parts.day));
  set(".clock-doy", `Day ${day}`);
  set(".clock-week", `Week ${week}`);
  clock.classList.toggle("h12", twelveHour);
  const next = $(".clock-next[data-target]", clock);
  if (next) {
    const left = (Date.parse(next.dataset["target"] ?? "") - now.getTime()) / 1000;
    set(".clock-next-left", countdownText(left));
  }
}
