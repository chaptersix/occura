// What ical.js returns for the inputs of ../inputs, one JSON object for each
// line of standard input and for each way of giving it zones. The arguments are
// the directory that holds node_modules and, for calendar files in place of
// series, "files".
import { isUtf8 } from "node:buffer";
import { createRequire } from "node:module";
import { createInterface } from "node:readline";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const root = process.argv[2];
const files = process.argv[3] === "files";
const require = createRequire(join(root, "package.json"));
const version = (name) =>
  JSON.parse(readFileSync(join(root, "node_modules", name, "package.json"), "utf8")).version;
const ICAL = (await import(pathToFileURL(require.resolve("ical.js")))).default;
const zones = require("timezones-ical-library");

// The most occurrences that a line holds, and the most that are asked for.
const MOST = 100;
const STEPS = 5_000_000;
const DAY = 86_400;

const ZONES = `timezones-ical-library ${version("timezones-ical-library")}`;

/** A time of the library as UTC, or a date or a reading without a zone. */
function shown(time) {
  if (!time) return null;
  // A value of another type, such as the string of a DTEND;VALUE=TIME, is
  // written as the library returned it.
  if (!(time instanceof ICAL.Time)) return String(time);
  const floating = time.zone === ICAL.Timezone.localTimezone;
  const utc = time.isDate || floating ? time : time.convertToZone(ICAL.Timezone.utcTimezone);
  const two = (n) => String(n).padStart(2, "0");
  const date = `${String(utc.year).padStart(4, "0")}${two(utc.month)}${two(utc.day)}`;
  if (time.isDate) return date;
  const clock = `${two(utc.hour)}${two(utc.minute)}${two(utc.second)}`;
  return `${date}T${clock}${floating ? "" : "Z"}`;
}

/** The instant of a time, or nothing for a value of another type. */
const unix = (time) => (time instanceof ICAL.Time ? time.toUnixTime() : undefined);

/** ical.js takes zones from its caller alone. */
function register(text) {
  const unfolded = text.replace(/\r?\n[ \t]/g, "");
  for (const [, quoted, plain] of unfolded.matchAll(/;TZID=(?:"([^"]*)"|([^:;\r\n]+))[:;]/gi)) {
    const name = quoted ?? plain;
    let block;
    try {
      block = zones.tzlib_get_ical_block(name)[0];
    } catch {
      continue; // The package has no such name.
    }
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
  const master = events.find((event) => !event.hasProperty("recurrence-id"));
  if (!master) return noMaster();
  const exceptions = events.filter((event) => event.hasProperty("recurrence-id"));
  return walk(from, to, master, exceptions);
}

const noMaster = () => ({
  status: "inexpressible",
  error: "ICAL.Event expands a series from a component without RECURRENCE-ID",
});

/** The occurrences of a master with its exceptions that overlap the window. */
function walk(from, to, master, exceptions) {
  // Kept outside the try: an error leaves those found before it in the line.
  const occurrences = [];
  try {
    const series = new ICAL.Event(master, { exceptions });
    // The iterator goes over the master. It is followed to 40 days after the
    // window and after the latest key, so that every override is reached.
    const keys = exceptions.map((e) => new ICAL.Event(e).recurrenceId.toUnixTime());
    const stop = keys.reduce((a, b) => Math.max(a, b), to) + 40 * DAY;
    const iterator = series.iterator();
    let more = false;
    let steps = 0;
    for (let next; (next = iterator.next()); ) {
      // For an RDATE of a period the iterator returns an ICAL.Period, which has
      // no time of its own. It is handed back to the library like any other.
      if (next instanceof ICAL.Time && next.toUnixTime() > stop) break;
      if (++steps > STEPS) {
        const error = `the recorder stopped after ${STEPS} instances`;
        return { status: "stopped", error, occurrences };
      }
      const found = series.getOccurrenceDetails(next);
      const start = unix(found.startDate);
      const end = unix(found.endDate);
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

/** One row of a file, for the events of one UID. */
function rows(from, to, object, uid, events) {
  try {
    const masters = events.filter((event) => !event.hasProperty("recurrence-id"));
    const exceptions = events.filter((event) => event.hasProperty("recurrence-id"));
    if (!masters.length) return [{ object, uid, ...noMaster() }];
    return masters.map((master) => ({ object, uid, ...walk(from, to, master, exceptions) }));
  } catch (error) {
    return [{ object, uid, ...failure("failed", error), occurrences: [] }];
  }
}

/** The answer for a calendar file: every object, and in each every UID. */
function file(from, to, text) {
  let objects;
  try {
    const parsed = ICAL.parse(text);
    objects = typeof parsed[0] === "string" ? [parsed] : parsed;
  } catch (error) {
    return failure("refused", error);
  }
  try {
    const found = [];
    objects.forEach((jcal, object) => {
      const components = new ICAL.Component(jcal).getAllSubcomponents();
      const events = new Map();
      for (const component of components) {
        if (!["vevent", "vtodo", "vjournal"].includes(component.name)) continue;
        const uid = component.getFirstPropertyValue("uid");
        if (component.name !== "vevent") {
          const error = "ICAL.Event is the class for a VEVENT";
          found.push({ object, uid, type: component.name, status: "inexpressible", error });
          continue;
        }
        // A component without a UID is a series of its own.
        const key = uid ?? component;
        if (!events.has(key)) events.set(key, []);
        events.get(key).push(component);
      }
      for (const [key, all] of events) {
        const uid = typeof key === "string" ? key : null;
        found.push(...rows(from, to, object, uid, all));
      }
    });
    return { status: "read", rows: found };
  } catch (error) {
    return failure("failed", error);
  }
}

for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const [head, window, calendar] = line.split("\t");
  const [from, to] = window.split(" ").map(Number);
  // For a file the third column is its path. ical.js takes a string, so the
  // bytes are decoded here, a byte order mark kept.
  const octets = files ? readFileSync(calendar) : null;
  const text = files ? octets.toString("utf8") : calendar.replaceAll("\\n", "\r\n");
  for (const zoneData of ["none", ZONES]) {
    ICAL.TimezoneService.reset();
    let result;
    if (calendar === "-") {
      result = { status: "inexpressible", error: "an attached length is no part of a calendar" };
    } else {
      if (zoneData !== "none") register(text);
      result = files ? file(from, to, text) : answer(from, to, text);
      if (files && text.startsWith("\uFEFF")) result = { kept_bom: true, ...result };
      if (files && !isUtf8(octets)) result = { replaced_bytes: true, ...result };
    }
    const members = JSON.stringify(result).slice(1, -1);
    process.stdout.write(
      `{"library":"ical.js ${version("ical.js")}","zone_data":"${zoneData}",${head},${members}}\n`,
    );
  }
}
