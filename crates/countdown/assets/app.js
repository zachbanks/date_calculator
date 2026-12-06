// Generated from crates/countdown/web/src by npm run build. Do not edit.
"use strict";
(() => {
  // src/dom.ts
  function $(selector, root = document) {
    return root.querySelector(selector);
  }
  function $$(selector, root = document) {
    return [...root.querySelectorAll(selector)];
  }
  function closest(target, selector) {
    return target instanceof Element ? target.closest(selector) : null;
  }
  function isTyping(target) {
    return target instanceof HTMLElement && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName));
  }
  function go(url) {
    location.href = url;
  }
  function post(url, fields = {}) {
    return fetch(url, {
      method: "POST",
      headers: { "content-type": "application/x-www-form-urlencoded" },
      body: new URLSearchParams(fields)
    });
  }
  var store = {
    get(key) {
      try {
        return localStorage.getItem(key);
      } catch {
        return null;
      }
    },
    set(key, value) {
      try {
        localStorage.setItem(key, value);
      } catch {
      }
    }
  };
  function onPageReady(boot2) {
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot2);
    else boot2();
    document.addEventListener("htmx:load", (e) => {
      if (e.target === document.body) boot2();
    });
  }

  // src/cards.ts
  var selectedId = null;
  var drag = null;
  function cards() {
    return $$(".cards .card");
  }
  function selected() {
    return selectedId ? $(`.card[data-id="${CSS.escape(selectedId)}"]`) : null;
  }
  function select(card, scroll = true) {
    $$(".card.selected").forEach((c) => c.classList.remove("selected"));
    selectedId = card?.dataset["id"] ?? null;
    if (!card) return;
    card.classList.add("selected");
    if (scroll) card.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }
  function step(delta) {
    const list = cards();
    if (!list.length) return;
    const current = selected();
    const i = current ? list.indexOf(current) : -1;
    const next = i < 0 ? delta > 0 ? 0 : list.length - 1 : Math.max(0, Math.min(list.length - 1, i + delta));
    select(list[next] ?? null);
  }
  function moveSelected(delta) {
    const card = selected();
    const grid = card?.closest(".cards[data-sortable]");
    if (!card || !grid) return;
    const sibling = delta < 0 ? card.previousElementSibling : card.nextElementSibling;
    if (!sibling) return;
    grid.insertBefore(card, delta < 0 ? sibling : sibling.nextElementSibling);
    card.scrollIntoView({ block: "nearest" });
    void saveOrder();
  }
  async function saveOrder() {
    const ids = $$(".cards[data-sortable] .card").map((c) => c.dataset["id"]).join(",");
    await post("/cards/order", { ids });
  }
  function onPointerDown(e) {
    const card = closest(e.target, ".cards[data-sortable] .card");
    if (!card?.parentElement || e.button !== 0) return;
    const fromGrip = closest(e.target, ".grip") !== null;
    if (e.pointerType !== "mouse" && !fromGrip) return;
    drag = { card, grid: card.parentElement, x: e.clientX, y: e.clientY, moving: false };
    if (fromGrip) e.preventDefault();
  }
  function onPointerMove(e) {
    if (!drag) return;
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    if (!drag.moving) {
      if (Math.hypot(dx, dy) < 6) return;
      drag.moving = true;
      drag.card.classList.add("dragging");
      document.body.classList.add("is-dragging");
      select(drag.card, false);
    }
    e.preventDefault();
    drag.card.style.transform = `translate(${dx}px, ${dy}px)`;
    dropTarget(drag, e);
  }
  function dropTarget(d, e) {
    const over = document.elementsFromPoint(e.clientX, e.clientY).find((el) => el instanceof HTMLElement && el.classList.contains("card") && el !== d.card);
    if (!over || over.parentElement !== d.grid) return;
    const box = over.getBoundingClientRect();
    const middle = box.top + box.height / 2;
    const after = e.clientY > middle || Math.abs(e.clientY - middle) < box.height / 4 && e.clientX > box.left + box.width / 2;
    const before = d.card.getBoundingClientRect();
    d.grid.insertBefore(d.card, after ? over.nextElementSibling : over);
    const now = d.card.getBoundingClientRect();
    d.x += now.left - before.left;
    d.y += now.top - before.top;
    d.card.style.transform = `translate(${e.clientX - d.x}px, ${e.clientY - d.y}px)`;
  }
  function onPointerUp() {
    if (!drag) return;
    const { card, grid, moving } = drag;
    drag = null;
    card.style.transform = "";
    card.classList.remove("dragging");
    document.body.classList.remove("is-dragging");
    if (!moving) return;
    card.addEventListener("click", (ev) => ev.preventDefault(), { once: true, capture: true });
    void saveOrder();
  }
  function installCards() {
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("pointermove", onPointerMove, { passive: false });
    document.addEventListener("pointerup", onPointerUp);
    document.addEventListener("pointercancel", onPointerUp);
    document.addEventListener("dragstart", (e) => {
      if (closest(e.target, ".card")) e.preventDefault();
    });
    document.addEventListener("htmx:beforeRequest", (e) => {
      if (drag?.moving) e.preventDefault();
    });
    document.addEventListener("htmx:afterSwap", () => {
      if (selectedId) select(selected(), false);
    });
  }

  // src/format.ts
  var pad = (n) => String(n).padStart(2, "0");
  function durationParts(seconds) {
    const s = Math.abs(Math.round(seconds));
    return [Math.floor(s / 86400), Math.floor(s / 3600) % 24, Math.floor(s / 60) % 60, s % 60];
  }
  function countdownText(seconds) {
    const [days, h, m, s] = durationParts(Math.max(0, seconds));
    const hms = `${pad(h)}:${pad(m)}:${pad(s)}`;
    return days ? `${days}d ${hms}` : hms;
  }
  function utcOffset(gmt) {
    const m = /GMT([+-])(\d{2}):?(\d{2})?/.exec(gmt ?? "");
    if (!m) return "UTC\xB10";
    const sign = m[1] === "-" ? "\u2212" : "+";
    const minutes = m[3] && m[3] !== "00" ? `:${m[3]}` : "";
    return `UTC${sign}${Number(m[2])}${minutes}`;
  }
  function dayAndWeek(year, month, day) {
    const date = Date.UTC(year, month - 1, day);
    const dayOfYear = Math.round((date - Date.UTC(year, 0, 1)) / 864e5) + 1;
    const thursday = new Date(date);
    thursday.setUTCDate(thursday.getUTCDate() + 4 - (thursday.getUTCDay() || 7));
    const yearStart = Date.UTC(thursday.getUTCFullYear(), 0, 1);
    const week = Math.ceil(((thursday.getTime() - yearStart) / 864e5 + 1) / 7);
    return { day: dayOfYear, week };
  }
  function textToIso(text) {
    const yearFirst = /^(\d{4})[-/](\d{1,2})[-/](\d{1,2})/.exec(text.trim());
    if (yearFirst) return isoDate(yearFirst[1], yearFirst[2], yearFirst[3]);
    const monthFirst = /^(\d{1,2})[/.-](\d{1,2})[/.-](\d{2,4})/.exec(text.trim());
    if (monthFirst) {
      const year = monthFirst[3]?.length === 2 ? `20${monthFirst[3]}` : monthFirst[3];
      return isoDate(year, monthFirst[1], monthFirst[2]);
    }
    return "";
  }
  function isoDate(year = "", month = "", day = "") {
    return `${year}-${month.padStart(2, "0")}-${day.padStart(2, "0")}`;
  }
  var TYPED_TIME = /(?:^|\s)((?:at\s+|@\s*)?(?:\d{1,2}(?::\d{2})?\s*(?:am|pm)|\d{1,2}:\d{2}|\d{4}hrs)\b.*)$/i;
  function withPickedDate(fieldText, pickedIso) {
    const [year, month, day] = pickedIso.split("-").map(Number);
    const time = TYPED_TIME.exec(fieldText.trim())?.[1] ?? "";
    return `${month}/${day}/${year}${time ? ` ${time}` : ""}`;
  }
  function score(text, query) {
    const haystack = text.toLowerCase();
    if (!query) return 1;
    if (haystack.startsWith(query)) return 3;
    if (haystack.includes(query)) return 2;
    let matched = 0;
    for (const ch of haystack) if (ch === query[matched]) matched++;
    return matched === query.length ? 1 : 0;
  }
  function shownText(pieces) {
    return pieces.map((p) => p.replace(/\s+/g, " ").trim()).filter(Boolean).reduce((text, p) => !text ? p : p.startsWith(":") ? text + p : `${text} ${p}`, "");
  }

  // src/forms.ts
  function fieldFor(picker) {
    const name = picker.dataset["pickerFor"];
    const field = name ? picker.form?.elements.namedItem(name) : null;
    return field instanceof HTMLInputElement ? field : null;
  }
  function openPicker(e) {
    const button = closest(e.target, ".picker");
    const picker = button && $("input[type=date]", button);
    if (!picker) return;
    picker.value = textToIso(fieldFor(picker)?.value ?? "");
    if (!("showPicker" in picker)) return;
    e.preventDefault();
    try {
      picker.showPicker();
    } catch {
      picker.focus();
    }
  }
  function picked(picker) {
    const field = fieldFor(picker);
    if (!field || !picker.value) return;
    field.value = withPickedDate(field.value, picker.value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.focus();
  }
  function toggleSheet(id, show) {
    const sheet = document.getElementById(id);
    if (!sheet) return false;
    const visible = show ?? Boolean(sheet.hidden);
    sheet.hidden = !visible;
    store.set(`sheet:${id}`, visible ? "1" : "0");
    $$(`[data-toggle="${CSS.escape(id)}"]`).forEach((b) => b.setAttribute("aria-expanded", String(visible)));
    document.body.classList.toggle(`with-${id}`, visible);
    return true;
  }
  function toggleFirstSheet() {
    const id = $("[data-toggle]")?.dataset["toggle"];
    return id ? toggleSheet(id) : false;
  }
  function restoreSheets() {
    $$("[data-toggle]").forEach((b) => {
      const id = b.dataset["toggle"];
      if (id && store.get(`sheet:${id}`) === "1") toggleSheet(id, true);
    });
  }
  function restoreGuide() {
    const guide = $("details.guide");
    const saved = store.get("guide");
    if (guide && saved) guide.open = saved === "1";
  }
  function installForms() {
    document.addEventListener(
      "toggle",
      (e) => {
        if (e.target instanceof HTMLDetailsElement && e.target.matches("details.guide")) {
          store.set("guide", e.target.open ? "1" : "0");
        }
      },
      true
    );
    document.addEventListener("click", (e) => {
      openPicker(e);
      const toggle = closest(e.target, "[data-toggle]")?.dataset["toggle"];
      if (toggle) toggleSheet(toggle);
    });
    document.addEventListener("input", (e) => {
      const field = e.target;
      if (!(field instanceof HTMLInputElement) || !field.matches(".group-picker input[name=new_group]")) return;
      const picker = field.closest("fieldset");
      if (!picker || !field.value.trim()) return;
      $$("input[type=radio]", picker).forEach((r) => r.checked = false);
    });
    document.addEventListener("change", (e) => {
      const radio = e.target;
      if (!(radio instanceof HTMLInputElement) || !radio.matches(".group-picker input[type=radio]")) return;
      const field = radio.closest("fieldset")?.querySelector("input[name=new_group]");
      if (field) field.value = "";
    });
    document.addEventListener("input", (e) => {
      const picker = e.target;
      if (!(picker instanceof HTMLInputElement) || !picker.matches(".color-picker input[type=color]")) return;
      const radio = picker.parentElement?.querySelector("input[data-custom-color]");
      if (!radio) return;
      radio.value = picker.value;
      radio.checked = true;
      picker.parentElement?.style.setProperty("--swatch", picker.value);
      picker.parentElement?.classList.add("is-set");
    });
    document.addEventListener("change", (e) => {
      if (e.target instanceof HTMLInputElement && e.target.matches("input[type=date][data-picker-for]")) {
        picked(e.target);
      }
    });
  }

  // src/palette.ts
  var MAX_ITEMS = 12;
  function sortCards(sort) {
    void post("/cards/sort", { sort }).then(() => go("/"));
  }
  var COMMANDS = [
    { title: "New Countdown", hint: "N", run: () => focusQuickAdd() },
    { title: "Go to Countdowns", hint: "G C", run: () => go("/") },
    { title: "Go to Calculator", hint: "G K", run: () => go("/calculator") },
    { title: "Go to Templates", hint: "G T", run: () => go("/templates") },
    { title: "Go to Trash", hint: "G R", run: () => go("/trash") },
    { title: "Go to Settings", hint: "G S", run: () => go("/settings") },
    { title: "Notification Settings", hint: "", run: () => go("/settings#notifications") },
    { title: "Subscribe to the Calendar", hint: "", run: () => go("/settings#calendar") },
    { title: "Sort Soonest First", hint: "", run: () => sortCards("soonest") },
    { title: "Sort Latest First", hint: "", run: () => sortCards("latest") },
    { title: "Sort in Custom Order", hint: "", run: () => sortCards("custom") },
    { title: "Keyboard Shortcuts", hint: "?", run: () => openShortcuts() }
  ].map((c) => ({ ...c, kind: "Command" }));
  var entries = [];
  var items = [];
  var active = 0;
  var dialog = () => $("#palette");
  function togglePalette() {
    const dlg = dialog();
    if (dlg?.open) dlg.close();
    else void openPalette();
  }
  async function openPalette() {
    const dlg = dialog();
    const input = $("#palette-input");
    if (!dlg || !input) return;
    if (!dlg.open) dlg.showModal();
    input.value = "";
    input.focus();
    render("");
    try {
      entries = await (await fetch("/palette")).json();
      render(input.value);
    } catch {
    }
  }
  function matches(raw) {
    const query = raw.trim().toLowerCase();
    const fromEntries = entries.map((e) => ({ title: e.title, hint: e.when, kind: "Countdown", run: () => go(e.url) }));
    const found = [...COMMANDS, ...fromEntries].map((item) => ({ item, score: score(item.title, query) })).filter((x) => x.score > 0).sort((a, b) => b.score - a.score).map((x) => x.item).slice(0, MAX_ITEMS);
    if (query) {
      const line = raw.trim();
      found.push({ title: `Add \u201C${line}\u201D`, hint: "Quick Add", kind: "New", run: () => void addLine(line) });
    }
    return found;
  }
  function render(raw) {
    items = matches(raw);
    active = 0;
    $("#palette-list")?.replaceChildren(...items.map(row));
  }
  function row(item, i) {
    const li = document.createElement("li");
    li.setAttribute("role", "option");
    li.classList.toggle("on", i === active);
    const span = (className, text) => {
      const s = document.createElement("span");
      s.className = className;
      s.textContent = text;
      return s;
    };
    li.append(span("kind", item.kind), span("t", item.title), span("h", item.hint));
    li.addEventListener("mousemove", () => highlight(i));
    li.addEventListener("click", () => runItem(i));
    return li;
  }
  function highlight(i) {
    if (!items.length) return;
    active = (i + items.length) % items.length;
    $$("#palette-list li").forEach((li, j) => li.classList.toggle("on", j === active));
    $("#palette-list li.on")?.scrollIntoView({ block: "nearest" });
  }
  function runItem(i) {
    const item = items[i];
    if (!item) return;
    dialog()?.close();
    item.run();
  }
  async function addLine(line) {
    const res = await post("/entries", { line });
    if (res.redirected || res.ok) go(res.url || "/");
  }
  function paletteKey(e) {
    if (!dialog()?.open) return false;
    if (e.key === "ArrowDown" || e.ctrlKey && e.key === "n") {
      e.preventDefault();
      highlight(active + 1);
    } else if (e.key === "ArrowUp" || e.ctrlKey && e.key === "p") {
      e.preventDefault();
      highlight(active - 1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      runItem(active);
    }
    return true;
  }
  function openShortcuts() {
    const dlg = $("#shortcuts");
    if (dlg && !dlg.open) dlg.showModal();
  }
  function focusQuickAdd() {
    const input = $("#quick-add");
    if (!input) return go("/");
    input.focus();
    input.select();
  }
  function installPalette() {
    document.addEventListener("input", (e) => {
      if (e.target instanceof HTMLInputElement && e.target.id === "palette-input") render(e.target.value);
    });
  }

  // src/paths.ts
  var EDIT = /^(\/entries\/\d+)\/edit\/?$/;
  function editPath(entryPath) {
    return `${entryPath.replace(/\/+$/, "")}/edit`;
  }
  function entryOfEdit(path) {
    return EDIT.exec(path)?.[1] ?? null;
  }

  // src/keys.ts
  var TABS = { c: "/", k: "/calculator", t: "/templates", r: "/trash", s: "/settings" };
  var G_WINDOW_MS = 1200;
  var pendingG = 0;
  async function act(action) {
    const onEntryPage = $(".timer") !== null;
    const id = selected()?.dataset["id"] ?? (onEntryPage ? /^\/entries\/(\d+)/.exec(location.pathname)?.[1] : void 0);
    if (!id) return;
    const res = await post(`/entries/${id}/${action}`);
    go(res.url || "/");
  }
  function editKey() {
    const href = selected()?.getAttribute("href");
    if (href) return go(editPath(href));
    if ($(".timer")) return go(editPath(location.pathname));
    return false;
  }
  function escapeKey() {
    const entry = entryOfEdit(location.pathname);
    if (entry) return go(entry);
    select(null);
  }
  function openSelected() {
    const href = selected()?.getAttribute("href");
    if (href) go(href);
    return href != null;
  }
  var KEYS = {
    g: () => {
      pendingG = Date.now();
      return false;
    },
    n: focusQuickAdd,
    "/": focusQuickAdd,
    j: () => cards().length ? step(1) : false,
    ArrowDown: () => cards().length ? step(1) : false,
    l: () => cards().length ? step(1) : false,
    ArrowRight: () => cards().length ? step(1) : false,
    k: () => cards().length ? step(-1) : false,
    ArrowUp: () => cards().length ? step(-1) : false,
    h: () => cards().length ? step(-1) : false,
    ArrowLeft: () => cards().length ? step(-1) : false,
    J: () => moveSelected(1),
    K: () => moveSelected(-1),
    Enter: openSelected,
    o: openSelected,
    e: editKey,
    a: () => void act("archive"),
    "#": () => void act("trash"),
    Delete: () => void act("trash"),
    u: () => $("#undo")?.requestSubmit(),
    b: () => location.pathname !== "/" ? go("/") : false,
    r: toggleFirstSheet,
    "?": openShortcuts,
    Escape: escapeKey
  };
  function fieldKey(e, field) {
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
      const form = field.closest("form");
      if (form) {
        e.preventDefault();
        form.requestSubmit();
      }
    } else if (e.key === "Escape") {
      field.blur();
    }
  }
  function onKey(e) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      return togglePalette();
    }
    if (paletteKey(e)) return;
    if (isTyping(e.target)) return fieldKey(e, e.target);
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const tab = TABS[e.key];
    const afterG = Date.now() - pendingG < G_WINDOW_MS;
    pendingG = 0;
    if (afterG && tab) {
      e.preventDefault();
      return go(tab);
    }
    const action = KEYS[e.key];
    if (action && action() !== false) e.preventDefault();
  }
  function installKeys() {
    document.addEventListener("keydown", onKey);
  }

  // src/timers.ts
  var entryTimer;
  var clockTimer;
  function startEntryTimer() {
    clearInterval(entryTimer);
    const timer = $(".timer[data-target]");
    if (!timer) return;
    const target = Date.parse(timer.dataset["target"] ?? "");
    const blocks = $$(".block .num", timer);
    const tick = () => {
      const diff = Math.round((target - Date.now()) / 1e3);
      timer.classList.toggle("past", diff < 0);
      durationParts(diff).forEach((v, i) => {
        const block = blocks[i];
        if (block) block.textContent = i === 0 ? String(v) : pad(v);
      });
    };
    tick();
    entryTimer = setInterval(tick, 1e3);
  }
  function startClock() {
    clearTimeout(clockTimer);
    const clock = $(".clock[data-zone]");
    if (!clock) return;
    const tick = () => {
      if (!document.body.contains(clock)) return;
      renderClock(clock);
      clockTimer = setTimeout(tick, 1e3 - Date.now() % 1e3 + 15);
    };
    tick();
  }
  function zoneParts(zone, now, twelveHour) {
    const format = new Intl.DateTimeFormat("en-US", {
      timeZone: zone,
      hourCycle: twelveHour ? "h12" : "h23",
      year: "numeric",
      month: "numeric",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      timeZoneName: "short"
    });
    return Object.fromEntries(format.formatToParts(now).map((p) => [p.type, p.value]));
  }
  function zoneOffset(zone, now) {
    return new Intl.DateTimeFormat("en-US", { timeZone: zone, timeZoneName: "longOffset" }).formatToParts(now).find((p) => p.type === "timeZoneName")?.value;
  }
  function renderClock(clock) {
    const zone = clock.dataset["zone"] ?? "UTC";
    const twelveHour = clock.dataset["hours"] === "12";
    const now = /* @__PURE__ */ new Date();
    const parts = zoneParts(zone, now, twelveHour);
    const set = (selector, text) => {
      const el = $(selector, clock);
      if (el) el.textContent = text;
    };
    const hour = twelveHour ? String(Number(parts.hour)) : parts.hour ?? "";
    set(".clock-hm", `${hour}:${parts.minute ?? ""}`);
    set(".clock-sec", `:${parts.second ?? ""}`);
    set(".clock-ampm", twelveHour ? parts.dayPeriod ?? "" : "");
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
      const left = (Date.parse(next.dataset["target"] ?? "") - now.getTime()) / 1e3;
      set(".clock-next-left", countdownText(left));
    }
  }

  // src/main.ts
  var COPIED_MS = 1500;
  function copyLive(el) {
    const pieces = el.children.length ? [...el.children].map((c) => c.textContent ?? "") : [el.textContent ?? ""];
    void navigator.clipboard?.writeText(shownText(pieces));
    el.classList.add("copied");
    setTimeout(() => el.classList.remove("copied"), COPIED_MS);
  }
  function installMarkupHooks() {
    document.addEventListener("click", (e) => {
      if (closest(e.target, "[data-palette-open]")) togglePalette();
      const copy = closest(e.target, "[data-copy]");
      if (copy) {
        const label = copy.dataset["label"] ?? copy.textContent ?? "";
        copy.dataset["label"] = label;
        void navigator.clipboard?.writeText(copy.dataset["copy"] ?? "");
        copy.textContent = "Copied";
        setTimeout(() => copy.textContent = label, COPIED_MS);
      }
      const live = closest(e.target, "[data-copy-live]");
      if (live) copyLive(live);
    });
    document.addEventListener("submit", (e) => {
      const message = e.target instanceof HTMLFormElement ? e.target.dataset["confirm"] : void 0;
      if (message && !confirm(message)) e.preventDefault();
    });
  }
  function boot() {
    startEntryTimer();
    startClock();
    restoreSheets();
    restoreGuide();
    if (entryOfEdit(location.pathname)) $("#edit input[name=title]")?.focus();
  }
  installCards();
  installPalette();
  installKeys();
  installForms();
  installMarkupHooks();
  onPageReady(boot);
  document.addEventListener("htmx:afterSettle", () => {
    startEntryTimer();
    startClock();
  });
})();
