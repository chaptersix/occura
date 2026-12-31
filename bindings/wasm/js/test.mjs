// Runs against the built modules and wrapper: mise run wasm. As it is, this file
// tests occura_wasm.wasm. calendar.mjs imports it with the query `?calendar`, and
// then every test here runs on occura_calendar.wasm.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { gzipSync } from "node:zlib";
import { NO_ROW, Occura, OccuraError, Status } from "../target/js/occura.js";
import { OccuraCalendar } from "../target/js/calendar.js";

const calendar = new URL(import.meta.url).search === "?calendar";
const [name, limitName] = calendar
  ? ["occura_calendar.wasm", "OCCURA_CALENDAR_GZIP_LIMIT"]
  : ["occura_wasm.wasm", "OCCURA_GZIP_LIMIT"];
const read = (path) => readFileSync(new URL(path, import.meta.url));
const wasm = read(`../target/wasm32-unknown-unknown/release/${name}`);
export const file = JSON.parse(read("../../../host/conformance.json"));
export const module = await WebAssembly.compile(wasm);
export const occura = await (calendar ? OccuraCalendar : Occura).load(module);

/** The status and reason of a call, and its value if it has one. */
export function outcome(call) {
  try {
    const value = call();
    return { status: value in Status ? Status[value] : 0, reason: 0, value };
  } catch (error) {
    if (!(error instanceof OccuraError)) throw error;
    return { status: error.status, reason: error.reason };
  }
}

export const failsWith = (name, call) => assert.equal(outcome(call).status, Status[name]);

test("the module has no imports", () => {
  assert.deepEqual(WebAssembly.Module.imports(module), []);
});

test("the module is within the size limit", (t) => {
  const limit = Number(process.env[limitName]);
  assert(limit > 0, `${limitName} is not set`);
  const size = gzipSync(wasm, { level: 9 }).length;
  t.diagnostic(`${name}: ${wasm.length} bytes, ${size} with gzip, limit ${limit}`);
  assert(size <= limit, `${size} bytes with gzip exceed the limit of ${limit} in mise.toml`);
});

function ask(schedule, query) {
  const { call, effort, max_items: items } = query;
  const at = (key) => BigInt(query[key]);
  switch (call) {
    case "next":
      return schedule.next(at("after"), effort);
    case "previous":
      return schedule.previous(at("before"), effort);
    case "matches":
      return schedule.matches(at("at"), effort);
    case "between":
      return schedule.between(at("start"), at("end"), items, effort);
    case "resume":
      return schedule.resume(at("start"), at("end"), at("last"), items, effort);
    case "overlapping":
      return schedule.overlapping(at("start"), at("end"), items, effort);
    case "resume_overlapping":
      return schedule.resumeOverlapping(
        at("start"), at("end"), at("last_start"), at("last_key"), items, effort,
      );
    case "end_of":
      return schedule.endOf(at("start"), effort);
    default:
      throw new Error(`unknown call ${call}`);
  }
}

/** A value as the file writes it. */
function plain(value) {
  if (typeof value === "bigint") return Number(value);
  if (typeof value !== "object" || value === null) return value;
  // A page of overlapping occurrences has columns, and an item of the file is
  // [key, start, end].
  if (value.items === undefined) {
    const { key, start, end, more } = value;
    assert.deepEqual([start.length, end.length], [key.length, key.length]);
    return {
      items: Array.from(key, (k, i) => [k, start[i], end[i]].map(Number)),
      more: more === null ? null : [Number(more.start), Number(more.key)],
    };
  }
  return {
    items: Array.from(value.items, Number),
    more: value.more === null ? null : Number(value.more),
  };
}

test("host/conformance.json has no list that goes unrun", (t) => {
  assert.equal(file.version, 1);
  if (!calendar) t.diagnostic(`${name} has no calls for the list calendars`);
  const known = ["batches", "calendars", "cases", "spans", "tzdb", "version"];
  assert.deepEqual(Object.keys(file).sort(), known);
});

/** Run single calls of the file, from `open` on. */
function runCases(cases) {
  assert(cases?.length > 0, "the file has no cases");
  const running = occura.versions().tzdb;
  for (const { name, open, query, expect } of cases) {
    const say = `${name}: the file is for tzdb ${file.tzdb}, the module has ${running}`;
    const { format, text, ...options } = open;
    let schedule;
    let got = outcome(() => (schedule = occura.open(format, text, options)));
    assert.equal(got.status === 0, query !== null, `${say}, open gave ${got.status}`);
    if (query !== null) got = outcome(() => ask(schedule, query));
    const want = { status: expect.status, reason: expect.reason ?? got.reason };
    if (got.status === 0) got.value = plain(got.value);
    else delete got.value;
    if (expect.value !== undefined) want.value = expect.value;
    assert.deepEqual(got, want, say);
    schedule?.close();
  }
}

test("every case of host/conformance.json", () => runCases(file.cases));

test("every one of the spans of host/conformance.json", () => runCases(file.spans));

