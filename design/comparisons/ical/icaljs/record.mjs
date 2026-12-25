// What ical.js returns for the inputs of ../inputs, one JSON object for each
// line of standard input and for each way of giving it zones. The arguments are
// the directory that holds node_modules and, for calendar files in place of
// series, "files", "zones" for files whose own zones are recorded too, or
// "vendored" for files of which a line may hold no text: an error is then its
// name, and a row has "first", the place of its first component, in place of its
// UID. "zones-vendored" is both.
import { isUtf8 } from "node:buffer";
import { createRequire } from "node:module";
import { createInterface } from "node:readline";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { createContext, runInContext } from "node:vm";

const root = process.argv[2];
const mode = process.argv[3];
const zoned = mode === "zones" || mode === "zones-vendored";
const vendored = mode === "vendored" || mode === "zones-vendored";
const files = vendored || zoned || mode === "files";
const require = createRequire(join(root, "package.json"));
const version = (name) =>
  JSON.parse(readFileSync(join(root, "node_modules", name, "package.json"), "utf8")).version;
const ICAL = (await import(pathToFileURL(require.resolve("ical.js")))).default;
const zones = require("timezones-ical-library");

// The most occurrences that a line holds, and the most that are asked for.
const MOST = 100;
const STEPS = 5_000_000;
const DAY = 86_400;
// The longest that a series of a vendored file may take, in milliseconds.
const PATIENCE = 20_000;

const ZONES = `timezones-ical-library ${version("timezones-ical-library")}`;

/** A time of the library as UTC, or a date or a reading without a zone. */
function shown(time) {
  if (!time) return null;
  // A value of another type, such as the string of a DTEND;VALUE=TIME, is
  // written as the library returned it.
  if (!(time instanceof ICAL.Time)) return vendored ? "other" : String(time);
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

const failure = (status, error) => ({
  status,
  error: vendored ? String(error?.name) : `${error?.name}: ${error?.message}`,
});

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
      const row = [shown(found.recurrenceId), shown(found.startDate), shown(found.endDate)];
      if (zoned) row.push(offsetOf(found.startDate), offsetOf(found.endDate));
      occurrences.push(row);
    }
    return { status: "answered", occurrences, more };
  } catch (error) {
    return { ...failure("failed", error), occurrences };
  }
}

// The most changes of offset that a range of a zone holds, and the step at
// which the offset is sampled: two changes closer than this that undo each
// other are not seen.
const MOST_CHANGES = 200;
const STEP = 6 * 3600;
const OWN = "file";

// ical.js has no bound on its work: a rule that gives no date is followed for
// ever. In zones mode each walk and each zone gets this long. It is far above
// what an ending one takes, so that the line does not depend on the machine.
const SECONDS = 10;

/** What `run` returns, or `late` if it did not end in the time. */
function bounded(run, milliseconds, late) {
  try {
    return runInContext("run()", createContext({ run }), { timeout: milliseconds });
  } catch (error) {
    if (error?.code !== "ERR_SCRIPT_EXECUTION_TIMEOUT") throw error;
    return late;
  }
}

const late = () => ({ status: "stopped", error: `no answer within ${SECONDS} s` });

/** The offset of a time in a zone, or nothing. */
function offsetOf(time) {
  if (!(time instanceof ICAL.Time) || time.isDate) return null;
  return time.zone === ICAL.Timezone.localTimezone ? null : time.utcOffset();
}

/** The Unix seconds of the reading of a time. */
function reading(time) {
  const date = new Date(0);
  date.setUTCFullYear(time.year, time.month - 1, time.day);
  date.setUTCHours(time.hour, time.minute, time.second, 0);
  return date.getTime() / 1000;
}

/** The offset at an instant: what the library converts it to, less itself. */
function offsetAt(zone, instant) {
  const utc = ICAL.Time.fromJSDate(new Date(instant * 1000), true);
  return reading(utc.convertToZone(zone)) - instant;
}

const utcText = (instant) =>
  `${new Date(instant * 1000).toISOString().slice(0, 19).replaceAll(/[-:]/g, "")}Z`;

/** The offset at the start of each range and every later change in it. */
function offsets(zone, ranges) {
  let more = false;
  const all = ranges.map(([from, to]) => {
    let at = from;
    let offset = offsetAt(zone, at);
    const first = offset;
    const changes = [];
    while (at < to - 1) {
      const next = Math.min(at + STEP, to - 1);
      if (offsetAt(zone, next) === offset) {
        at = next;
        continue;
      }
      // The first second after `at` with another offset.
      let low = at;
      let high = next;
      while (high - low > 1) {
        const middle = Math.floor((low + high) / 2);
        if (offsetAt(zone, middle) === offset) low = middle;
        else high = middle;
      }
      at = high;
      offset = offsetAt(zone, high);
      if (changes.length === MOST_CHANGES) {
        more = true;
        break;
      }
      changes.push([utcText(high), offset]);
    }
    return [first, changes];
  });
  return { offsets: all, more };
}

/** Every TZID that a component names or defines, in the order of the file. */
function tzids(component, found) {
  for (const property of component.getAllProperties()) {
    if (property.name === "tzid") found.add(String(property.getFirstValue()));
    const parameter = property.getParameter("tzid");
    if (parameter !== undefined) found.add(String(parameter));
  }
  for (const child of component.getAllSubcomponents()) tzids(child, found);
}

