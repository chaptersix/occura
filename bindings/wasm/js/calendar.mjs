// Runs every test of test.mjs on occura_calendar.wasm, and then those of the
// calls for calendar files: mise run wasm.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  Calendar, CalendarError, Occura, OccuraCalendar, OccuraError, Status,
} from "../target/js/calendar.js";

const { file, module, occura, outcome, failsWith, runCalls } = await import("./test.mjs?calendar");

/** A calendar object with these lines. */
const object = (...lines) =>
  ["BEGIN:VCALENDAR", "VERSION:2.0", ...lines, "END:VCALENDAR", ""].join("\r\n");
const event = (uid, ...lines) => ["BEGIN:VEVENT", `UID:${uid}`, ...lines, "END:VEVENT"];
/** Octets from strings and lists of octets. */
const octets = (...parts) =>
  Buffer.concat(parts.map((part) => typeof part === "string" ? Buffer.from(part) : Uint8Array.from(part)));
/** 2024-06-03T09:00:00Z. */
const NINE = 1_717_405_200n;
const AT_NINE = "DTSTART:20240603T090000Z";
/** The error of a call that has to throw one. */
function thrown(call) {
  try {
    call();
  } catch (error) {
    return error;
  }
  throw new Error("nothing was thrown");
}

/** The file of a case: its text, or octets as hexadecimal digits. */
function source({ text, octets: digits }) {
  assert.notEqual(text === undefined, digits === undefined, "either text or octets");
  if (digits === undefined) return text;
  const bytes = new Uint8Array(Buffer.from(digits, "hex"));
  assert.equal(bytes.length * 2, digits.length, "not hexadecimal digits");
  return bytes;
}

test("every one of the calendars of host/conformance.json", () => {
  assert(file.calendars?.length > 0, "the file has no calendars");
  for (const { name, open, expect, calls } of file.calendars) {
    const text = source(open);
    const options = { zone: open.zone, policy: open.policy, zones: open.zones };
    if (expect.status !== 0) {
      const error = thrown(() => occura.openCalendar(text, options));
      assert(error instanceof CalendarError, `${name}: ${error}`);
      const { status, line } = error;
      const reason = expect.reason ?? error.reason;
      assert.deepEqual({ status, reason, line }, { reason, ...expect }, name);
      continue;
    }
    const calendar = occura.openCalendar(text, options);
    const rows = Array.from({ length: calendar.length }, (_, i) => {
      const { status, reason } = outcome(() => calendar.row(i).close());
      return {
        status, ...(expect.rows[i]?.reason === undefined ? {} : { reason }),
        type: calendar.kind(i), uid: calendar.uid(i), method: calendar.method(i),
        line: calendar.line(i), fault_line: calendar.faultLine(i),
      };
    });
    assert.deepEqual(rows, expect.rows, name);
    runCalls(calendar, calls, name);
    calendar.close();
  }
});

test("the octets of a file and its text give the same rows", () => {
  const text = object(...event("é😀", AT_NINE));
  for (const input of [text, new TextEncoder().encode(text), Buffer.from(text)]) {
    const calendar = occura.openCalendar(input);
    assert.deepEqual([calendar.length, calendar.uid(0)], [1, "é😀"]);
    assert.equal(calendar.row(0).next(0n), NINE);
    calendar.close();
  }
  // A view of a part of its buffer.
  const padded = octets("xx", text, "xx");
  const part = new Uint8Array(padded.buffer, padded.byteOffset + 2, padded.length - 4);
  assert.equal(occura.openCalendar(part).uid(0), "é😀");
  for (const wrong of [null, undefined, 1, [66], padded.buffer.slice(0)]) {
    assert.throws(() => occura.openCalendar(wrong), TypeError);
  }
});

test("a fold inside a character is not a fault", () => {
  // é is C3 A9, with CRLF and a space between the two.
  const [before, after] = object(...event("|", AT_NINE)).split("|");
  const calendar = occura.openCalendar(octets(before, [0xc3, 13, 10, 32, 0xa9], after));
  assert.equal(calendar.uid(0), "é");
  assert.equal(calendar.faultLine(0), null);
  calendar.close();
});

test("a leading U+FEFF stays in a UID", () => {
  const calendar = occura.openCalendar(object(...event("\ufeffa", AT_NINE)));
  assert.equal(calendar.uid(0), "\ufeffa");
  calendar.close();
});