test("a batch agrees with the file", () => {
  const cases = file.cases.filter(({ query }) => query?.call === "next");
  const column = (key) => cases.map(({ open }) => open[key]);
  const rows = {
    format: column("format"), text: column("text"), start: column("start"),
    zone: column("zone"), policy: column("policy"), length: column("length"),
  };
  const after = BigInt64Array.from(cases, ({ query }) => BigInt(query.after));
  for (const keep of [true, false]) {
    const batch = occura.openBatch(rows, keep);
    cases.forEach(({ name, query, expect }, row) => {
      const span = { start: row, end: row + 1, effort: query.effort };
      const got = batch.next(after.slice(row, row + 1), span);
      assert.equal(got.status[0], expect.status, name);
      assert.equal(got.unix[0], BigInt(expect.value ?? 0), name);
      if (expect.reason !== undefined) assert.equal(got.reason[0], expect.reason, name);
    });
    batch.close();
  }
});

/** Make one batch call. Give the statuses, reasons, values and best as the file has them. */
function askBatch(batch, query, best) {
  const { call, from, to, row_effort: effort } = query;
  const span = { start: from, end: to, effort, callEffort: BigInt(query.call_effort) };
  const after = Array.isArray(query.after)
    ? BigInt64Array.from(query.after, BigInt)
    : BigInt(query.after ?? 0);
  let answers;
  switch (call) {
    case "next":
      answers = batch.next(after, span);
      break;
    case "due": {
      const [start, end] = [BigInt(query.start), BigInt(query.end)];
      answers = batch.due(start, end, query.max_items, span, query.room);
      break;
    }
    case "spans": {
      const [start, end] = [BigInt(query.start), BigInt(query.end)];
      answers = batch.spans(start, end, query.max_items, span, query.room);
      break;
    }
    case "earliest":
      answers = batch.earliest(after, query.most, span, best);
      break;
    case "least":
      answers = batch.least(after, Uint32Array.from(query.group), query.groups, span, best);
      break;
    default:
      throw new Error(`unknown batch call ${call}`);
  }
  const { pairs, entries } = answers;
  const value = (i) => {
    if (call === "spans") {
      const { key, start, end } = entries;
      const all = Array.from(key, (k, at) => [k, start[at], end[at]].map(Number));
      const items = all.filter((_, at) => entries.row[at] === from + i);
      const [k, s] = items.at(-1) ?? [];
      return { items, more: answers.more[i] === 1 ? [s, k] : null };
    }
    if (call !== "due") return Number(answers.unix[i]);
    const items = Array.from(pairs.unix, Number).filter((_, at) => pairs.row[at] === from + i);
    return { items, more: answers.more[i] === 1 ? items.at(-1) : null };
  };
  const row = (pairs ?? entries)?.row;
  if (row !== undefined) {
    assert.deepEqual(row, row.slice().sort(), "items are in the order of rows");
  }
  return { ...answers, value };
}

/** Make the calls of a batch or a calendar of the file. */
export function runCalls(batch, calls, name) {
  let best;
  calls.forEach(({ query, expect }, at) => {
    const say = `${name}, call ${at}, tzdb ${file.tzdb} in the file`;
    const got = askBatch(batch, query, best);
    assert.equal(got.status.length, expect.rows.length, say);
    const answered = expect.rows.map((want, i) => {
      const row = { status: got.status[i] };
      if (want.reason !== undefined) row.reason = got.reason[i];
      if (row.status === 0) row.value = got.value(i);
      return row;
    });
    assert.deepEqual(answered, expect.rows, say);
    assert.equal(got.resume, expect.resume, say);
    best = got.best;
    const least = best && Array.from(best.row, (row, i) =>
      row === NO_ROW ? null : [row, Number(best.unix[i])]);
    assert.deepEqual(least, expect.best, say);
  });
}

test("every batch of host/conformance.json", () => {
  assert(file.batches?.length > 0, "the file has no batches");
  for (const { name, rows, calls } of file.batches) {
    const column = (key) => rows.map((row) => row[key]);
    const columns = {
      format: column("format"), text: column("text"), start: column("start"),
      zone: column("zone"), policy: column("policy"), length: column("length"),
    };
    for (const keep of [true, false]) {
      const batch = occura.openBatch(columns, keep);
      runCalls(batch, calls, `${name}, keep ${keep}`);
      batch.close();
    }
  }
});

test("a closed handle is a status", () => {
  const schedule = occura.open("cron-vixie", "0 0 * * *");
  const batch = occura.openBatch({ format: "cron-vixie", text: ["0 0 * * *"] });
  const row = batch.row(0);
  schedule.close();
  schedule.close();
  batch.close();
  failsWith("closed-handle", () => schedule.next(0n));
  failsWith("closed-handle", () => schedule.previous(0n));
  failsWith("closed-handle", () => schedule.matches(0n));
  failsWith("closed-handle", () => schedule.between(0n, 1n));
  failsWith("closed-handle", () => schedule.resume(0n, 9n, 1n));
  failsWith("closed-handle", () => schedule.overlapping(0n, 1n));
  failsWith("closed-handle", () => schedule.resumeOverlapping(0n, 9n, 1n, 1n));
  failsWith("closed-handle", () => schedule.endOf(0n));
  failsWith("closed-handle", () => batch.next(0n));
  failsWith("closed-handle", () => batch.due(0n, 1n, 1));
  failsWith("closed-handle", () => batch.spans(0n, 1n, 1));
  failsWith("closed-handle", () => batch.earliest(0n, 1));
  failsWith("closed-handle", () => batch.least(0n, new Uint32Array(1), 1));
  failsWith("closed-handle", () => batch.row(0));
  // A row keeps what it needs.
  assert.equal(row.next(0n), 86_400n);
  assert.equal(row.previous(0n), -86_400n);
  row.close();
  failsWith("closed-handle", () => row.next(0n));
});

