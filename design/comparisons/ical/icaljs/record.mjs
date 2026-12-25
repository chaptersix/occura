// What ical.js returns for the inputs of ../inputs, one JSON object for each
// line of standard input and for each way of giving it zones. The argument is
// the directory that holds node_modules.
import { createRequire } from "node:module";
import { createInterface } from "node:readline";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const root = process.argv[2];
const require = createRequire(join(root, "package.json"));
const version = (name) =>
  JSON.parse(readFileSync(join(root, "node_modules", name, "package.json"), "utf8")).version;
const ICAL = (await import(pathToFileURL(require.resolve("ical.js")))).default;
const zones = require("timezones-ical-library");

// The most occurrences that a line holds, and the most that are asked for.
const MOST = 100;
const STEPS = 100_000;
const DAY = 86_400;

const ZONES = `timezones-ical-library ${version("timezones-ical-library")}`;

/** A time of the library as UTC, or a date or a reading without a zone. */
function shown(time) {
  if (!time) return null;
  const floating = time.zone === ICAL.Timezone.localTimezone;
  const utc = time.isDate || floating ? time : time.convertToZone(ICAL.Timezone.utcTimezone);
  const two = (n) => String(n).padStart(2, "0");
  const date = `${String(utc.year).padStart(4, "0")}${two(utc.month)}${two(utc.day)}`;
  if (time.isDate) return date;
  const clock = `${two(utc.hour)}${two(utc.minute)}${two(utc.second)}`;
  return `${date}T${clock}${floating ? "" : "Z"}`;
}

/** ical.js takes zones from its caller alone. */
function register(text) {
  for (const [, name] of text.matchAll(/;TZID=([^:;]+)[:;]/g)) {
    const block = zones.tzlib_get_ical_block(name)[0];
    if (!block) continue;
    const wrapped = `BEGIN:VCALENDAR\r\n${block.replace(/\r?\n/g, "\r\n")}\r\nEND:VCALENDAR`;
    const zone = new ICAL.Component(ICAL.parse(wrapped)).getFirstSubcomponent("vtimezone");
    ICAL.TimezoneService.register(new ICAL.Timezone(zone), name);
  }
}

const failure = (status, error) => ({ status, error: `${error?.name}: ${error?.message}` });

function answer(from, to, text) {
  let events;
  try {
    const calendar = new ICAL.Component(ICAL.parse(text));
    events = calendar.getAllSubcomponents("vevent");
  } catch (error) {
    return failure("refused", error);
  }
  // Kept outside the try: an error leaves those found before it in the line.
  const occurrences = [];
  try {
    const master = events.find((event) => !event.hasProperty("recurrence-id"));
    if (!master) {
      return {
        status: "inexpressible",
        error: "ICAL.Event expands a series from a component without RECURRENCE-ID",
      };
    }
    const exceptions = events.filter((event) => event.hasProperty("recurrence-id"));
    const series = new ICAL.Event(master, { exceptions });
    // The iterator goes over the master. It is followed to 40 days after the
    // window and after the latest key, so that every override is reached.
    const keys = exceptions.map((e) => new ICAL.Event(e).recurrenceId.toUnixTime());
    const stop = keys.reduce((a, b) => Math.max(a, b), to) + 40 * DAY;
    const iterator = series.iterator();
    let more = false;
    let steps = 0;
    for (let next; (next = iterator.next()); ) {
      if (next.toUnixTime() > stop) break;
      if (++steps > STEPS) throw new Error(`more than ${STEPS} occurrences`);
      const found = series.getOccurrenceDetails(next);
      const start = found.startDate?.toUnixTime();
      const end = found.endDate?.toUnixTime();
      // ical.js has no query for a window. This is the one choice of the
      // recorder: the occurrences that overlap the window are kept, and one
      // without a start or an end if its key lies in the window.
      const kept =
        start === undefined || end === undefined
          ? next.toUnixTime() >= from && next.toUnixTime() < to
          : start < to && (end > from || (end === start && start >= from));
      if (!kept) continue;
      if (occurrences.length === MOST) {
        more = true;
        break;
      }
      occurrences.push([shown(found.recurrenceId), shown(found.startDate), shown(found.endDate)]);
    }
    return { status: "answered", occurrences, more };
  } catch (error) {
    return { ...failure("failed", error), occurrences };
  }
}

for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const [head, window, calendar] = line.split("\t");
  const [from, to] = window.split(" ").map(Number);
  const text = calendar.replaceAll("\\n", "\r\n");
  for (const zoneData of ["none", ZONES]) {
    ICAL.TimezoneService.reset();
    let result;
    if (calendar === "-") {
      result = { status: "inexpressible", error: "an attached length is no part of a calendar" };
    } else {
      if (zoneData !== "none") register(text);
      result = answer(from, to, text);
    }
    const members = JSON.stringify(result).slice(1, -1);
    process.stdout.write(
      `{"library":"ical.js ${version("ical.js")}","zone_data":"${zoneData}",${head},${members}}\n`,
    );
  }
}