test("octets that are not UTF-8 fail their event or the file", () => {
  // Lines 1 and 2 are of the object, 3 to 6 of the first event and 7 to 10 of the second.
  const text = object(...event("|", AT_NINE), ...event("good", AT_NINE));
  const [before, after] = text.split("|");
  const calendar = occura.openCalendar(octets(before, [0xff], after));
  assert.equal(calendar.length, 2);
  assert.deepEqual([calendar.uid(0), calendar.faultLine(0)], [null, 4]);
  failsWith("invalid", () => calendar.row(0));
  assert.deepEqual([calendar.uid(1), calendar.line(1), calendar.faultLine(1)], ["good", 7, null]);
  assert.deepEqual(Array.from(calendar.next(0n).unix), [0n, NINE]);
  calendar.close();
  // METHOD belongs to the object, so the whole file fails.
  const [start, end] = object("METHOD:|", ...event("a", AT_NINE)).split("|");
  const error = thrown(() => occura.openCalendar(octets(start, [0xc3], end)));
  assert(error instanceof CalendarError);
  assert.deepEqual([error.status, error.line], [Status.invalid, 3]);
});

test("a file that is cut short gives no rows, wherever the cut is", () => {
  const text = object(...event("a", AT_NINE, "RRULE:FREQ=DAILY"));
  const whole = text.length - 2;
  for (let end = 0; end < whole; end++) {
    const error = thrown(() => occura.openCalendar(text.slice(0, end)));
    assert(error instanceof CalendarError, `${end}: ${error}`);
    assert.equal(typeof error.line, "number", String(end));
  }
  // The last line needs no CRLF.
  occura.openCalendar(text.slice(0, whole)).close();
});

test("a calendar error says why and where", () => {
  const error = thrown(() => occura.openCalendar(""));
  assert(error instanceof OccuraError);
  assert.equal(error.name, "OccuraError");
  assert.deepEqual([error.status, error.reason, error.line], [Status.invalid, 249, 1]);
  assert.equal(
    error.message,
    "line 1: invalid: BEGIN and END do not nest, or a line outside every calendar",
  );
  const zone = thrown(() => occura.openCalendar(object(), { zone: "Mars/Olympus" }));
  assert.deepEqual([zone.line, zone.message], [null, "missing-zone"]);
});

test("where the zone of a TZID comes from", () => {
  // 12:00 in New York is 16:00Z, and 11:00Z at the +0100 of the file.
  const file = (name, offset = "+0100") => object(
    "BEGIN:VTIMEZONE", `TZID:${name}`, "BEGIN:STANDARD", "DTSTART:20240101T000000",
    "TZOFFSETFROM:+0100", `TZOFFSETTO:${offset}`, "END:STANDARD", "END:VTIMEZONE",
    ...event("a", `DTSTART;TZID=${name}:20240603T120000`),
  );
  const newYork = NINE + 7n * 3600n, own = NINE + 2n * 3600n;
  const next = (name, zones) => {
    const calendar = occura.openCalendar(file(name), { zones });
    const { status, unix } = calendar.next(0n);
    calendar.close();
    return status[0] === 0 ? unix[0] : status[0];
  };
  for (const [zones, known, unknown] of [
    [undefined, newYork, Status["missing-zone"]], [null, newYork, Status["missing-zone"]],
    ["bundled", newYork, Status["missing-zone"]], ["unknown", newYork, own], ["file", own, own],
  ]) {
    assert.deepEqual([next("America/New_York", zones), next("Depot", zones)], [known, unknown]);
  }
  // TZOFFSETTO is line 8 and the event begins in line 11.
  const faulty = occura.openCalendar(file("Depot", "+01"), { zones: "file" });
  assert.deepEqual([faulty.faultLine(0), faulty.line(0)], [8, 11]);
  assert.deepEqual(outcome(() => faulty.row(0)), { status: Status.invalid, reason: 256 });
  faulty.close();
  const error = thrown(() => occura.openCalendar(object(), { zones: "always" }));
  assert.deepEqual([error.status, error.reason, error.line], [Status.unsupported, 8, null]);
});