test("numbers that WebAssembly would wrap are refused", () => {
  const schedule = occura.open("cron-vixie", "0 0 * * *");
  assert.throws(() => schedule.next(1n << 63n), RangeError);
  assert.throws(() => schedule.next(0), TypeError);
  assert.throws(() => schedule.next(0n, 2 ** 32), RangeError);
  assert.throws(() => schedule.next(0n, -1), RangeError);
  assert.throws(() => schedule.between(0n, 1n, 1.5), RangeError);
  failsWith("out-of-range", () => schedule.next((1n << 63n) - 1n));
  assert.throws(() => schedule.previous(1n << 63n), RangeError);
  assert.throws(() => schedule.previous(0), TypeError);
  assert.throws(() => schedule.previous(0n, 2 ** 32), RangeError);
  assert.throws(() => schedule.previous(0n, -1), RangeError);
  failsWith("out-of-range", () => schedule.previous((1n << 63n) - 1n));
  assert.throws(() => schedule.overlapping(1n << 63n, 0n), RangeError);
  assert.throws(() => schedule.overlapping(0n, 1), TypeError);
  assert.throws(() => schedule.overlapping(0n, 1n, 1.5), RangeError);
  assert.throws(() => schedule.overlapping(0n, 1n, 1, 2 ** 32), RangeError);
  assert.throws(() => schedule.resumeOverlapping(0n, 1n, 0, 0n), TypeError);
  assert.throws(() => schedule.resumeOverlapping(0n, 1n, 0n, 1n << 63n), RangeError);
  assert.throws(() => schedule.resumeOverlapping(0n, 1n, 0n, 0n, -1), RangeError);
  assert.throws(() => schedule.endOf(0), TypeError);
  assert.throws(() => schedule.endOf(0n, 2 ** 32), RangeError);
  schedule.close();
});

test("an error says why", () => {
  assert.throws(() => occura.open("cron-vixie", "0 0 * *"), {
    name: "OccuraError",
    status: Status.invalid,
    reason: 166,
    message: "invalid: expected five fields",
  });
  const rule = occura.open("rrule-value", "FREQ=DAILY", { start: "20250101T000000Z" });
  assert.throws(() => rule.previous(1_800_000_000n), {
    status: Status.unsupported,
    reason: 6,
    message: "unsupported: previous occurrence of an RRULE format",
  });
  rule.close();
  // Text over the room that is kept between calls moves the memory.
  failsWith("input-limit", () => occura.open("cron-vixie", "é".repeat(5_000_000)));
});

const DAY = 86_400n;
/** 9999-12-31T00:00:00Z, the last midnight. A day later is year 10000. */
const LAST_DAY = 253_402_214_400n;

/** A page or the entries of a batch with plain arrays. */
const columns = ({ key, start, end }) => [Array.from(key), Array.from(start), Array.from(end)];

test("a length gives every occurrence an end", () => {
  const daily = occura.open("cron-vixie", "0 0 * * *", { length: "P1DT2H" });
  assert.equal(daily.endOf(0n), 93_600n);
  assert.equal(daily.endOf(1n), null);
  // At 1 the occurrences of 0 and of the day before are in progress: they
  // last until 93600 and 7200. That of DAY starts in the window.
  const all = daily.overlapping(1n, DAY + 1n);
  assert.deepEqual(columns(all), [[-DAY, 0n, DAY], [-DAY, 0n, DAY], [7200n, 93_600n, DAY + 93_600n]]);
  assert.equal(all.more, null);
  const first = daily.overlapping(1n, DAY + 1n, 2);
  assert.deepEqual(columns(first), [[-DAY, 0n], [-DAY, 0n], [7200n, 93_600n]]);
  assert.deepEqual(first.more, { start: 0n, key: 0n });
  const { start, key } = first.more;
  const rest = daily.resumeOverlapping(1n, DAY + 1n, start, key, 2);
  assert.deepEqual(columns(rest), [[DAY], [DAY], [DAY + 93_600n]]);
  assert.equal(rest.more, null);
  const none = daily.overlapping(1n, 1n);
  assert.deepEqual(columns(none), [[], [], []]);
  daily.close();
  // Without a length an occurrence ends where it starts.
  const instant = occura.open("cron-vixie", "0 0 * * *", { length: null });
  assert.equal(instant.endOf(DAY), DAY);
  assert.deepEqual(columns(instant.overlapping(1n, DAY + 1n)), [[DAY], [DAY], [DAY]]);
  instant.close();
});

test("a length that is refused says why", () => {
  const daily = ["cron-vixie", "0 0 * * *", {}];
  const dates = ["rrule-fragment", "DTSTART;VALUE=DATE:20250101", { zone: "Europe/Paris" }];
  const ended = ["rrule-fragment", "DTSTART:20250101T000000Z\nDURATION:PT1H", {}];
  for (const [[format, text, options], length, status, reason] of [
    [daily, "1h", "invalid", 244],
    [daily, "", "invalid", 244],
    [daily, "-PT1H", "invalid", 245],
    [daily, "PT0S", "invalid", 246],
    [dates, "PT1H", "invalid", 247],
    [ended, "PT1H", "invalid", 248],
    [daily, "P10000000W", "out-of-range", 0],
  ]) {
    const got = outcome(() => occura.open(format, text, { ...options, length }));
    assert.deepEqual(got, { status: Status[status], reason }, length);
  }
});

