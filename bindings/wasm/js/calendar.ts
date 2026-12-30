// Calendar files, for the module occura_calendar.wasm. docs/wasm.md describes
// it. A page that needs only rules does not load this file.
import { Batch, DEFAULT_EFFORT, Occura, OccuraError, Status } from "./occura.js";

export * from "./occura.js";

/** A calendar file that did not open. */
export class CalendarError extends OccuraError {
  /** The line of the fault, from 1, or null if the fault is not in the file. */
  readonly line: number | null;
  constructor(status: number, reason: number, message: string, line: number | null) {
    super(status, reason, line === null ? message : `line ${line}: ${message}`);
    this.line = line;
  }
}

export interface CalendarOptions {
  /** The zone of times without a TZID and of dates. It can be given for any file. */
  zone?: string | null | undefined;
  /** For every row. `pre-transition` by default. */
  policy?: string | null | undefined;
  /**
   * Where the zone of a TZID comes from: `bundled`, the default, `unknown` for the
   * file's own definition of a name that is not bundled, or `file` for the file's own
   * definition of every name that has one.
   */
  zones?: string | null | undefined;
}

type Address = number;
type RowText = (
  handle: bigint, row: number, text: Address, room: number, out: Address,
) => number;
type RowLine = (handle: bigint, row: number, out: Address) => number;

interface CalendarExports {
  occura_calendar_open(
    text: Address, textLen: number, zone: Address, zoneLen: number,
    policy: Address, policyLen: number, zones: Address, zonesLen: number, out: Address,
  ): number;
  occura_calendar_kind: RowText;
  occura_calendar_uid: RowText;
  occura_calendar_method: RowText;
  occura_calendar_line: RowLine;
  occura_calendar_fault_line: RowLine;
  occura_calendar_zone_versions: RowText;
  occura_unmatched(
    handle: bigint, effort: number, items: Address, room: number, out: Address,
  ): number;
}

/** A time zone that a row used. */
export interface ZoneVersion {
  name: string;
  version: string;
}

/** The module occura_calendar.wasm, which also has every call of {@link Occura}. */
export class OccuraCalendar extends Occura {
  /** Start the module from the bytes of occura_calendar.wasm, or from it compiled. */
  static override async load(
    source: BufferSource | WebAssembly.Module,
  ): Promise<OccuraCalendar> {
    const core = await Occura.start(source);
    if (!("occura_calendar_open" in core.wasm)) {
      throw new TypeError("this module cannot open calendar files: load occura_calendar.wasm");
    }
    return new OccuraCalendar(core);
  }

  /**
   * Open the events of a calendar file, one per row. Pass the bytes of a file
   * as they are. A string is encoded as UTF-8. A fault of the file throws a
   * {@link CalendarError}. A fault of one event is the status of its row.
   */
  openCalendar(text: string | Uint8Array, options: CalendarOptions = {}): Calendar {
    const { core } = this;
    const wasm = core.wasm as unknown as CalendarExports;
    const bytes = typeof text === "string" ? new TextEncoder().encode(text) : text;
    if (!(bytes instanceof Uint8Array)) throw new TypeError("text is not a string or a Uint8Array");
    const address = core.alloc(bytes.length);
    try {
      const [z = 0, zl = 0, p = 0, pl = 0, d = 0, dl = 0] =
        core.strings([options.zone, options.policy, options.zones]);
      // Both calls above can move the memory.
      new Uint8Array(core.buffer).set(bytes, address);
      const status = wasm.occura_calendar_open(address, bytes.length, z, zl, p, pl, d, dl, core.out);
      if (status !== 0) {
        // The next call replaces the record.
        const line = Number(core.value);
        const { reason, message } = core.error(status);
        throw new CalendarError(status, reason, message, line === 0 ? null : line);
      }
    } finally {
      core.free(address);
    }
    return new Calendar(core, core.value, core.count);
  }
}

/** The events of a calendar file. The calls for a row throw past the last one. */
export class Calendar extends Batch {
  /** The type of the component: `VEVENT`, `VTODO` or `VJOURNAL`. */
  kind(row: number): string {
    return this.#text("occura_calendar_kind", row) ?? "";
  }

  /** The decoded UID, or null for a row without one that can be read. */
  uid(row: number): string | null {
    return this.#text("occura_calendar_uid", row);
  }

  /** The METHOD of the calendar object of the row, or null. A row that has one is a message. */
  method(row: number): string | null {
    return this.#text("occura_calendar_method", row);
  }

  /** The line where the first component of the row begins, from 1. */
  line(row: number): number {
    return this.#line("occura_calendar_line", row) ?? 0;
  }

  /** The line that the fault of the row names, or null for a row that opened. */
  faultLine(row: number): number | null {
    return this.#line("occura_calendar_fault_line", row);
  }

  /** The name and version of every time zone that a row used, or null for a row that did not open. */
  zoneVersions(row: number): ZoneVersion[] | null {
    const { core } = this;
    const at = rowNumber(row);
    const lines = core.text((address, room) =>
      this.#wasm.occura_calendar_zone_versions(this.handle, at, address, room, core.out),
    ).split("\n");
    if (core.value === 0n) return null;
    const versions: ZoneVersion[] = [];
    for (let i = 0; i + 1 < lines.length; i += 2) {
      versions.push({ name: lines[i]!, version: lines[i + 1]! });
    }
    return versions;
  }

  /**
   * The keys of the changed instances of a row that no rule contains, in
   * ascending order. Throws if the row did not open.
   */
  unmatched(row: number, effort = DEFAULT_EFFORT): BigInt64Array {
    if (!Number.isInteger(effort) || effort < 0 || effort > 0xffff_ffff) {
      throw new RangeError(`effort is not an integer from 0 through 2^32 - 1: ${effort}`);
    }
    const { core } = this;
    core.check(core.wasm.occura_batch_row(this.handle, rowNumber(row), core.out));
    const schedule = core.value;
    try {
      // Ask again if the first room is too small.
      let room = 64;
      let items = core.scratch(room * 8);
      let status = this.#wasm.occura_unmatched(schedule, effort, items, room, core.out);
      if (status === Status["buffer-too-small"]) {
        room = core.count;
        items = core.scratch(room * 8);
        status = this.#wasm.occura_unmatched(schedule, effort, items, room, core.out);
      }
      core.check(status);
      return new BigInt64Array(core.buffer, items, core.count).slice();
    } finally {
      core.wasm.occura_close(schedule);
    }
  }

  get #wasm(): CalendarExports {
    return this.core.wasm as unknown as CalendarExports;
  }

  #text(
    name: "occura_calendar_kind" | "occura_calendar_uid" | "occura_calendar_method", row: number,
  ): string | null {
    const { core } = this;
    const at = rowNumber(row);
    const text = core.text((address, room) =>
      this.#wasm[name](this.handle, at, address, room, core.out));
    return core.value === 0n ? null : text;
  }

  #line(name: "occura_calendar_line" | "occura_calendar_fault_line", row: number): number | null {
    const { core } = this;
    core.check(this.#wasm[name](this.handle, rowNumber(row), core.out));
    return core.count === 0 ? null : Number(core.value);
  }
}

// WebAssembly would wrap a number that does not fit.
function rowNumber(row: number): number {
  if (!Number.isInteger(row) || row < 0 || row > 0xffff_ffff) {
    throw new RangeError(`row is not an integer from 0 through 2^32 - 1: ${row}`);
  }
  return row;
}