/** The zone that the library gives each TZID of an object. */
function zonesOf(calendar, object, ranges) {
  const found = new Set();
  tzids(calendar, found);
  return [...found].map((tzid) => {
    const answered = () => {
      try {
        // What the library does for a date: the definition in the object, else
        // the registered zone of the name.
        const zone = calendar.getTimeZoneByID(tzid) ?? ICAL.TimezoneService.get(tzid);
        if (!zone) return { status: "answered", offsets: null };
        return { status: "answered", ...offsets(zone, ranges) };
      } catch (error) {
        return failure("failed", error);
      }
    };
    return { object, tzid, ...bounded(answered, SECONDS * 1000, late()) };
  });
}

/** Registers each definition of the file under its name, the first of a name. */
function registerOwn(text) {
  try {
    const parsed = ICAL.parse(text);
    const objects = typeof parsed[0] === "string" ? [parsed] : parsed;
    for (const jcal of objects) {
      for (const zone of new ICAL.Component(jcal).getAllSubcomponents("vtimezone")) {
        const tzid = zone.getFirstPropertyValue("tzid");
        if (tzid === null || ICAL.TimezoneService.has(tzid)) continue;
        ICAL.TimezoneService.register(new ICAL.Timezone(zone), tzid);
      }
    }
  } catch (error) {
    return failure("failed", error);
  }
}

/** walk, ended after a time: a call of the library may never return. */
function limited(from, to, master, exceptions) {
  const run = () => walk(from, to, master, exceptions);
  if (zoned) return bounded(run, SECONDS * 1000, { ...late(), occurrences: [] });
  if (!vendored) return run();
  const reason = `the recorder stopped after ${PATIENCE / 1000} seconds`;
  return bounded(run, PATIENCE, { status: "stopped", error: reason, occurrences: [] });
}

/** One row of a file, for the events of one UID. */
function rows(from, to, object, name, events) {
  try {
    const masters = events.filter((event) => !event.hasProperty("recurrence-id"));
    const exceptions = events.filter((event) => event.hasProperty("recurrence-id"));
    if (!masters.length) return [{ object, ...name, ...noMaster() }];
    return masters.map((master) => ({ object, ...name, ...limited(from, to, master, exceptions) }));
  } catch (error) {
    return [{ object, ...name, ...failure("failed", error), occurrences: [] }];
  }
}

/** The answer for a calendar file: every object, and in each every UID. */
function file(from, to, text, ranges) {
  let objects;
  try {
    const parsed = ICAL.parse(text);
    objects = typeof parsed[0] === "string" ? [parsed] : parsed;
  } catch (error) {
    return failure("refused", error);
  }
  try {
    const found = [];
    const used = [];
    objects.forEach((jcal, object) => {
      const calendar = new ICAL.Component(jcal);
      const components = calendar.getAllSubcomponents();
      const events = new Map();
      const series = components.filter((c) => ["vevent", "vtodo", "vjournal"].includes(c.name));
      const name = (uid, component) =>
        vendored ? { first: series.indexOf(component) } : { uid };
      for (const component of series) {
        const uid = component.getFirstPropertyValue("uid");
        if (component.name !== "vevent") {
          const error = "ICAL.Event is the class for a VEVENT";
          const row = { object, ...name(uid, component), type: component.name };
          found.push({ ...row, status: "inexpressible", error });
          continue;
        }
        // A component without a UID is a series of its own.
        const key = uid ?? component;
        if (!events.has(key)) events.set(key, []);
        events.get(key).push(component);
      }
      for (const [key, all] of events) {
        const uid = typeof key === "string" ? key : null;
        found.push(...rows(from, to, object, name(uid, all[0]), all));
      }
      if (zoned) used.push(...zonesOf(calendar, object, ranges));
    });
    return { status: "read", rows: found, ...(zoned && { zones: used }) };
  } catch (error) {
    return failure("failed", error);
  }
}

for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const [head, window, calendar, spans] = line.split("\t");
  const ranges = spans?.split(",").filter(Boolean).map((span) => span.split(":").map(Number));
  const [from, to] = window.split(" ").map(Number);
  // For a file the third column is its path. ical.js takes a string, so the
  // bytes are decoded here, a byte order mark kept.
  const octets = files ? readFileSync(calendar) : null;
  const text = files ? octets.toString("utf8") : calendar.replaceAll("\\n", "\r\n");
  for (const zoneData of zoned ? ["none", OWN, ZONES] : ["none", ZONES]) {
    ICAL.TimezoneService.reset();
    let result;
    if (calendar === "-") {
      result = { status: "inexpressible", error: "an attached length is no part of a calendar" };
    } else {
      const unregistered = zoneData === OWN ? registerOwn(text) : undefined;
      if (zoneData === ZONES) register(text);
      result = files ? file(from, to, text, ranges) : answer(from, to, text);
      if (unregistered) result = { unregistered: unregistered.error, ...result };
      if (files && text.startsWith("\uFEFF")) result = { kept_bom: true, ...result };
      if (files && !isUtf8(octets)) result = { replaced_bytes: true, ...result };
    }
    const members = JSON.stringify(result).slice(1, -1);
    process.stdout.write(
      `{"library":"ical.js ${version("ical.js")}","zone_data":"${zoneData}",${head},${members}}\n`,
    );
  }
}