test("the calls for overlap give their statuses", () => {
  const daily = occura.open("cron-vixie", "0 0 * * *", { length: "P1D" });
  failsWith("invalid", () => daily.overlapping(1n, 0n));
  failsWith("invalid", () => daily.overlapping(0n, 1n, 0));
  failsWith("input-limit", () => daily.overlapping(0n, 1n, 65_537));
  failsWith("input-limit", () => daily.overlapping(0n, 1n, 2 ** 32 - 1));
  failsWith("budget-exceeded", () => daily.overlapping(0n, 1n, 1, 0));
  failsWith("budget-exceeded", () => daily.endOf(0n, 0));
  // A cursor at the end of the window, and one whose two values differ.
  for (const [start, key] of [[DAY, DAY], [0n, 1n]]) {
    const got = outcome(() => daily.resumeOverlapping(0n, DAY, start, key));
    assert.deepEqual(got, { status: Status.invalid, reason: 100 });
  }
  // The last occurrence starts in year 9999 and ends after it.
  assert.equal(daily.next(LAST_DAY - 1n), LAST_DAY);
  failsWith("out-of-range", () => daily.endOf(LAST_DAY));
  failsWith("out-of-range", () => daily.overlapping(LAST_DAY, LAST_DAY + 1n));
  failsWith("out-of-range", () => daily.resumeOverlapping(
    LAST_DAY - DAY, LAST_DAY + 1n, LAST_DAY - DAY, LAST_DAY - DAY,
  ));
  failsWith("out-of-range", () => daily.endOf(LAST_DAY + DAY));
  daily.close();
  // 2025-11-02 01:30 occurs twice in New York, from 05:30 UTC.
  const strict = occura.open("cron-kubernetes", "30 1 * * *", {
    zone: "America/New_York", policy: "reject", length: "PT1H",
  });
  const [from, to] = [1_762_056_000n, 1_762_070_000n];
  failsWith("repeated-time", () => strict.overlapping(from, to));
  failsWith("repeated-time", () => strict.resumeOverlapping(from, to, from, from));
  failsWith("repeated-time", () => strict.endOf(1_762_061_400n));
  strict.close();
});

for (const keep of [true, false]) {
  test(`batch spans equal single calls, keep ${keep}`, () => {
    const zone = "America/New_York";
    // Equal rows, a row that does not open, one that rejects the repeated
    // time, and one whose occurrence ends after year 9999.
    const rows = [
      ["30 1 * * *", "literal-clock", "PT1H"],
      ["30 1 * * *", "literal-clock", null],
      ["30 1 * * *", "literal-clock", "PT0S"],
      ["30 1 * * *", "reject", "PT1H"],
      ["30 1 * * *", "literal-clock", "PT1H"],
      ["DTSTART:20251102T053000Z", "literal-clock", "P3000000D", "rrule-fragment", null],
      ["30 1 * * *", "literal-clock", "P1D"],
    ];
    const column = (i) => rows.map((row) => row[i]);
    const batch = occura.openBatch({
      format: column(3).map((format) => format ?? "cron-kubernetes"),
      text: column(0),
      zone: rows.map((row) => (row.length > 4 ? row[4] : zone)),
      policy: column(1),
      length: column(2),
    }, keep);
    const n = rows.length;
    const [from, to] = [1_762_056_000n, 1_762_200_000n];
    const single = rows.map((_, row) => {
      let schedule;
      const got = outcome(() => (schedule = batch.row(row)));
      if (got.status !== 0) return got;
      const page = outcome(() => schedule.overlapping(from, to, 2));
      schedule.close();
      return page;
    });
    assert.deepEqual(single.map((s) => s.status), [
      0, 0, Status.invalid, Status["repeated-time"], 0, Status["out-of-range"], 0,
    ]);
    const all = batch.spans(from, to, 2);
    assert.equal(all.resume, null);
    assert.deepEqual(Array.from(all.status), single.map((s) => s.status));
    assert.deepEqual(Array.from(all.reason), single.map((s) => s.reason));
    const entries = single.flatMap((s, row) => (s.status !== 0 ? [] : Array.from(
      s.value.key, (key, i) => [row, key, s.value.start[i], s.value.end[i]])));
    const found = ({ row, key, start, end }) =>
      Array.from(row, (r, i) => [r, key[i], start[i], end[i]]);
    assert.deepEqual(found(all.entries), entries);
    const more = single.map((s) => Number((s.value?.more ?? null) !== null));
    assert.deepEqual(Array.from(all.more), more);
    // The entries of a row that has more are a cursor for its schedule.
    const row = batch.row(0);
    const { entries: e } = all;
    const rest = row.resumeOverlapping(from, to, e.start[1], e.key[1], 2);
    assert.equal(rest.key.length, 1);
    row.close();

    const some = batch.spans(from, to, 2, {}, 3);
    assert.equal(some.resume, 1);
    assert.equal(some.status[1], Status["not-attempted"]);
    assert.deepEqual(found(some.entries), entries.slice(0, 2));
    const after = batch.spans(from, to, 2, { start: some.resume });
    assert.deepEqual([...found(some.entries), ...found(after.entries)], entries);
    assert.equal(batch.spans(from, to, 2, { effort: 1000, callEffort: 2999n }).resume, 2);
    failsWith("invalid", () => batch.spans(from, to, 2, {}, 1));
    const reversed = batch.spans(to, from, 2, { end: 2 });
    assert.deepEqual(Array.from(reversed.status), [Status.invalid, Status.invalid]);
    assert.equal(batch.spans(from, to, 2, { start: n }).status.length, 0);
    // A bad column of lengths.
    assert.throws(() => occura.openBatch({
      format: "cron-vixie", text: ["0 0 * * *"], length: [],
    }, keep), RangeError);
    batch.close();
  });
}

