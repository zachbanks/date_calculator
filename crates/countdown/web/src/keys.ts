/** Keyboard shortcuts. Press ? on any page for the list. */
import { cards, moveSelected, select, selected, step } from "./cards.ts";
import { $, go, isTyping, post } from "./dom.ts";
import { toggleFirstSheet } from "./forms.ts";
import { focusQuickAdd, openShortcuts, paletteKey, togglePalette } from "./palette.ts";

/** G then one of these keys opens a tab. */
const TABS: Record<string, string> = { c: "/", k: "/calculator", t: "/templates", r: "/trash", s: "/settings" };
const G_WINDOW_MS = 1200;

let pendingG = 0;

/** Runs an action (archive, trash) on the selected card or the open entry. */
async function act(action: string): Promise<void> {
  const onEntryPage = $(".timer") !== null;
  const id = selected()?.dataset["id"] ?? (onEntryPage ? /^\/entries\/(\d+)/.exec(location.pathname)?.[1] : undefined);
  if (!id) return;
  const res = await post(`/entries/${id}/${action}`);
  go(res.url || "/");
}

function editKey(): void {
  const card = selected();
  if (card) return go(`${card.getAttribute("href") ?? ""}#edit`);
  $<HTMLInputElement>("#edit input[name=title]")?.focus();
}

function openSelected(): boolean {
  const href = selected()?.getAttribute("href");
  if (href) go(href);
  return href != null;
}

/** Each plain key's action. An action returns false to let the browser have the key. */
const KEYS: Record<string, () => boolean | void> = {
  g: () => {
    pendingG = Date.now();
    return false;
  },
  n: focusQuickAdd,
  "/": focusQuickAdd,
  j: () => (cards().length ? step(1) : false),
  ArrowDown: () => (cards().length ? step(1) : false),
  l: () => (cards().length ? step(1) : false),
  ArrowRight: () => (cards().length ? step(1) : false),
  k: () => (cards().length ? step(-1) : false),
  ArrowUp: () => (cards().length ? step(-1) : false),
  h: () => (cards().length ? step(-1) : false),
  ArrowLeft: () => (cards().length ? step(-1) : false),
  J: () => moveSelected(1),
  K: () => moveSelected(-1),
  Enter: openSelected,
  o: openSelected,
  e: editKey,
  a: () => void act("archive"),
  "#": () => void act("trash"),
  Delete: () => void act("trash"),
  u: () => $<HTMLFormElement>("#undo")?.requestSubmit(),
  b: () => (location.pathname !== "/" ? go("/") : false),
  r: toggleFirstSheet,
  "?": openShortcuts,
  Escape: () => select(null),
};

/** Keys inside a text field: Cmd-Enter saves the form, Escape leaves the field. */
function fieldKey(e: KeyboardEvent, field: HTMLElement): void {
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

function onKey(e: KeyboardEvent): void {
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

export function installKeys(): void {
  document.addEventListener("keydown", onKey);
}
