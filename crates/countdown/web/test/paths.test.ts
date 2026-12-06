import assert from "node:assert/strict";
import { test } from "node:test";
import { editPath, entryOfEdit } from "../src/paths.ts";

test("editPath adds /edit to an entry page", () => {
  assert.equal(editPath("/entries/4"), "/entries/4/edit");
  assert.equal(editPath("/entries/4/"), "/entries/4/edit");
});

test("entryOfEdit finds the entry of an edit page only", () => {
  assert.equal(entryOfEdit("/entries/12/edit"), "/entries/12");
  assert.equal(entryOfEdit("/entries/12"), null);
  assert.equal(entryOfEdit("/settings"), null);
});