const hours = Array.from({ length: 24 }, (_, hour) => `0 ${hour} * * *`);

for (const keep of [true, false]) {
  test(`batch calls equal single calls, keep ${keep}`, () => {
    const text = [...hours, "bad", ...hours];
    const batch = occura.openBatch({ format: "cron-vixie", text, zone: "America/New_York" }, keep);
    const n = text.length;
    assert.equal(batch.length, n);
    const start = 1_710_000_000n;
    const single = text.map((_, row) => {
      let schedule;
      const got = outcome(() => (schedule = batch.row(row)));
      if (got.status !== 0) return got;
      const next = schedule.next(start);
      const page = schedule.between(start, start + 3n * DAY, 2);
      schedule.close();
      return { status: 0, reason: 0, next, page };
    });
    assert.equal(single[24].status, Status.invalid);
    failsWith("invalid", () => batch.row(n));

    const all = batch.next(start);
    assert.deepEqual(Array.from(all.status), single.map((s) => s.status));
    assert.deepEqual(Array.from(all.reason), single.map((s) => s.reason));
    assert.deepEqual(Array.from(all.unix), single.map((s) => s.next ?? 0n));
    assert.equal(all.resume, null);
    assert.deepEqual(batch.next(new BigInt64Array(n).fill(start)), all);

    // Stop after ten rows and go on from there.
    const first = batch.next(start, { effort: 1000, callEffort: 10_999n });
    assert.equal(first.resume, 10);
    assert.equal(first.status[10], Status["not-attempted"]);
    const second = batch.next(start, { start: 10 });
    assert.deepEqual([...first.unix.slice(0, 10), ...second.unix], [...all.unix]);

    const answers = single.flatMap((s, row) => (s.status === 0 ? [{ row, unix: s.next }] : []));
    answers.sort((a, b) => Number(a.unix - b.unix) || a.row - b.row);
    const half = batch.earliest(start, 5, { end: 20 });
    const { best } = batch.earliest(start, 5, { start: 20 }, half.best);
    assert.deepEqual(Array.from(best.row), answers.slice(0, 5).map((a) => a.row));
    assert.deepEqual(Array.from(best.unix), answers.slice(0, 5).map((a) => a.unix));
    assert.equal(batch.earliest(start, 100).best.row.length, n - 1);

    // Groups by parity, and one without rows.
    const group = Uint32Array.from(text, (_, row) => row % 2);
    const left = batch.least(start, group.slice(0, 7), 3, { end: 7 });
    const least = batch.least(start, group.slice(7), 3, { start: 7 }, left.best).best;
    const of = (g) => answers.find((a) => a.row % 2 === g);
    assert.deepEqual(Array.from(least.row), [of(0).row, of(1).row, NO_ROW]);
    assert.deepEqual(Array.from(least.unix), [of(0).unix, of(1).unix, 0n]);
    failsWith("invalid", () => batch.least(start, group, 1));

    const due = batch.due(start, start + 3n * DAY, 2);
    assert.equal(due.resume, null);
    const pairs = single.flatMap((s, row) =>
      s.status === 0 ? Array.from(s.page.items, (unix) => [row, unix]) : []);
    assert.deepEqual(Array.from(due.pairs.row, (row, i) => [row, due.pairs.unix[i]]), pairs);
    const more = single.map((s) => Number((s.page?.more ?? null) !== null));
    assert.deepEqual(Array.from(due.more), more);
    const some = batch.due(start, start + 3n * DAY, 2, {}, 7);
    assert.equal(some.resume, 3);
    assert.equal(some.pairs.row.length, 6);
    failsWith("invalid", () => batch.due(start, start + DAY, 2, {}, 1));

    assert.throws(() => batch.next(new BigInt64Array(1)), RangeError);
    assert.throws(() => batch.next(0n, { end: n + 1 }), RangeError);
    batch.close();
  });
}

test("columns of different lengths are refused, and none is a batch", () => {
  assert.throws(() => occura.openBatch({ format: ["cron-vixie"], text: [] }), RangeError);
  const batch = occura.openBatch({ format: "cron-vixie", text: [] });
  assert.equal(batch.next(0n).status.length, 0);
  assert.equal(batch.due(0n, 1n, 1).pairs.row.length, 0);
  batch.close();
});

