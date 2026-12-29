import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { ROOT } from "./helpers.ts";

test("trial: reads a file outside the cli job's checkout", () => {
  assert.ok(readFileSync(join(ROOT, "action.yml"), "utf8"));
});
