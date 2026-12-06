/** Card selection (J/K), keyboard moves (Shift J/K) and drag and drop. */
import { $, $$, closest, post } from "./dom.ts";

let selectedId: string | null = null;

interface Drag {
  card: HTMLElement;
  grid: HTMLElement;
  x: number;
  y: number;
  moving: boolean;
}
let drag: Drag | null = null;

export function cards(): HTMLElement[] {
  return $$(".cards .card");
}

export function selected(): HTMLElement | null {
  return selectedId ? $(`.card[data-id="${CSS.escape(selectedId)}"]`) : null;
}

export function select(card: HTMLElement | null, scroll = true): void {
  $$(".card.selected").forEach((c) => c.classList.remove("selected"));
  selectedId = card?.dataset["id"] ?? null;
  if (!card) return;
  card.classList.add("selected");
  if (scroll) card.scrollIntoView({ block: "nearest", behavior: "smooth" });
}

/** Moves the selection `delta` cards along, starting at an end. */
export function step(delta: number): void {
  const list = cards();
  if (!list.length) return;
  const current = selected();
  const i = current ? list.indexOf(current) : -1;
  const next = i < 0 ? (delta > 0 ? 0 : list.length - 1) : Math.max(0, Math.min(list.length - 1, i + delta));
  select(list[next] ?? null);
}

/** Moves the selected card one place in its grid and saves the order. */
export function moveSelected(delta: number): void {
  const card = selected();
  const grid = card?.closest<HTMLElement>(".cards[data-sortable]");
  if (!card || !grid) return;
  const sibling = delta < 0 ? card.previousElementSibling : card.nextElementSibling;
  if (!sibling) return;
  grid.insertBefore(card, delta < 0 ? sibling : sibling.nextElementSibling);
  card.scrollIntoView({ block: "nearest" });
  void saveOrder();
}

/**
 * Saves the order of every sortable card on the board, grid by grid.
 * Groups each have their own grid, so one grid alone would drop the rest.
 */
async function saveOrder(): Promise<void> {
  const ids = $$(".cards[data-sortable] .card")
    .map((c) => c.dataset["id"])
    .join(",");
  await post("/cards/order", { ids });
}

function onPointerDown(e: PointerEvent): void {
  const card = closest(e.target, ".cards[data-sortable] .card");
  if (!card?.parentElement || e.button !== 0) return;
  const fromGrip = closest(e.target, ".grip") !== null;
  // Touch drags start from the grip, so the page still scrolls.
  if (e.pointerType !== "mouse" && !fromGrip) return;
  drag = { card, grid: card.parentElement, x: e.clientX, y: e.clientY, moving: false };
  if (fromGrip) e.preventDefault();
}

function onPointerMove(e: PointerEvent): void {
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

/** Moves the dragged card before or after the card under the pointer. */
function dropTarget(d: Drag, e: PointerEvent): void {
  const over = document
    .elementsFromPoint(e.clientX, e.clientY)
    .find((el): el is HTMLElement => el instanceof HTMLElement && el.classList.contains("card") && el !== d.card);
  if (!over || over.parentElement !== d.grid) return;
  const box = over.getBoundingClientRect();
  const middle = box.top + box.height / 2;
  const after =
    e.clientY > middle || (Math.abs(e.clientY - middle) < box.height / 4 && e.clientX > box.left + box.width / 2);
  const before = d.card.getBoundingClientRect();
  d.grid.insertBefore(d.card, after ? over.nextElementSibling : over);
  // Keep the card under the pointer after it jumps to its new slot.
  const now = d.card.getBoundingClientRect();
  d.x += now.left - before.left;
  d.y += now.top - before.top;
  d.card.style.transform = `translate(${e.clientX - d.x}px, ${e.clientY - d.y}px)`;
}

function onPointerUp(): void {
  if (!drag) return;
  const { card, grid, moving } = drag;
  drag = null;
  card.style.transform = "";
  card.classList.remove("dragging");
  document.body.classList.remove("is-dragging");
  if (!moving) return;
  // Swallow the click that follows a drag.
  card.addEventListener("click", (ev) => ev.preventDefault(), { once: true, capture: true });
  void saveOrder();
}

/** Wires up dragging, and keeps the selection across htmx swaps. */
export function installCards(): void {
  document.addEventListener("pointerdown", onPointerDown);
  document.addEventListener("pointermove", onPointerMove, { passive: false });
  document.addEventListener("pointerup", onPointerUp);
  document.addEventListener("pointercancel", onPointerUp);
  document.addEventListener("dragstart", (e) => {
    if (closest(e.target, ".card")) e.preventDefault();
  });
  // Don't swap the cards out from under a drag.
  document.addEventListener("htmx:beforeRequest", (e) => {
    if (drag?.moving) e.preventDefault();
  });
  document.addEventListener("htmx:afterSwap", () => {
    if (selectedId) select(selected(), false);
  });
}