test("columns of the wrong type are refused", () => {
  const batch = occura.openBatch({ format: "cron-vixie", text: ["0 0 * * *", "0 1 * * *"] });
  const best = { row: [0], unix: [0n] };
  assert.throws(() => batch.next([0n, 0n]), TypeError);
  assert.throws(() => batch.next(null), TypeError);
  assert.throws(() => batch.earliest(0n, 1, {}, best), TypeError);
  assert.throws(() => batch.least(0n, new Uint32Array(2), 1, {}, best), TypeError);
  assert.throws(() => batch.least(0n, [0, 0], 1), TypeError);
  assert.throws(() => batch.row(-1), RangeError);
  assert.throws(() => batch.row(2 ** 32), RangeError);
  batch.close();
  const text = ["0 0 * * *", null];
  assert.throws(() => occura.openBatch({ format: "cron-vixie", text }), /row 1/);
});

test("the default room of due is bounded", () => {
  const text = Array.from({ length: 3000 }, () => "* * * * *");
  const batch = occura.openBatch({ format: "cron-vixie", text });
  const size = occura.memoryBytes;
  const due = batch.due(0n, 6000n, 65_536);
  assert.equal(due.pairs.row.length, 300_000);
  assert(occura.memoryBytes - size < 64 * 2 ** 20);
  // Spans have fewer entries by default, since each takes more bytes.
  const spans = batch.spans(0n, 6000n, 65_536);
  assert.equal(spans.entries.row.length, 300_000);
  assert.equal(batch.spans(0n, 86_400n, 65_536).resume, Math.floor(449_389 / 1440));
  // Over the limit of a page, each row says so.
  for (const items of [65_537, 2 ** 32 - 1]) {
    const { status } = batch.due(0n, 60n, items);
    assert(status.every((s) => s === Status["input-limit"]));
  }
  // More pairs than the default holds are continued.
  const rest = batch.due(0n, 86_400n, 65_536);
  assert.equal(rest.resume, Math.floor(1_048_576 / 1440));
  batch.close();
});

test("the default room of spans is the bytes of that of due", () => {
  // As many entries of 28 bytes as fit in 1,048,576 pairs of 12.
  const most = Math.floor((1_048_576 * 12) / 28);
  assert.equal(most, 449_389);
  // 312 days of minutes, then 60 minutes of hour 0 and 49 of hour 1.
  const text = [...Array.from({ length: 312 }, () => "* * * * *"), "* 0 * * *", "0-48 1 * * *"];
  assert.equal(312 * 1440 + 60 + 49, most);
  for (const [extra, resume] of [[[], null], [["0 0 * * *"], 314]]) {
    const batch = occura.openBatch({ format: "cron-vixie", text: [...text, ...extra] });
    const spans = batch.spans(0n, 86_400n, 1440);
    assert.equal(spans.entries.row.length, most);
    assert.equal(spans.resume, resume);
    batch.close();
  }
});

test("rows that share text share its copy", () => {
  const text = Array.from({ length: 20_000 }, () => `${" ".repeat(60_000)}0 0 * * *`);
  const size = occura.memoryBytes;
  const batch = occura.openBatch({ format: "cron-vixie", text }, false);
  assert(occura.memoryBytes - size < 16 * 2 ** 20);
  batch.close();
});

test("addresses beyond 2^31 work", async (t) => {
  // Reserve half of the address space, which the allocator then leaves alone.
  const instantiate = WebAssembly.instantiate;
  t.mock.method(WebAssembly, "instantiate", async (...args) => {
    const instance = await instantiate(...args);
    instance.exports.memory.grow(32_768);
    return instance;
  });
  const far = await Occura.load(module);
  // Larger than what is free below.
  const text = Array.from({ length: 20_000 }, (_, i) => `${i % 60} ${i % 24} * * *`);
  const rows = { format: "cron-vixie", text, zone: "Europe/Paris" };
  const [there, here] = [far.openBatch(rows), occura.openBatch(rows)];
  assert(far.memoryBytes > 2 ** 31);
  assert.deepEqual(there.next(0n), here.next(0n));
  assert.deepEqual(there.earliest(0n, 9), here.earliest(0n, 9));
  assert.deepEqual(there.due(0n, DAY, 2), here.due(0n, DAY, 2));
  assert.deepEqual(there.spans(0n, DAY, 2), here.spans(0n, DAY, 2));
  const one = [there.row(1), here.row(1)];
  assert.deepEqual(one[0].overlapping(0n, DAY), one[1].overlapping(0n, DAY));
  one.forEach((schedule) => schedule.close());
  assert.deepEqual(far.versions(), occura.versions());
  here.close();
});

test("versions", () => {
  const { engine, tzdb, profiles } = occura.versions();
  assert.match(engine, /^\d+\.\d+\.\d+/);
  assert.match(tzdb, /^\d{4}[a-z]$/);
  assert.equal(profiles["cron-vixie"], "cron-vixie-v1");
});

// The exports without the wrapper, as another language would call them.
const { exports: raw } = await WebAssembly.instantiate(module, {});

/** A buffer with these bytes. */
function put(bytes) {
  const address = raw.occura_alloc(bytes.length);
  new Uint8Array(raw.memory.buffer).set(bytes, address);
  return [address, bytes.length];
}