test("a row past the end is a status, and a closed calendar too", () => {
  const calendar = occura.openCalendar(object(...event("a", AT_NINE)));
  const row = calendar.row(0);
  const parts = ["kind", "uid", "method", "line", "faultLine"];
  for (const part of parts) {
    for (const at of [1, 2 ** 32 - 1]) {
      assert.deepEqual(outcome(() => calendar[part](at)), { status: Status.invalid, reason: 5 });
    }
    for (const at of [-1, 0.5, 2 ** 32, NaN]) {
      assert.throws(() => calendar[part](at), RangeError);
    }
  }
  calendar.close();
  calendar.close();
  for (const part of parts) failsWith("closed-handle", () => calendar[part](0));
  failsWith("closed-handle", () => calendar.next(0n));
  // A row keeps what it needs.
  assert.equal(row.next(0n), NINE);
  failsWith("unsupported", () => row.endOf(NINE));
  failsWith("unsupported", () => row.previous(NINE));
  row.close();
  // The handle of another batch is not of a calendar.
  const batch = occura.openBatch({ format: "cron-vixie", text: ["0 0 * * *"] });
  const other = new Calendar(batch.core, batch.handle, 1);
  for (const part of parts) failsWith("closed-handle", () => other[part](0));
  batch.close();
});

test("text longer than the room kept between calls", () => {
  const long = "ü".repeat(200_000);
  const calendar = occura.openCalendar(object(`METHOD:${long}`, ...event(long, AT_NINE)));
  assert.equal(calendar.uid(0), long);
  assert.equal(calendar.method(0), long);
  assert.equal(calendar.kind(0), "VEVENT");
  calendar.close();
});

test("memory can grow while a calendar opens", async () => {
  // Instances of their own, whose memory is still small.
  const text = object(...Array.from({ length: 20_000 }, (_, i) =>
    event(`${i}`, AT_NINE, "RRULE:FREQ=DAILY")).flat());
  for (const input of [text, Buffer.from(text)]) {
    const small = await OccuraCalendar.load(module);
    const before = small.memoryBytes;
    const calendar = small.openCalendar(input, { zone: "Europe/Paris", policy: "reject" });
    assert(small.memoryBytes > before + 2 * text.length);
    assert.equal(calendar.length, 20_000);
    assert.equal(calendar.uid(19_999), "19999");
    assert(calendar.next(0n).unix.every((unix) => unix === NINE));
    calendar.close();
  }
  // The error is read from the record after the memory grew.
  const small = await OccuraCalendar.load(module);
  const broken = `${text}BEGIN:VEVENT\r\n`;
  const error = thrown(() => small.openCalendar(broken));
  assert.deepEqual([error.status, error.line], [Status.invalid, broken.split("\n").length - 1]);
});

test("closing a calendar gives the memory back", async () => {
  const occura = await OccuraCalendar.load(module);
  const good = object(...Array.from({ length: 500 }, (_, i) =>
    event(`${i}`, AT_NINE, "RRULE:FREQ=DAILY")).flat());
  const round = () => {
    const calendar = occura.openCalendar(good);
    calendar.spans(NINE, NINE + 86_400n, 2);
    calendar.uid(499);
    const row = calendar.row(0);
    calendar.close();
    row.next(0n);
    row.close();
    thrown(() => occura.openCalendar(good.slice(0, -20)));
    thrown(() => occura.openCalendar(good, { zone: "Mars/Olympus" }));
  };
  for (let i = 0; i < 5; i++) round();
  const before = occura.memoryBytes;
  for (let i = 0; i < 100; i++) round();
  assert.equal(occura.memoryBytes, before);
});

