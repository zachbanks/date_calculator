// countdown widgets: the clock banner, calendar pickers beside typed
// date fields, and show/hide reference sheets. Plain JS, no build step.
(() => {
  "use strict";

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
  const store = {
    get: (k) => { try { return localStorage.getItem(k); } catch (_) { return null; } },
    set: (k, v) => { try { localStorage.setItem(k, v); } catch (_) { /* private mode */ } },
  };

  // ----- clock banner -----
  let clockTimer = null;

  // "GMT-04:00" as "UTC−4", "GMT+05:30" as "UTC+5:30", "GMT" as "UTC±0".
  function utcOffset(gmt) {
    const m = /GMT([+-])(\d{2}):?(\d{2})?/.exec(gmt || "");
    if (!m) return "UTC±0";
    const sign = m[1] === "-" ? "−" : "+";
    const mins = m[3] && m[3] !== "00" ? `:${m[3]}` : "";
    return `UTC${sign}${Number(m[2])}${mins}`;
  }

  // Day of the year and ISO week for a calendar date.
  function dayAndWeek(y, mo, d) {
    const date = Date.UTC(y, mo - 1, d);
    const day = Math.round((date - Date.UTC(y, 0, 1)) / 86400000) + 1;
    const t = new Date(date);
    const dow = t.getUTCDay() || 7;
    t.setUTCDate(t.getUTCDate() + 4 - dow);
    const yearStart = Date.UTC(t.getUTCFullYear(), 0, 1);
    const week = Math.ceil(((t - yearStart) / 86400000 + 1) / 7);
    return { day, week };
  }

  function renderClock(clock) {
    const zone = clock.dataset.zone;
    const h12 = store.get("clock:12h") === "1";
    const now = new Date();
    const parts = Object.fromEntries(new Intl.DateTimeFormat("en-US", {
      timeZone: zone, hourCycle: h12 ? "h12" : "h23", year: "numeric", month: "numeric",
      day: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit",
      timeZoneName: "short",
    }).formatToParts(now).map((p) => [p.type, p.value]));
    const offset = new Intl.DateTimeFormat("en-US", { timeZone: zone, timeZoneName: "longOffset" })
      .formatToParts(now).find((p) => p.type === "timeZoneName");
    const date = new Intl.DateTimeFormat("en-US", {
      timeZone: zone, weekday: "long", month: "long", day: "numeric", year: "numeric",
    }).format(now);
    const hour = h12 ? String(Number(parts.hour)) : parts.hour;
    const set = (sel, text) => { const el = $(sel, clock); if (el) el.textContent = text; };
    set(".clock-hm", `${hour}:${parts.minute}`);
    set(".clock-sec", `:${parts.second}`);
    set(".clock-ampm", h12 ? (parts.dayPeriod || "") : "");
    set(".clock-date", date);
    set(".clock-abbr", parts.timeZoneName);
    set(".clock-offset", utcOffset(offset && offset.value));
    set(".clock-zulu", now.toISOString().slice(11, 19) + "Z");
    const { day, week } = dayAndWeek(Number(parts.year), Number(parts.month), Number(parts.day));
    set(".clock-doy", `Day ${day}`);
    set(".clock-week", `Week ${week}`);
    clock.classList.toggle("h12", h12);
    const next = $(".clock-next[data-target]", clock);
    if (next) {
      const left = Math.max(0, Math.round((Date.parse(next.dataset.target) - now) / 1000));
      const pad = (n) => String(n).padStart(2, "0");
      const days = Math.floor(left / 86400);
      const hms = `${pad(Math.floor(left / 3600) % 24)}:${pad(Math.floor(left / 60) % 60)}:${pad(left % 60)}`;
      set(".clock-next-left", days ? `${days}d ${hms}` : hms);
    }
  }

  function startClock() {
    if (clockTimer) { clearTimeout(clockTimer); clockTimer = null; }
    const clock = $(".clock[data-zone]");
    if (!clock) return;
    const tick = () => {
      if (!document.body.contains(clock)) return;
      renderClock(clock);
      // Wake just after the next whole second, so seconds never skip.
      clockTimer = setTimeout(tick, 1000 - (Date.now() % 1000) + 15);
    };
    tick();
  }

  // ----- date pickers -----
  // A time typed after the date ("9pm", "21:30", "at 9:30am PST").
  const TIME = /(?:^|\s)((at\s+|@\s*)?(\d{1,2}(:\d{2})?\s*(am|pm)|\d{1,2}:\d{2}|\d{4}hrs)\b.*)$/i;

  function textToIso(text) {
    let m = /^(\d{4})[-/](\d{1,2})[-/](\d{1,2})/.exec(text);
    if (m) return `${m[1]}-${m[2].padStart(2, "0")}-${m[3].padStart(2, "0")}`;
    m = /^(\d{1,2})[/.-](\d{1,2})[/.-](\d{2,4})/.exec(text);
    if (m) {
      const y = m[3].length === 2 ? `20${m[3]}` : m[3];
      return `${y}-${m[1].padStart(2, "0")}-${m[2].padStart(2, "0")}`;
    }
    return "";
  }

  function picked(picker) {
    const field = picker.form && picker.form.elements[picker.dataset.pickerFor];
    if (!field || !picker.value) return;
    const [y, mo, d] = picker.value.split("-").map(Number);
    const time = (TIME.exec(field.value.trim()) || ["", ""])[1];
    field.value = `${mo}/${d}/${y}${time ? ` ${time}` : ""}`;
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.focus();
  }

  document.addEventListener("click", (e) => {
    const button = e.target.closest(".picker");
    if (!button) return;
    const picker = $("input[type=date]", button);
    const field = picker.form && picker.form.elements[picker.dataset.pickerFor];
    picker.value = field ? textToIso(field.value.trim()) : "";
    if (picker.showPicker) {
      e.preventDefault();
      try { picker.showPicker(); } catch (_) { picker.focus(); }
    }
  });
  document.addEventListener("change", (e) => {
    if (e.target.matches("input[type=date][data-picker-for]")) picked(e.target);
  });

  // ----- show/hide sheets -----
  function toggleSheet(id, force) {
    const sheet = document.getElementById(id);
    if (!sheet) return false;
    const show = force === undefined ? sheet.hidden : force;
    sheet.hidden = !show;
    store.set(`sheet:${id}`, show ? "1" : "0");
    $$(`[data-toggle="${id}"]`).forEach((b) => b.setAttribute("aria-expanded", String(show)));
    document.body.classList.toggle(`with-${id}`, show);
    return true;
  }

  document.addEventListener("click", (e) => {
    const toggle = e.target.closest("[data-toggle]");
    if (toggle) toggleSheet(toggle.dataset.toggle);
    const clock = e.target.closest(".clock-face");
    if (clock) {
      store.set("clock:12h", store.get("clock:12h") === "1" ? "0" : "1");
      renderClock(clock.closest(".clock"));
    }
  });

  document.addEventListener("keydown", (e) => {
    const t = e.target;
    const typing = t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));
    if (e.defaultPrevented || typing || e.metaKey || e.ctrlKey || e.altKey || e.key !== "r") return;
    const toggle = $("[data-toggle]");
    if (toggle && toggleSheet(toggle.dataset.toggle)) e.preventDefault();
  });

  function boot() {
    startClock();
    $$("[data-toggle]").forEach((b) => {
      const id = b.dataset.toggle;
      if (store.get(`sheet:${id}`) === "1") toggleSheet(id, true);
    });
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  document.addEventListener("htmx:load", (e) => { if (e.target === document.body) boot(); });
  document.addEventListener("htmx:afterSettle", startClock);
})();
