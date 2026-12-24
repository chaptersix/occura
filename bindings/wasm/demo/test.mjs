// Checks the prepared examples of the page: mise run wasm-demo.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { Occura } from "../target/demo/js/occura.js";
import { byDialect, byPolicy, CHANGE, complete, DIALECTS, lacks, list } from "../target/demo/demo/list.js";

const read = (path) => readFileSync(new URL(path, import.meta.url));
const occura = await Occura.load(read("../target/demo/occura_wasm.wasm"));
const { cases } = JSON.parse(read("../../../host/conformance.json"));

/** The case with these arguments of `open` and this kind of query. */
function find(call, { format, text, start, zone, policy }) {
  const want = { format, text, start, zone, policy };
  return cases.find(({ open, query }) =>
    query?.call === call && Object.keys(want).every((key) => open[key] === want[key]));
}

test("the README example gives four instants and six", () => {
  const shown = new Map(byPolicy(occura));
  let checked = 0;
  for (const [policy, { items, end }] of shown) {
    // The file has the default as no policy, which is pre-transition here.
    const named = policy === "pre-transition" ? null : policy;
    const expected = find("between", { ...CHANGE, policy: named });
    if (expected === undefined) continue;
    assert.equal(CHANGE.from, BigInt(expected.query.start));
    assert.deepEqual(items.map(Number), expected.expect.value.items, policy);
    assert.equal(expected.expect.value.more, null);
    assert.equal(end, "exhausted");
    checked += 1;
  }
  assert.equal(checked, 4);
  assert.equal(shown.get("pre-transition").items.length, 4);
  assert.equal(shown.get("pre-transition-elapsed").items.length, 6);
  // Not in the file. A gap is skipped as in literal-clock, and a day without
  // an overlap has nothing else to resolve.
  assert.deepEqual(shown.get("skip-later"), shown.get("literal-clock"));
  // 02:00 stands for 06:00Z or 07:00Z. By "When a DST error affects a query"
  // in docs/engine.md it stops any query that needs an instant between them,
  // so 06:00Z is answered and the search for 06:30Z is not.
  assert.deepEqual(shown.get("reject"), {
    items: shown.get("literal-clock").items.slice(0, 1),
    end: "missing-time",
  });
});

test("the cron example is read as each dialect does", () => {
  const shown = new Map(byDialect(occura));
  assert.equal(shown.size, 6);
  let checked = 0;
  for (const [format, { items }] of shown) {
    const expected = find("next", { ...DIALECTS, format, policy: null });
    if (expected === undefined) continue;
    // The page includes its first instant and the query does not. It is not
    // an occurrence, so the first item is the same.
    assert.equal(DIALECTS.from, BigInt(expected.query.after));
    assert.equal(Number(items[0]), expected.expect.value, format);
    checked += 1;
  }
  assert.equal(checked, 3);
  // Not in the file. Temporal needs both, as docs/temporal.md says, and
  // docs/cron.md gives the other two at least six fields.
  assert.deepEqual(shown.get("cron-temporal"), shown.get("cron-kubernetes"));
  for (const format of ["cron-quartz", "cron-eventbridge"]) {
    assert.deepEqual(shown.get(format).items, []);
    assert.match(shown.get(format).end, /^(invalid|unsupported): .*fields/);
  }
});

const daily = { format: "cron-vixie", text: "0 0 * * *", start: null, zone: null, policy: null };
const DAY = 86_400n;

test("a list begins at its first instant and is cut at its length", () => {
  assert.deepEqual(list(occura, { ...daily, from: DAY }, 3), {
    items: [DAY, 2n * DAY, 3n * DAY],
    end: null,
  });
  assert.equal(list(occura, { ...daily, from: DAY + 1n }, 1).items[0], 2n * DAY);
  const first = -62_135_596_800n;
  assert.deepEqual(list(occura, { ...daily, from: first }, 2).items, [first, first + DAY]);
});

test("a list closes its schedule", () => {
  let open = 0;
  const counted = {
    open(...args) {
      const schedule = occura.open(...args);
      open += 1;
      const close = schedule.close.bind(schedule);
      schedule.close = () => { open -= 1; close(); };
      return schedule;
    },
  };
  list(counted, { ...daily, from: 0n }, 3);
  list(counted, { ...daily, from: 1n << 62n }, 3);
  assert.equal(open, 0);
});

test("a list lacks only what it would have shown", () => {
  const items = [10n, 30n];
  for (const end of ["exhausted", "known-empty"]) {
    assert(complete({ items, end }));
    assert(lacks({ items, end }, 20n));
    assert(lacks({ items, end }, 40n));
    assert(!lacks({ items, end }, 30n));
  }
  // Cut, or stopped by a fault: nothing is known past the last item.
  for (const end of [null, "missing-time", "budget-exceeded"]) {
    assert(!complete({ items, end }));
    assert(lacks({ items, end }, 20n));
    assert(!lacks({ items, end }, 40n));
    assert(!lacks({ items: [], end }, 20n));
  }
});

test("bad input gives its status and leaves the module usable", () => {
  const good = { ...CHANGE, policy: null };
  const before = list(occura, good, 10);
  const ends = (change) => {
    const { items, end } = list(occura, { ...good, ...change }, 10);
    assert.deepEqual(items, []);
    return end;
  };
  assert.match(ends({ text: "FREQ=NEVER" }), /^(invalid|unsupported): /);
  assert.equal(ends({ zone: "Mars/Olympus" }), "missing-zone");
  assert.equal(ends({ zone: null }), "missing-zone");
  assert.equal(ends({ policy: "none" }), "unsupported: unknown policy name");
  assert.equal(ends({ from: 1n << 62n }), "out-of-range");
  assert.equal(ends({ from: 1_800_000_000n }), "exhausted");
  assert.deepEqual(list(occura, good, 10), before);
});
