/** Calendar buttons beside typed date fields, and show/hide sheets. */
import { $, $$, closest, store } from "./dom.ts";
import { textToIso, withPickedDate } from "./format.ts";

/** The text field a date picker fills, named by its data-picker-for. */
function fieldFor(picker: HTMLInputElement): HTMLInputElement | null {
  const name = picker.dataset["pickerFor"];
  const field = name ? picker.form?.elements.namedItem(name) : null;
  return field instanceof HTMLInputElement ? field : null;
}

/** Opens the picker on the typed date, so it starts where the user is. */
function openPicker(e: MouseEvent): void {
  const button = closest(e.target, ".picker");
  const picker = button && $<HTMLInputElement>("input[type=date]", button);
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

/** Copies the picked date into the field, keeping a typed time. */
function picked(picker: HTMLInputElement): void {
  const field = fieldFor(picker);
  if (!field || !picker.value) return;
  field.value = withPickedDate(field.value, picker.value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.focus();
}

/** Shows or hides a sheet (default: flips it) and remembers the choice. */
export function toggleSheet(id: string, show?: boolean): boolean {
  const sheet = document.getElementById(id);
  if (!sheet) return false;
  const visible = show ?? Boolean(sheet.hidden);
  sheet.hidden = !visible;
  store.set(`sheet:${id}`, visible ? "1" : "0");
  $$(`[data-toggle="${CSS.escape(id)}"]`).forEach((b) => b.setAttribute("aria-expanded", String(visible)));
  document.body.classList.toggle(`with-${id}`, visible);
  return true;
}

/** Flips the page's first sheet (the R key). Returns whether there was one. */
export function toggleFirstSheet(): boolean {
  const id = $("[data-toggle]")?.dataset["toggle"];
  return id ? toggleSheet(id) : false;
}

/** Re-opens the sheets that were open last time. */
export function restoreSheets(): void {
  $$("[data-toggle]").forEach((b) => {
    const id = b.dataset["toggle"];
    if (id && store.get(`sheet:${id}`) === "1") toggleSheet(id, true);
  });
}

/** Opens or closes the quick add guide the way the user last left it. */
export function restoreGuide(): void {
  const guide = $<HTMLDetailsElement>("details.guide");
  const saved = store.get("guide");
  if (guide && saved) guide.open = saved === "1";
}

export function installForms(): void {
  // "toggle" doesn't bubble, so listen while it is captured.
  document.addEventListener(
    "toggle",
    (e) => {
      if (e.target instanceof HTMLDetailsElement && e.target.matches("details.guide")) {
        store.set("guide", e.target.open ? "1" : "0");
      }
    },
    true,
  );
  document.addEventListener("click", (e) => {
    openPicker(e);
    const toggle = closest(e.target, "[data-toggle]")?.dataset["toggle"];
    if (toggle) toggleSheet(toggle);
  });
  // A typed new group replaces the picked one; picking one clears it.
  document.addEventListener("input", (e) => {
    const field = e.target;
    if (!(field instanceof HTMLInputElement) || !field.matches(".group-picker input[name=new_group]")) return;
    const picker = field.closest("fieldset");
    if (!picker || !field.value.trim()) return;
    $$<HTMLInputElement>("input[type=radio]", picker).forEach((r) => (r.checked = false));
  });
  document.addEventListener("change", (e) => {
    const radio = e.target;
    if (!(radio instanceof HTMLInputElement) || !radio.matches(".group-picker input[type=radio]")) return;
    const field = radio.closest("fieldset")?.querySelector<HTMLInputElement>("input[name=new_group]");
    if (field) field.value = "";
  });
  // The custom color picker carries its color into its radio and picks it.
  document.addEventListener("input", (e) => {
    const picker = e.target;
    if (!(picker instanceof HTMLInputElement) || !picker.matches(".color-picker input[type=color]")) return;
    const radio = picker.parentElement?.querySelector<HTMLInputElement>("input[data-custom-color]");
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
