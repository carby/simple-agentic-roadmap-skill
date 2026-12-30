// A workflow's YAML read as text, for the tests of the workflows: there is no
// YAML parser without a dependency. Anything not found where it is looked for
// fails.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { basename } from "node:path";

export const indent = (line) => line.length - line.trimStart().length;

// The lines under lines[at] that are indented more than it, blank ones too.
export function under(lines, at) {
  const rest = lines.slice(at + 1);
  const end = rest.findIndex((line) => line.trim() && indent(line) <= indent(lines[at]));
  return end < 0 ? rest : rest.slice(0, end);
}

// A block scalar's text, without its indentation.
export function text(lines) {
  const width = Math.min(...lines.filter((line) => line.trim()).map(indent));
  return lines.map((line) => line.slice(width)).join("\n");
}

export function read(file) {
  const name = basename(file);
  const lines = readFileSync(file, "utf8").split("\n");

  // The block under the one line that matches.
  function block(within, pattern) {
    const found = within.flatMap((line, i) => (pattern.test(line) ? [i] : []));
    assert.equal(found.length, 1, `${name}: ${found.length} lines match ${pattern}`);
    const body = under(within, found[0]);
    assert.ok(
      body.some((line) => line.trim()),
      `${name}: nothing under ${pattern}`,
    );
    return body;
  }

  const job = (id) => block(block(lines, /^jobs:$/), new RegExp(`^  ${id}:$`));

  // The steps of a job, each from its `- ` line to the next one.
  function steps(id) {
    const all = [];
    for (const line of block(job(id), /^    steps:$/)) {
      if (/^      - /.test(line)) all.push([]);
      all.at(-1)?.push(line);
    }
    return all;
  }

  function step(id, pattern) {
    const found = steps(id).filter((body) => body.some((line) => pattern.test(line)));
    assert.equal(found.length, 1, `${name}: ${found.length} steps of ${id} match ${pattern}`);
    return found[0];
  }

  return { name, lines, block, job, steps, step };
}
