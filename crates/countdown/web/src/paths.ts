/** Entry page addresses: the entry, and its edit page. */

const EDIT = /^(\/entries\/\d+)\/edit\/?$/;

/** The edit page of an entry page, e.g. "/entries/4" -> "/entries/4/edit". */
export function editPath(entryPath: string): string {
  return `${entryPath.replace(/\/+$/, "")}/edit`;
}

/** The entry an edit page belongs to, or null when `path` isn't an edit page. */
export function entryOfEdit(path: string): string | null {
  return EDIT.exec(path)?.[1] ?? null;
}