test("a wrong buffer and invalid UTF-8 are statuses", () => {
  const out = raw.occura_alloc(24);
  const field = (offset) => new DataView(raw.memory.buffer).getUint32(out + offset, true);
  const format = put(Buffer.from("cron-vixie"));
  const daily = put(Buffer.from("0 0 * * *"));
  const none = [0, 0];
  const open = (...args) => raw.occura_open(...args.flat(), out);
  const plain = (text, length = none) => open(format, text, none, none, none, length);

  assert.equal(plain(put([0x30, 0xff])), Status["invalid-utf8"]);
  assert.equal(plain(none), Status["bad-buffer"]);
  assert.equal(plain([daily[0], daily[1] + 1]), Status["bad-buffer"]);
  assert.equal(plain([2 ** 32 - 1, 2 ** 32 - 1]), Status["bad-buffer"]);
  assert.equal(plain(daily, put([0xff])), Status["invalid-utf8"]);
  assert.equal(plain(daily, [0, 1]), Status["bad-buffer"]);
  assert.equal(plain(daily), 0);
  const handle = new DataView(raw.memory.buffer).getBigInt64(out, true);

  // No record, one byte short of a record, and an address in no buffer.
  for (const place of [0, out + 1, 8]) {
    assert.equal(raw.occura_next(handle, 0n, 1000, place), Status["bad-buffer"]);
  }
  const [items] = put(new Uint8Array(16));
  const between = (room) => raw.occura_between(handle, 0n, 864_000n, 5, 1000, items, room, out);
  assert.equal(between(3), Status["bad-buffer"]);
  assert.equal(between(2), Status["buffer-too-small"]);
  assert.equal(field(12), 5, "the count says how much room it takes");

  // Three columns and two instants for the cursor. Nothing is written unless
  // each has its room.
  const column = () => put(new Uint8Array(16).fill(7))[0];
  const [key, start, end, cursor] = [column(), column(), column(), column()];
  const untouched = () => [key, start, end, cursor].every((at) =>
    new Uint8Array(raw.memory.buffer, at, 16).every((byte) => byte === 7));
  const overlapping = (columns, room, to = 864_000n) =>
    raw.occura_overlapping(handle, 0n, to, 5, 1000, ...columns, room, out);
  const resume = (columns, room) =>
    raw.occura_resume_overlapping(handle, 0n, 864_000n, 0n, 0n, 5, 1000, ...columns, room, out);
  const columns = [key, start, end, cursor];
  for (const call of [overlapping, resume]) {
    assert.equal(call(columns, 3), Status["bad-buffer"]);
    for (let i = 0; i < 4; i++) {
      assert.equal(call(columns.with(i, 8), 2), Status["bad-buffer"]);
    }
    assert.equal(call(columns, 2), Status["buffer-too-small"]);
    assert.equal(field(12), 5);
    assert(untouched());
  }
  // A page without more leaves the cursor alone.
  assert.equal(overlapping(columns, 2, 86_401n), 0);
  assert.deepEqual([field(12), field(16)], [2, 0]);
  assert(new Uint8Array(raw.memory.buffer, cursor, 16).every((byte) => byte === 7));

  assert.equal(raw.occura_next(handle + 1n, 0n, 1000, out), Status["closed-handle"]);
  assert.equal(raw.occura_next(0n, 0n, 1000, out), Status["closed-handle"]);
  assert.equal(raw.occura_free(items), 0);
  assert.equal(raw.occura_free(items), Status["bad-buffer"]);
  assert.equal(raw.occura_close(handle), 0);
  assert.equal(raw.occura_close(handle), Status["closed-handle"]);
  assert.equal(raw.occura_alloc(2 ** 32 - 1), 0);
});

test("a batch that is refused says where and writes nothing", () => {
  const out = raw.occura_alloc(24);
  const value = () => new DataView(raw.memory.buffer).getBigInt64(out, true);
  const format = put(Buffer.from("cron-vixie"));
  const daily = put(Buffer.from("0 0 * * *"));
  const open = (second, keep) => {
    const row = (text) => [format, text, [0, 0], [0, 0], [0, 0], [0, 0]].flat();
    const cells = Uint32Array.from([...row(daily), ...row(second)]);
    const [address] = put(new Uint8Array(cells.buffer));
    return raw.occura_batch_open(address, 2, keep, out);
  };
  for (const keep of [0, 1]) {
    assert.equal(open(put([0xff]), keep), Status["invalid-utf8"]);
    assert.equal(value(), 1n);
    assert.equal(open([0, 0], keep), Status["bad-buffer"]);
    assert.equal(value(), 1n);
    assert.equal(raw.occura_batch_open(format[0], 2, keep, out), Status["bad-buffer"]);
    assert.equal(raw.occura_batch_open(0, 2 ** 32 - 1, keep, out), Status["bad-buffer"]);

    assert.equal(open(daily, keep), 0);
    const [columns] = put(new Uint8Array(64).fill(7));
    const handle = value();
    // A batch is no schedule, and a schedule no batch.
    assert.equal(raw.occura_next(handle, 0n, 1000, out), Status["closed-handle"]);
    assert.equal(raw.occura_batch_row(handle, 0, out), 0);
    const row = value();
    assert.equal(raw.occura_batch_row(row, 0, out), Status["closed-handle"]);
    assert.equal(raw.occura_batch_next(row, 0, 1, 0n, 0, 1000, 1n << 40n,
      columns, columns + 8, columns + 16, out), Status["closed-handle"]);
    assert.equal(raw.occura_next(row, 0n, 1000, out), 0);
    // The last column is out of its buffer, the range reversed or too long.
    for (const [start, end, unix, status, reason] of [
      [0, 2, columns + 56, Status["bad-buffer"], 0],
      [2, 1, columns + 16, Status.invalid, 5],
      [1, 3, columns + 16, Status.invalid, 5],
    ]) {
      const got = raw.occura_batch_next(
        handle, start, end, 0n, 0, 1000, 1n << 40n, columns, columns + 8, unix, out);
      // The same columns stand for those of spans: the last is out of its
      // buffer, then, or the range does not fit.
      assert.equal(raw.occura_batch_spans(handle, start, end, 0n, 1n, 1, 1000, 1n << 40n,
        columns, columns + 8, columns + 16, columns + 24, columns + 32, columns + 40, unix,
        2, out), status);
      assert.equal(got, status);
      const record = new DataView(raw.memory.buffer, out);
      assert.equal(record.getUint32(8, true), reason);
      assert(new Uint8Array(raw.memory.buffer, columns, 64).every((byte) => byte === 7));
    }
  }
});

