// The module occura_temporal.wasm: mise run wasm.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { gzipSync } from "node:zlib";
import { OccuraError, Status } from "../target/js/occura.js";
import { OccuraTemporal } from "../target/js/temporal.js";

const read = (name) =>
  readFileSync(new URL(`../target/wasm32-unknown-unknown/release/${name}`, import.meta.url));
const wasm = read("occura_temporal.wasm");
const occura = await OccuraTemporal.load(wasm);
const ranges = (...triples) => Int32Array.from(triples.flat());

test("the module is within the size limit", (t) => {
  const limit = Number(process.env.OCCURA_TEMPORAL_GZIP_LIMIT);
  assert(limit > 0, "OCCURA_TEMPORAL_GZIP_LIMIT is not set");
  const size = gzipSync(wasm, { level: 9 }).length;
  t.diagnostic(`occura_temporal.wasm: ${wasm.length} bytes, ${size} with gzip, limit ${limit}`);
  assert(size <= limit, `${size} bytes with gzip exceed the limit of ${limit} in mise.toml`);
});

test("the package resolves its modules by name", async () => {
  assert.equal((await import("occura/temporal")).OccuraTemporal, OccuraTemporal);
  assert(import.meta.resolve("occura/occura_temporal.wasm").endsWith("/release/occura_temporal.wasm"));
});

test("versions", () => {
  assert.equal(occura.versions().temporal_spec, "temporal-calendar-v1");
});

test("another module is refused", async () => {
  await assert.rejects(OccuraTemporal.load(read("occura_wasm.wasm")), TypeError);
});

const nine = {
  second: ranges([0, 0, 0]),
  minute: ranges([0, 0, 0]),
  hour: ranges([9, 0, 0]),
  dayOfMonth: ranges([1, 31, 1]),
  month: ranges([1, 12, 1]),
};

test("calendars, exclusions and comments", () => {
  using schedule = occura.openTemporalSpec({
    calendars: [{ ...nine, dayOfWeek: ranges([0, 6, 1]), comment: "daily" }],
    exclusions: [{ ...nine, dayOfWeek: ranges([0, 0, 0]), comment: "Sundays" }],
  });
  // 2027-01-02T09:00:00Z is a Saturday, and the next is on Monday.
  assert.equal(schedule.next(1_798_880_400n), 1_798_880_400n + 2n * 86_400n);
});

test("intervals, bounds, cron strings and a zone", () => {
  using bounded = occura.openTemporalSpec({
    intervals: BigUint64Array.of(3600n, 60n), start: 3660n, end: 7260n,
  });
  assert.deepEqual(bounded.between(0n, 100_000n).items, BigInt64Array.of(3660n, 7260n));
  using cron = occura.openTemporalSpec({ cronStrings: ["0 12 * * *"] }, { zone: "Europe/Paris" });
  assert.equal(cron.next(0n), 39_600n);
});

test("refusals", () => {
  const status = (name) => (error) =>
    error instanceof OccuraError && error.status === Status[name];
  assert.throws(
    () => occura.openTemporalSpec({ intervals: BigUint64Array.of(0n, 0n) }), status("invalid"),
  );
  assert.throws(
    () => occura.openTemporalSpec({}, { zone: "Nowhere" }), status("missing-zone"),
  );
  assert.throws(() => occura.openTemporalSpec({ intervals: [60n, 0n] }), TypeError);
  assert.throws(() => occura.openTemporalSpec({ calendars: [{ hour: ranges([1]) }] }), TypeError);
});

test("closing gives the memory back", () => {
  const spec = { calendars: [nine], cronStrings: ["@daily"] };
  for (let i = 0; i < 100; i++) occura.openTemporalSpec(spec).close();
  const before = occura.memoryBytes;
  for (let i = 0; i < 20_000; i++) occura.openTemporalSpec(spec).close();
  assert.equal(occura.memoryBytes, before);
});
