// countdown: keyboard shortcuts, the command bar, card drag and drop
// and the live timer. Plain JS, no build step. Pages work without it.
(() => {
  "use strict";

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
  const typing = (el) =>
    el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName));
  const go = (url) => { location.href = url; };
  // Posts a form-style request and follows the redirect.
  const post = async (url, fields = {}) => {
    const res = await fetch(url, {
      method: "POST",
      headers: { "content-type": "application/x-www-form-urlencoded" },
      body: new URLSearchParams(fields),
    });
    return res;
  };

  // ----- card selection -----
  let selectedId = null;
  const cards = () => $$(".cards[data-sortable] .card, .cards .card");
  const uniqueCards = () => [...new Set(cards())];
  function select(card, scroll = true) {
    $$(".card.selected").forEach((c) => c.classList.remove("selected"));
    if (!card) { selectedId = null; return; }
    card.classList.add("selected");
    selectedId = card.dataset.id;
    if (scroll) card.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }
  function selected() {
    return selectedId && $(`.card[data-id="${selectedId}"]`);
  }
  function step(delta) {
    const list = uniqueCards();
    if (!list.length) return;
    const i = list.indexOf(selected());
    const next = i < 0 ? (delta > 0 ? 0 : list.length - 1)
      : Math.max(0, Math.min(list.length - 1, i + delta));
    select(list[next]);
  }

  // ----- card order -----
  function saveOrder(grid) {
    const ids = $$(".card", grid).map((c) => c.dataset.id).join(",");
    return post("/cards/order", { ids }).then(() => {
      const head = $(".list-head .desktop-only");
      if (head) head.textContent = "Custom Order";
    });
  }
  function moveSelected(delta) {
    const card = selected();
    const grid = card && card.closest(".cards[data-sortable]");
    if (!grid) return;
    const sib = delta < 0 ? card.previousElementSibling : card.nextElementSibling;
    if (!sib) return;
    grid.insertBefore(card, delta < 0 ? sib : sib.nextElementSibling);
    card.scrollIntoView({ block: "nearest" });
    saveOrder(grid);
  }

  let drag = null;
  function onPointerDown(e) {
    const card = e.target.closest(".cards[data-sortable] .card");
    if (!card || e.button !== 0) return;
    const fromGrip = !!e.target.closest(".grip");
    // Touch drags start from the grip, so the page still scrolls.
    if (e.pointerType !== "mouse" && !fromGrip) return;
    drag = { card, grid: card.parentElement, x: e.clientX, y: e.clientY, moving: false };
    if (fromGrip) e.preventDefault();
  }
  function onPointerMove(e) {
    if (!drag) return;
    const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
    if (!drag.moving) {
      if (Math.hypot(dx, dy) < 6) return;
      drag.moving = true;
      drag.card.classList.add("dragging");
      document.body.classList.add("is-dragging");
      select(drag.card, false);
    }
    e.preventDefault();
    drag.card.style.transform = `translate(${dx}px, ${dy}px)`;
    const over = document.elementsFromPoint(e.clientX, e.clientY)
      .find((el) => el.classList && el.classList.contains("card") && el !== drag.card);
    if (over && over.parentElement === drag.grid) {
      const box = over.getBoundingClientRect();
      const after = e.clientY > box.top + box.height / 2 ||
        (Math.abs(e.clientY - (box.top + box.height / 2)) < box.height / 4 &&
          e.clientX > box.left + box.width / 2);
      const before = drag.card.getBoundingClientRect();
      drag.grid.insertBefore(drag.card, after ? over.nextElementSibling : over);
      const now = drag.card.getBoundingClientRect();
      drag.x += now.left - before.left;
      drag.y += now.top - before.top;
      drag.card.style.transform =
        `translate(${e.clientX - drag.x}px, ${e.clientY - drag.y}px)`;
    }
  }
  function onPointerUp() {
    if (!drag) return;
    const { card, grid, moving } = drag;
    drag = null;
    card.style.transform = "";
    card.classList.remove("dragging");
    document.body.classList.remove("is-dragging");
    if (moving) {
      // Swallow the click that follows a drag.
      card.addEventListener("click", (ev) => ev.preventDefault(), { once: true, capture: true });
      saveOrder(grid);
    }
  }
  document.addEventListener("pointerdown", onPointerDown);
  document.addEventListener("pointermove", onPointerMove, { passive: false });
  document.addEventListener("pointerup", onPointerUp);
  document.addEventListener("pointercancel", onPointerUp);
  document.addEventListener("dragstart", (e) => {
    if (e.target.closest && e.target.closest(".card")) e.preventDefault();
  });
  // Don't swap the cards out from under a drag.
  document.addEventListener("htmx:beforeRequest", (e) => {
    if (drag && drag.moving) e.preventDefault();
  });
  document.addEventListener("htmx:afterSwap", () => {
    if (selectedId) select(selected(), false);
    startTimers();
  });

  // ----- command bar -----
  const commands = [
    { title: "New Countdown", hint: "N", run: () => focusQuickAdd() },
    { title: "Go to Countdowns", hint: "G C", run: () => go("/") },
    { title: "Go to Calculator", hint: "G K", run: () => go("/calculator") },
    { title: "Go to Templates", hint: "G T", run: () => go("/templates") },
    { title: "Go to Trash", hint: "G R", run: () => go("/trash") },
    { title: "Go to Settings", hint: "G S", run: () => go("/settings") },
    { title: "Notification Settings", hint: "", run: () => go("/settings#notifications") },
    { title: "Subscribe to the Calendar", hint: "", run: () => go("/settings#calendar") },
    { title: "Sort Cards by Date", hint: "",
      run: () => post("/cards/order/reset").then(() => go("/")) },
    { title: "Keyboard Shortcuts", hint: "?", run: () => openShortcuts() },
  ];
  let entries = [];
  let items = [];
  let active = 0;

  async function openPalette() {
    const dlg = $("#palette");
    if (!dlg) return;
    if (!dlg.open) dlg.showModal();
    const input = $("#palette-input");
    input.value = "";
    input.focus();
    render("");
    try {
      entries = await (await fetch("/palette")).json();
      render(input.value);
    } catch (_) { /* commands still work */ }
  }
  function score(text, q) {
    text = text.toLowerCase();
    if (!q) return 1;
    if (text.startsWith(q)) return 3;
    if (text.includes(q)) return 2;
    let i = 0;
    for (const ch of text) if (ch === q[i]) i++;
    return i === q.length ? 1 : 0;
  }
  function render(raw) {
    const q = raw.trim().toLowerCase();
    const fromEntries = entries.map((e) => ({
      title: e.title, hint: e.when, kind: "Countdown", run: () => go(e.url),
    }));
    items = [...commands.map((c) => ({ ...c, kind: "Command" })), ...fromEntries]
      .map((it) => ({ it, s: score(it.title, q) }))
      .filter((x) => x.s > 0)
      .sort((a, b) => b.s - a.s)
      .map((x) => x.it)
      .slice(0, 12);
    if (q) {
      items.push({
        title: `Add “${raw.trim()}”`, hint: "Quick Add", kind: "New",
        run: () => addLine(raw.trim()),
      });
    }
    active = 0;
    const list = $("#palette-list");
    list.replaceChildren(...items.map((it, i) => {
      const li = document.createElement("li");
      li.role = "option";
      li.className = i === active ? "on" : "";
      const kind = document.createElement("span");
      kind.className = "kind";
      kind.textContent = it.kind;
      const title = document.createElement("span");
      title.className = "t";
      title.textContent = it.title;
      const hint = document.createElement("span");
      hint.className = "h";
      hint.textContent = it.hint || "";
      li.append(kind, title, hint);
      li.addEventListener("mousemove", () => highlight(i));
      li.addEventListener("click", () => runItem(i));
      return li;
    }));
  }
  function highlight(i) {
    active = (i + items.length) % items.length;
    $$("#palette-list li").forEach((li, j) => li.classList.toggle("on", j === active));
    const on = $("#palette-list li.on");
    if (on) on.scrollIntoView({ block: "nearest" });
  }
  function runItem(i) {
    const it = items[i];
    if (!it) return;
    $("#palette").close();
    it.run();
  }
  async function addLine(line) {
    const res = await post("/entries", { line });
    if (res.redirected || res.ok) location.href = res.url || "/";
  }
  document.addEventListener("input", (e) => {
    if (e.target.id === "palette-input") render(e.target.value);
  });

  function openShortcuts() {
    const dlg = $("#shortcuts");
    if (dlg && !dlg.open) dlg.showModal();
  }
  function focusQuickAdd() {
    const input = $("#quick-add");
    if (!input) { go("/"); return; }
    input.focus();
    input.select();
  }

  // ----- keyboard -----
  let pendingG = 0;
  const tabs = { c: "/", k: "/calculator", t: "/templates", r: "/trash", s: "/settings" };

  async function act(action) {
    const card = selected();
    const id = card ? card.dataset.id : (document.querySelector(".timer") &&
      location.pathname.match(/^\/entries\/(\d+)/)?.[1]);
    if (!id) return;
    const res = await post(`/entries/${id}/${action}`);
    location.href = res.url || "/";
  }

  document.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    const palette = $("#palette");
    if (mod && e.key.toLowerCase() === "k") {
      e.preventDefault();
      if (palette && palette.open) palette.close(); else openPalette();
      return;
    }
    if (palette && palette.open) {
      if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n")) { e.preventDefault(); highlight(active + 1); }
      else if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) { e.preventDefault(); highlight(active - 1); }
      else if (e.key === "Enter") { e.preventDefault(); runItem(active); }
      return;
    }
    if (mod && e.key === "Enter" && typing(e.target)) {
      const form = e.target.closest("form");
      if (form) { e.preventDefault(); form.requestSubmit(); }
      return;
    }
    if (typing(e.target)) {
      if (e.key === "Escape") e.target.blur();
      return;
    }
    if (mod || e.altKey) return;

    if (pendingG && Date.now() - pendingG < 1200 && tabs[e.key]) {
      pendingG = 0;
      e.preventDefault();
      go(tabs[e.key]);
      return;
    }
    pendingG = 0;
    switch (e.key) {
      case "g": pendingG = Date.now(); break;
      case "n": case "/": e.preventDefault(); focusQuickAdd(); break;
      case "j": case "ArrowDown": if (uniqueCards().length) { e.preventDefault(); step(1); } break;
      case "k": case "ArrowUp": if (uniqueCards().length) { e.preventDefault(); step(-1); } break;
      case "l": case "ArrowRight": if (uniqueCards().length) { e.preventDefault(); step(1); } break;
      case "h": case "ArrowLeft": if (uniqueCards().length) { e.preventDefault(); step(-1); } break;
      case "J": e.preventDefault(); moveSelected(1); break;
      case "K": e.preventDefault(); moveSelected(-1); break;
      case "Enter": case "o": if (selected()) { e.preventDefault(); go(selected().getAttribute("href")); } break;
      case "e": {
        const card = selected();
        if (card) go(card.getAttribute("href") + "#edit");
        else if ($("#edit input[name=title]")) { e.preventDefault(); $("#edit input[name=title]").focus(); }
        break;
      }
      case "a": act("archive"); break;
      case "#": case "Delete": act("trash"); break;
      case "u": { const undo = $("#undo"); if (undo) undo.requestSubmit(); break; }
      case "b": if (location.pathname !== "/") go("/"); break;
      case "?": openShortcuts(); break;
      case "Escape": select(null); break;
    }
  });

  document.addEventListener("click", (e) => {
    if (e.target.closest("[data-palette-open]")) openPalette();
    const copy = e.target.closest("[data-copy]");
    if (copy) {
      navigator.clipboard?.writeText(copy.dataset.copy);
      copy.textContent = "Copied";
      setTimeout(() => (copy.textContent = "Copy Link"), 1500);
    }
  });
  document.addEventListener("submit", (e) => {
    const msg = e.target.dataset && e.target.dataset.confirm;
    if (msg && !confirm(msg)) e.preventDefault();
  });

  // ----- live timer -----
  let ticking = null;
  function startTimers() {
    const timer = $(".timer[data-target]");
    if (ticking) clearInterval(ticking);
    if (!timer) return;
    const target = Date.parse(timer.dataset.target);
    const blocks = $$(".block .num", timer);
    const pad = (n) => String(n).padStart(2, "0");
    const tick = () => {
      let diff = Math.round((target - Date.now()) / 1000);
      timer.classList.toggle("past", diff < 0);
      diff = Math.abs(diff);
      const parts = [Math.floor(diff / 86400), Math.floor(diff / 3600) % 24,
        Math.floor(diff / 60) % 60, diff % 60];
      parts.forEach((v, i) => { blocks[i].textContent = i === 0 ? v : pad(v); });
    };
    tick();
    ticking = setInterval(tick, 1000);
  }

  function boot() {
    startTimers();
    if (location.hash === "#edit") {
      const title = $("#edit input[name=title]");
      if (title) title.focus();
    }
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  document.addEventListener("htmx:load", (e) => { if (e.target === document.body) boot(); });
})();