test("a range beyond the batch takes no memory", async () => {
  const { exports: wasm } = await WebAssembly.instantiate(module, {});
  const write = (text) => {
    const address = wasm.occura_alloc(text.length);
    new Uint8Array(wasm.memory.buffer).set(Buffer.from(text), address);
    return [address, text.length];
  };
  const out = wasm.occura_alloc(24);
  const cells = wasm.occura_alloc(48);
  const row = [...write("cron-vixie"), ...write("0 0 * * *"), 0, 0, 0, 0, 0, 0, 0, 0];
  new Uint32Array(wasm.memory.buffer, cells, 12).set(row);
  // One buffer stands for every column, as a careless caller could do.
  const n = 2 ** 22;
  const all = wasm.occura_alloc(n * 8);
  const effort = [1000, 1n << 40n];
  for (const keep of [0, 1]) {
    assert.equal(wasm.occura_batch_open(cells, 1, keep, out), 0);
    const batch = new DataView(wasm.memory.buffer).getBigInt64(out, true);
    const size = wasm.memory.buffer.byteLength;
    const next = (end) => [batch, 0, end, 0n, 0, ...effort, all, all, all];
    const due = (end) => [batch, 0, end, 0n, 172_800n, 1, ...effort, all, all, all, all, all, n];
    const invalid = Status.invalid;
    assert.equal(wasm.occura_batch_next(...next(n), out), invalid);
    assert.equal(wasm.occura_batch_earliest(...next(n), all, all, 1, 0, out), invalid);
    assert.equal(wasm.occura_batch_least(...next(n), all, all, all, 1, out), invalid);
    assert.equal(wasm.occura_batch_due(...due(n), out), invalid);
    const spans = (end) =>
      [batch, 0, end, 0n, 172_800n, 1, ...effort, all, all, all, all, all, all, all, n];
    assert.equal(wasm.occura_batch_spans(...spans(n), out), invalid);
    // Nor does room that one row cannot fill.
    assert.equal(wasm.occura_batch_due(...due(1), out), 0);
    assert.equal(wasm.occura_batch_spans(...spans(1), out), 0);
    assert.equal(wasm.occura_batch_earliest(...next(1), all, all, n, 0, out), 0);
    assert.equal(wasm.memory.buffer.byteLength, size);
  }
});

test("the buffer kept between calls is freed when it is replaced", async () => {
  const occura = await Occura.load(module);
  const before = occura.memoryBytes;
  for (let i = 0; i < 300; i++) {
    // The text is over the limit of cron later on, but is written all the same.
    outcome(() => occura.open("cron-vixie", `${" ".repeat(i * 100)}0 0 * * *`).close());
  }
  // Without the free, the buffers add up to 13 MB.
  assert(occura.memoryBytes - before < 2 ** 20);
});

test("closing gives the memory back", async () => {
  // An instance of its own, as others have free memory that hides a leak.
  const occura = await Occura.load(module);
  const text = Array.from({ length: 1000 }, (_, i) => `${i % 60} ${i % 24} * * *`);
  const round = () => {
    const batch = occura.openBatch({ format: "cron-vixie", text, zone: "Europe/Paris" });
    batch.next(0n);
    batch.due(0n, DAY, 1);
    batch.spans(0n, DAY, 1);
    batch.earliest(0n, 5);
    batch.close();
    const schedule = occura.open("cron-vixie", "0 0 * * *", { zone: "Asia/Tokyo", length: "P1D" });
    schedule.overlapping(0n, DAY);
    schedule.endOf(0n);
    schedule.close();
  };
  for (let i = 0; i < 5; i++) round();
  const before = occura.memoryBytes;
  for (let i = 0; i < 200; i++) round();
  assert.equal(occura.memoryBytes, before);
});

test("the message of a batch row", () => {
  using batch = occura.openBatch({ format: "cron-kubernetes", text: ["0 25 * * *", "0 9 * * *"] });
  const { status, reason } = batch.next(0n);
  let message;
  try {
    occura.open("cron-kubernetes", "0 25 * * *");
  } catch (error) {
    message = error.message;
  }
  assert.equal(occura.statusMessage(status[0], reason[0]), message);
  assert.equal(occura.statusMessage(status[1], reason[1]), "ok");
  assert.equal(occura.statusMessage(4000, 0), null);
});
