/**
 * countdown's browser code: keyboard shortcuts, the command bar, card
 * drag and drop, live timers and form helpers. Pages work without it.
 * Built into assets/app.js by `npm run build`.
 */
import { installCards } from "./cards.ts";
import { $, closest, onPageReady } from "./dom.ts";
import { installForms, restoreGuide, restoreSheets } from "./forms.ts";
import { shownText } from "./format.ts";
import { installKeys } from "./keys.ts";
import { installPalette, togglePalette } from "./palette.ts";
import { startClock, startEntryTimer, toggleTwelveHour } from "./timers.ts";

const COPIED_MS = 1500;

/**
 * Copies what a ticking element shows now ("2:41:07 PM", "Sunday,
 * December 6, 2026"). Its text keeps ticking, so "Copied" shows as a
 * badge from CSS instead of replacing the text.
 */
function copyLive(el: HTMLElement): void {
  const pieces = el.children.length ? [...el.children].map((c) => c.textContent ?? "") : [el.textContent ?? ""];
  void navigator.clipboard?.writeText(shownText(pieces));
  el.classList.add("copied");
  setTimeout(() => el.classList.remove("copied"), COPIED_MS);
}

/** Small click and submit behaviours named in the markup. */
function installMarkupHooks(): void {
  document.addEventListener("click", (e) => {
    if (closest(e.target, "[data-palette-open]")) togglePalette();
    const copy = closest(e.target, "[data-copy]");
    if (copy) {
      const label = copy.dataset["label"] ?? copy.textContent ?? "";
      copy.dataset["label"] = label;
      void navigator.clipboard?.writeText(copy.dataset["copy"] ?? "");
      copy.textContent = "Copied";
      setTimeout(() => (copy.textContent = label), COPIED_MS);
    }
    const live = closest(e.target, "[data-copy-live]");
    if (live) copyLive(live);
    const mode = closest(e.target, ".clock-mode");
    const clock = mode?.closest<HTMLElement>(".clock");
    if (clock) toggleTwelveHour(clock);
  });
  document.addEventListener("submit", (e) => {
    const message = e.target instanceof HTMLFormElement ? e.target.dataset["confirm"] : undefined;
    if (message && !confirm(message)) e.preventDefault();
  });
}

function boot(): void {
  startEntryTimer();
  startClock();
  restoreSheets();
  restoreGuide();
  if (location.hash === "#edit") $<HTMLInputElement>("#edit input[name=title]")?.focus();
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