test("wrong arguments of the exports are statuses", async () => {
  const { exports: raw } = await WebAssembly.instantiate(module, {});
  const out = raw.occura_alloc(24);
  const record = () => {
    const view = new DataView(raw.memory.buffer, out, 24);
    return { value: view.getBigInt64(0, true), reason: view.getUint32(8, true), count: view.getUint32(12, true) };
  };
  const put = (bytes) => {
    const at = raw.occura_alloc(bytes.length);
    new Uint8Array(raw.memory.buffer).set(bytes, at);
    return [at, bytes.length];
  };
  const text = put(octets(object(...event("abc", AT_NINE))));
  const bad = put([0xff]);
  const none = [0, 0];
  const open = (text, zone, policy, zones = none) =>
    raw.occura_calendar_open(...text, ...zone, ...policy, ...zones, out);
  assert.equal(raw.occura_calendar_open(...text, ...none, ...none, ...none, 0), Status["bad-buffer"]);
  assert.equal(open(none, none, none), Status["bad-buffer"]);
  assert.equal(open([text[0], text[1] + 1], none, none), Status["bad-buffer"]);
  assert.equal(open([text[0], 2 ** 32 - 1], none, none), Status["bad-buffer"]);
  assert.equal(open(text, [0, 1], none), Status["bad-buffer"]);
  assert.equal(open(text, bad, none), Status["invalid-utf8"]);
  assert.equal(open(text, none, bad), Status["invalid-utf8"]);
  assert.equal(open(text, none, none, bad), Status["invalid-utf8"]);
  assert.equal(open(text, none, none, [0, 1]), Status["bad-buffer"]);
  assert.deepEqual(record(), { value: 0n, reason: 0, count: 0 });
  // Text of no octets is a file without an object, whose fault is on line 1.
  assert.equal(open([text[0], 0], none, none), Status.invalid);
  assert.deepEqual(record(), { value: 1n, reason: 249, count: 0 });
  // The text itself is not checked here.
  assert.equal(open(bad, none, none), Status.invalid);

  assert.equal(open(text, none, none), 0);
  const { value: handle, count } = record();
  assert.equal(count, 1);
  const room = raw.occura_alloc(8);
  for (const name of ["kind", "uid", "method"]) {
    const call = raw[`occura_calendar_${name}`];
    assert.equal(call(handle, 0, room, 9, out), Status["bad-buffer"]);
    assert.equal(call(handle, 0, room, 8, 0), Status["bad-buffer"]);
    assert.equal(call(handle, 1, room, 8, out), Status.invalid);
    assert.equal(call(handle + 1n, 0, room, 8, out), Status["closed-handle"]);
  }
  assert.equal(raw.occura_calendar_uid(handle, 0, room, 2, out), Status["buffer-too-small"]);
  assert.equal(record().count, 3);
  assert.equal(raw.occura_calendar_uid(handle, 0, room, 3, out), 0);
  assert.deepEqual(record(), { value: 1n, reason: 0, count: 3 });
  assert.equal(Buffer.from(raw.memory.buffer, room, 3).toString(), "abc");
  assert.equal(raw.occura_calendar_method(handle, 0, room, 8, out), 0);
  assert.deepEqual(record(), { value: 0n, reason: 0, count: 0 });
  for (const name of ["line", "fault_line"]) {
    const call = raw[`occura_calendar_${name}`];
    assert.equal(call(handle, 1, out), Status.invalid);
    assert.equal(call(handle + 1n, 0, out), Status["closed-handle"]);
    assert.equal(call(handle, 0, 0), Status["bad-buffer"]);
  }
  assert.equal(raw.occura_close(handle), 0);
  assert.equal(raw.occura_calendar_line(handle, 0, out), Status["closed-handle"]);
});

test("the module has every export of the small one, which cannot open a calendar", async () => {
  const path = "../target/wasm32-unknown-unknown/release/occura_wasm.wasm";
  const small = await WebAssembly.compile(readFileSync(new URL(path, import.meta.url)));
  const names = (of) => WebAssembly.Module.exports(of).map(({ name }) => name);
  const own = names(module).filter((name) => !names(small).includes(name));
  assert.equal(names(module).length, names(small).length + own.length);
  assert.deepEqual(own.sort(), [
    "occura_calendar_fault_line", "occura_calendar_kind", "occura_calendar_line",
    "occura_calendar_method", "occura_calendar_open", "occura_calendar_uid",
    "occura_calendar_zone_versions", "occura_unmatched",
  ]);
  await assert.rejects(OccuraCalendar.load(small), {
    name: "TypeError",
    message: "this module cannot open calendar files: load occura_calendar.wasm",
  });
  // The wrapper of the small module can load either.
  const { icalendar, ...rest } = (await Occura.load(module)).versions();
  assert.equal(icalendar, "icalendar-v1");
  assert.deepEqual(rest, (await Occura.load(small)).versions());
});

test("the zones of a row and its unmatched instances", () => {
  const file = [
    "BEGIN:VCALENDAR", "VERSION:2.0",
    "BEGIN:VEVENT", "UID:a", "DTSTART;TZID=America/New_York:20240603T120000",
    "RRULE:FREQ=DAILY;COUNT=3", "END:VEVENT",
    "BEGIN:VEVENT", "UID:a", "RECURRENCE-ID;TZID=America/New_York:20240610T120000",
    "DTSTART;TZID=America/New_York:20240610T150000", "END:VEVENT",
    "BEGIN:VEVENT", "UID:wrong", "DTSTART:20240631T090000Z", "END:VEVENT",
    "END:VCALENDAR", "",
  ].join("\r\n");
  using calendar = occura.openCalendar(file);
  const { tzdb } = occura.versions();
  assert.deepEqual(calendar.zoneVersions(0), [{ name: "America/New_York", version: tzdb }]);
  assert.equal(calendar.zoneVersions(1), null);
  failsWith("invalid", () => calendar.zoneVersions(2));
  assert.deepEqual(calendar.unmatched(0), BigInt64Array.of(1_718_035_200n));
  failsWith("invalid", () => calendar.unmatched(1));
});
