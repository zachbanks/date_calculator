/** The Cmd-K command bar: commands, countdowns and quick add in one list. */
import { $, $$, go, post } from "./dom.ts";
import { score } from "./format.ts";

interface Item {
  title: string;
  hint: string;
  kind: string;
  run: () => void;
}

/** One active entry, as served by GET /palette. */
interface PaletteEntry {
  title: string;
  url: string;
  when: string;
}

const MAX_ITEMS = 12;

/** Chooses how the cards are sorted, then shows them. */
function sortCards(sort: string): void {
  void post("/cards/sort", { sort }).then(() => go("/"));
}

const COMMANDS: Item[] = [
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
  { title: "Keyboard Shortcuts", hint: "?", run: () => openShortcuts() },
].map((c) => ({ ...c, kind: "Command" }));

let entries: PaletteEntry[] = [];
let items: Item[] = [];
let active = 0;

const dialog = (): HTMLDialogElement | null => $<HTMLDialogElement>("#palette");

export function togglePalette(): void {
  const dlg = dialog();
  if (dlg?.open) dlg.close();
  else void openPalette();
}

async function openPalette(): Promise<void> {
  const dlg = dialog();
  const input = $<HTMLInputElement>("#palette-input");
  if (!dlg || !input) return;
  if (!dlg.open) dlg.showModal();
  input.value = "";
  input.focus();
  render("");
  try {
    entries = (await (await fetch("/palette")).json()) as PaletteEntry[];
    render(input.value);
  } catch {
    // The commands still work without the countdowns.
  }
}

function matches(raw: string): Item[] {
  const query = raw.trim().toLowerCase();
  const fromEntries = entries.map((e) => ({ title: e.title, hint: e.when, kind: "Countdown", run: () => go(e.url) }));
  const found = [...COMMANDS, ...fromEntries]
    .map((item) => ({ item, score: score(item.title, query) }))
    .filter((x) => x.score > 0)
    .sort((a, b) => b.score - a.score)
    .map((x) => x.item)
    .slice(0, MAX_ITEMS);
  if (query) {
    const line = raw.trim();
    found.push({ title: `Add “${line}”`, hint: "Quick Add", kind: "New", run: () => void addLine(line) });
  }
  return found;
}

function render(raw: string): void {
  items = matches(raw);
  active = 0;
  $("#palette-list")?.replaceChildren(...items.map(row));
}

function row(item: Item, i: number): HTMLLIElement {
  const li = document.createElement("li");
  li.setAttribute("role", "option");
  li.classList.toggle("on", i === active);
  const span = (className: string, text: string): HTMLSpanElement => {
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

function highlight(i: number): void {
  if (!items.length) return;
  active = (i + items.length) % items.length;
  $$("#palette-list li").forEach((li, j) => li.classList.toggle("on", j === active));
  $("#palette-list li.on")?.scrollIntoView({ block: "nearest" });
}

function runItem(i: number): void {
  const item = items[i];
  if (!item) return;
  dialog()?.close();
  item.run();
}

async function addLine(line: string): Promise<void> {
  const res = await post("/entries", { line });
  if (res.redirected || res.ok) go(res.url || "/");
}

/** Handles a key while the command bar is open. Returns whether it was open. */
export function paletteKey(e: KeyboardEvent): boolean {
  if (!dialog()?.open) return false;
  if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n")) {
    e.preventDefault();
    highlight(active + 1);
  } else if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) {
    e.preventDefault();
    highlight(active - 1);
  } else if (e.key === "Enter") {
    e.preventDefault();
    runItem(active);
  }
  return true;
}

export function openShortcuts(): void {
  const dlg = $<HTMLDialogElement>("#shortcuts");
  if (dlg && !dlg.open) dlg.showModal();
}

export function focusQuickAdd(): void {
  const input = $<HTMLInputElement>("#quick-add");
  if (!input) return go("/");
  input.focus();
  input.select();
}

export function installPalette(): void {
  document.addEventListener("input", (e) => {
    if (e.target instanceof HTMLInputElement && e.target.id === "palette-input") render(e.target.value);
  });
}
