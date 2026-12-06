/**
 * countdown's browser code: keyboard shortcuts, the command bar, card
 * drag and drop, live timers and form helpers. Pages work without it.
 * Built into assets/app.js by `npm run build`.
 */
import { installCards } from "./cards.ts";
import { $, closest, onPageReady } from "./dom.ts";
import { installForms, restoreSheets } from "./forms.ts";
import { installKeys } from "./keys.ts";
import { installPalette, togglePalette } from "./palette.ts";
import { startClock, startEntryTimer, toggleTwelveHour } from "./timers.ts";

const COPIED_MS = 1500;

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
    const face = closest(e.target, ".clock-face");
    const clock = face?.closest<HTMLElement>(".clock");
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
