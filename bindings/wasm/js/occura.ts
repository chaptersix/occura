// A thin layer over the exports of bindings/wasm. docs/wasm.md describes both.
//
// An instant is a bigint, whole seconds since 1970-01-01T00:00:00Z, here and
// in every typed array. For a Date, use new Date(Number(instant) * 1000).

/** The statuses, by the names of docs/host.md. The last four are the module's own. */
export const Status = {
  "ok": 0,
  "known-empty": 1,
  "exhausted": 2,
  "invalid": 3,
  "unsupported": 4,
  "missing-zone": 5,
  "out-of-range": 6,
  "input-limit": 7,
  "budget-exceeded": 8,
  "unsynchronized": 9,
  "missing-time": 10,
  "repeated-time": 11,
  "not-attempted": 12,
  "closed-handle": 1000,
  "bad-buffer": 1001,
  "buffer-too-small": 1002,
  "invalid-utf8": 1003,
} as const;

/** The limit on the work of one query unless the caller gives another. */
export const DEFAULT_EFFORT = 100_000;

/** In a column of rows: no row. */
export const NO_ROW = 0xffff_ffff;

/** A call without a value. */
export class OccuraError extends Error {
  override readonly name = "OccuraError";
  /** One of {@link Status}, or a newer number. */
  readonly status: number;
  /** Why the input is invalid or unsupported, or 0. See docs/host.md. */
  readonly reason: number;
  constructor(status: number, reason: number, message: string) {
    super(message);
    this.status = status;
    this.reason = reason;
  }
}

/** The arguments that not every format needs. */
export interface OpenOptions {
  start?: string | null | undefined;
  zone?: string | null | undefined;
  policy?: string | null | undefined;
  /** The value of a DURATION, such as `P1DT2H`, for every occurrence. */
  length?: string | null | undefined;
}

export interface Page {
  items: BigInt64Array;
  /** The cursor for `resume` if there are more. */
  more: bigint | null;
}

/** Occurrences with their ends, in columns of one length. */
export interface Occurrences {
  /** What names each occurrence in its schedule. It equals the start, except in a calendar. */
  key: BigInt64Array;
  start: BigInt64Array;
  /** Exclusive, and equal to the start for a length of zero. */
  end: BigInt64Array;
}

/** A page of the occurrences that overlap a window, in the order of their starts. */
export interface OverlapPage extends Occurrences {
  /** The cursor for `resumeOverlapping` if there are more. */
  more: { start: bigint; key: bigint } | null;
}

export interface Versions {
  engine: string;
  tzdb: string;
  /** The profile of each format. */
  profiles: Record<string, string>;
  /** That by which calendar files are read. Only `occura_calendar.wasm` has it. */
  icalendar?: string;
  /** That of Temporal specs. Only `occura_temporal.wasm` has it. */
  temporal_spec?: string;
}

/** One value for every row, or one per row. */
export type Column<T> = T | readonly T[];

/** The columns of a batch. `text` decides the number of rows. */
export interface Rows {
  format: Column<string>;
  text: readonly string[];
  start?: Column<string | null>;
  zone?: Column<string | null>;
  policy?: Column<string | null>;
  /** The DURATION of each row. The number of rows is that of `text`. */
  length?: Column<string | null>;
}

/** The part of a batch to answer, and the limits. */
export interface Span {
  /** The first row, 0 by default. */
  start?: number;
  /** The row after the last, by default the number of rows. */
  end?: number;
  /** The limit of each row. */
  effort?: number;
  /** The limit of the call, of which each row takes `effort`. None by default. */
  callEffort?: bigint;
}

/** An entry for each row of the span. */
export interface Answers {
  status: Uint32Array;
  reason: Uint32Array;
  /** 0 unless the status is 0. */
  unix: BigInt64Array;
  /** The row to continue from if the call stopped early. */
  resume: number | null;
}

/** Rows and their instants, in columns of one length. */
export interface Found {
  row: Uint32Array;
  unix: BigInt64Array;
}

export interface Due {
  status: Uint32Array;
  reason: Uint32Array;
  /** 1 if the window holds more than the pairs of the row. */
  more: Uint8Array;
  pairs: Found;
  resume: number | null;
}

/** Rows and their occurrences, in columns of one length. */
export interface Entries extends Occurrences {
  row: Uint32Array;
}

export interface Spans {
  status: Uint32Array;
  reason: Uint32Array;
  /** 1 if the window holds more than the entries of the row. */
  more: Uint8Array;
  entries: Entries;
  resume: number | null;
}

type Address = number;

interface Exports {
  memory: WebAssembly.Memory;
  occura_alloc(len: number): Address;
  occura_free(address: Address): number;
  occura_message(text: Address, room: number, out: Address): number;
  occura_versions(text: Address, room: number, out: Address): number;
  occura_status_message(
    status: number, reason: number, text: Address, room: number, out: Address,
  ): number;
  occura_open(
    format: Address, formatLen: number, text: Address, textLen: number,
    start: Address, startLen: number, zone: Address, zoneLen: number,
    policy: Address, policyLen: number, length: Address, lengthLen: number, out: Address,
  ): number;
  occura_close(handle: bigint): number;
  occura_next(handle: bigint, after: bigint, effort: number, out: Address): number;
  occura_previous(handle: bigint, before: bigint, effort: number, out: Address): number;
  occura_matches(handle: bigint, at: bigint, effort: number, out: Address): number;
  occura_between(
    handle: bigint, start: bigint, end: bigint, maxItems: number, effort: number,
    items: Address, room: number, out: Address,
  ): number;
  occura_resume(
    handle: bigint, start: bigint, end: bigint, last: bigint, maxItems: number, effort: number,
    items: Address, room: number, out: Address,
  ): number;
  occura_end_of(handle: bigint, start: bigint, effort: number, out: Address): number;
  occura_overlapping(
    handle: bigint, start: bigint, end: bigint, maxItems: number, effort: number,
    keys: Address, starts: Address, ends: Address, cursor: Address, room: number, out: Address,
  ): number;
  occura_resume_overlapping(
    handle: bigint, start: bigint, end: bigint, lastStart: bigint, lastKey: bigint,
    maxItems: number, effort: number,
    keys: Address, starts: Address, ends: Address, cursor: Address, room: number, out: Address,
  ): number;
  occura_batch_open(cells: Address, rows: number, keep: number, out: Address): number;
  occura_batch_row(handle: bigint, row: number, out: Address): number;
  occura_batch_next(
    handle: bigint, start: number, end: number, after: bigint, each: Address,
    effort: number, callEffort: bigint, status: Address, reason: Address, unix: Address,
    out: Address,
  ): number;
  occura_batch_due(
    handle: bigint, start: number, end: number, from: bigint, to: bigint, maxItems: number,
    effort: number, callEffort: bigint, status: Address, reason: Address, more: Address,
    pairRow: Address, pairUnix: Address, room: number, out: Address,
  ): number;
  occura_batch_spans(
    handle: bigint, start: number, end: number, from: bigint, to: bigint, maxItems: number,
    effort: number, callEffort: bigint, status: Address, reason: Address, more: Address,
    entryRow: Address, entryKey: Address, entryStart: Address, entryEnd: Address, room: number,
    out: Address,
  ): number;
  occura_batch_earliest(
    handle: bigint, start: number, end: number, after: bigint, each: Address,
    effort: number, callEffort: bigint, status: Address, reason: Address, unix: Address,
    bestRow: Address, bestUnix: Address, room: number, len: number, out: Address,
  ): number;
  occura_batch_least(
    handle: bigint, start: number, end: number, after: bigint, each: Address,
    effort: number, callEffort: bigint, status: Address, reason: Address, unix: Address,
    group: Address, bestRow: Address, bestUnix: Address, groups: number, out: Address,
  ): number;
}

const RECORD_BYTES = 24;
/** The most items that a page can have. */
const PAGE_ITEMS = 65_536;
/** The most pairs that `due` makes room for on its own. */
const BATCH_PAIRS = 1_048_576;
/** The bytes of a pair of `due` and of an entry of `spans` in their columns. */
const PAIR_BYTES = 12;
const ENTRY_BYTES = 28;
/** The most entries of `spans`, which are no more bytes than those pairs. */
const BATCH_ENTRIES = Math.floor((BATCH_PAIRS * PAIR_BYTES) / ENTRY_BYTES);

// WebAssembly wraps a number that does not fit, which would silently ask
// something else.
function u32(value: number, name: string): number {
  if (!Number.isInteger(value) || value < 0 || value > 0xffff_ffff) {
    throw new RangeError(`${name} is not an integer from 0 through 2^32 - 1: ${value}`);
  }
  return value;
}

function i64(value: bigint, name: string): bigint {
  if (typeof value !== "bigint") throw new TypeError(`${name} is not a bigint`);
  if (BigInt.asIntN(64, value) !== value) throw new RangeError(`${name} exceeds 64 bits: ${value}`);
  return value;
}

function u64(value: bigint, name: string): bigint {
  if (typeof value !== "bigint") throw new TypeError(`${name} is not a bigint`);
  if (BigInt.asUintN(64, value) !== value) {
    throw new RangeError(`${name} is not from 0 through 2^64 - 1: ${value}`);
  }
  return value;
}

/** A plain array has no bytes to copy, and would read as zeros. */
function typed<T>(value: T, type: new (length: number) => T & object, name: string): T {
  if (!(value instanceof type)) throw new TypeError(`${name} is not a ${type.name}`);
  return value;
}

/** The memory and calls that the classes below share. */
class Core {
  readonly #wasm: Exports;
  readonly #encoder = new TextEncoder();
  /** A leading U+FEFF is part of a UID. */
  readonly #decoder = new TextDecoder("utf-8", { ignoreBOM: true });
  /** Where every call writes its record. */
  readonly out: Address;
  #view: DataView;
  /** Kept between calls and replaced by a larger one when needed. */
  #scratch: Address = 0;
  #scratchBytes = 0;

  constructor(wasm: Exports) {
    this.#wasm = wasm;
    this.#view = new DataView(wasm.memory.buffer);
    this.out = this.alloc(RECORD_BYTES);
  }

  get wasm(): Exports {
    return this.#wasm;
  }

  /** The memory, which moves when it grows. */
  get buffer(): ArrayBuffer {
    return this.#wasm.memory.buffer as ArrayBuffer;
  }

  get #record(): DataView {
    if (this.#view.buffer !== this.#wasm.memory.buffer) {
      this.#view = new DataView(this.#wasm.memory.buffer);
    }
    return this.#view;
  }

  get value(): bigint {
    return this.#record.getBigInt64(this.out, true);
  }
  get count(): number {
    return this.#record.getUint32(this.out + 12, true);
  }
  get more(): boolean {
    return this.#record.getUint32(this.out + 16, true) !== 0;
  }
  get resume(): number | null {
    return this.more ? Number(this.value) : null;
  }

  alloc(bytes: number): Address {
    // An address over 2^31 arrives as a negative number.
    const address = bytes > 0xffff_ffff ? 0 : this.#wasm.occura_alloc(bytes) >>> 0;
    if (address === 0) throw new RangeError(`no memory for ${bytes} bytes`);
    return address;
  }

  free(address: Address): void {
    this.#wasm.occura_free(address);
  }

  scratch(bytes: number): Address {
    if (bytes > this.#scratchBytes) {
      const larger = this.alloc(bytes);
      if (this.#scratch !== 0) this.free(this.#scratch);
      this.#scratch = larger;
      this.#scratchBytes = bytes;
    }
    return this.#scratch;
  }

  /** Throw unless the status is 0. */
  check(status: number): void {
    if (status !== 0) throw this.error(status);
  }

  error(status: number): OccuraError {
    const reason = this.#record.getUint32(this.out + 8, true);
    const message = this.text(
      (text, room) => this.#wasm.occura_message(text, room, this.out),
      (failed) => new OccuraError(failed, 0, `status ${failed}`),
    );
    return new OccuraError(status, reason, message);
  }

  versions(): Versions {
    const json = this.text((text, room) => this.#wasm.occura_versions(text, room, this.out));
    return JSON.parse(json) as Versions;
  }

  /** Text of any length: ask again if the first room is too small. */
  text(
    call: (text: Address, room: number) => number,
    error = (status: number): OccuraError => this.error(status),
  ): string {
    let room = 256;
    let text = this.scratch(room);
    let status = call(text, room);
    if (status === Status["buffer-too-small"]) {
      room = this.count;
      text = this.scratch(room);
      status = call(text, room);
    }
    if (status !== 0) throw error(status);
    return this.#decoder.decode(new Uint8Array(this.buffer, text, this.count));
  }

  /** Write strings into the scratch buffer. Give an address and length of each. */
  strings(values: readonly (string | null | undefined)[]): number[] {
    // UTF-8 takes at most three bytes for a UTF-16 unit.
    const units = values.reduce((sum, value) => sum + (value?.length ?? 0), 0);
    const base = this.scratch(units * 3 + 1);
    const bytes = new Uint8Array(this.buffer, base, units * 3);
    const cells: number[] = [];
    let used = 0;
    for (const value of values) {
      if (value === null || value === undefined) {
        cells.push(0, 0);
        continue;
      }
      const { written } = this.#encoder.encodeInto(value, bytes.subarray(used));
      cells.push(base + used, written);
      used += written;
    }
    return cells;
  }
}

/** A loaded module. */
export class Occura {
  protected readonly core: Core;

  protected constructor(core: Core) {
    this.core = core;
  }

  /** Start the module from the bytes of the .wasm file, or from it compiled. */
  static async load(source: BufferSource | WebAssembly.Module): Promise<Occura> {
    return new Occura(await Occura.start(source));
  }

  protected static async start(source: BufferSource | WebAssembly.Module): Promise<Core> {
    const module = source instanceof WebAssembly.Module
      ? source
      : await WebAssembly.compile(source);
    const { exports } = await WebAssembly.instantiate(module, {});
    return new Core(exports as unknown as Exports);
  }

  /** The versions that the answers depend on. */
  versions(): Versions {
    return this.core.versions();
  }

  /**
   * The message of the `status` and `reason` of a batch row, or null for a code
   * that this build does not know.
   */
  statusMessage(status: number, reason: number): string | null {
    const { core } = this;
    const [s, r] = [u32(status, "status"), u32(reason, "reason")];
    const text = core.text((address, room) =>
      core.wasm.occura_status_message(s, r, address, room, core.out));
    return text === "" ? null : text;
  }

  /** The size of the module's memory, which grows as needed and never shrinks. */
  get memoryBytes(): number {
    return this.core.buffer.byteLength;
  }

  /** Open a schedule. Close it after use, since nothing else frees it. */
  open(format: string, text: string, options: OpenOptions = {}): Schedule {
    const { core } = this;
    const { start, zone, policy, length } = options;
    const [f = 0, fl = 0, t = 0, tl = 0, s = 0, sl = 0, z = 0, zl = 0, p = 0, pl = 0, d = 0, dl = 0] =
      core.strings([format, text, start, zone, policy, length]);
    core.check(core.wasm.occura_open(f, fl, t, tl, s, sl, z, zl, p, pl, d, dl, core.out));
    return new Schedule(core, core.value);
  }

  /**
   * Open many schedules. A row that does not open keeps its status, and no
   * row makes this fail. With `keep` false, each call opens the rows it needs
   * again. That takes more time, and less memory if most rows differ.
   */
  openBatch(rows: Rows, keep = true): Batch {
    const { core } = this;
    const n = rows.text.length;
    const columns = [rows.format, rows.text, rows.start, rows.zone, rows.policy, rows.length];
    // Write each distinct string once.
    const index = new Map<string, number>();
    const distinct: string[] = [];
    const cells = columns.map((column) => {
      const cell = (value: string | null | undefined): number => {
        if (value === null || value === undefined) return -1;
        let at = index.get(value);
        if (at === undefined) {
          at = distinct.push(value) - 1;
          index.set(value, at);
        }
        return at;
      };
      if (!Array.isArray(column)) {
        const at = cell(column as string | null | undefined);
        return () => at;
      }
      if (column.length !== n) {
        throw new RangeError(`columns of ${column.length} and ${n} rows`);
      }
      const ids = Int32Array.from(column as readonly (string | null)[], cell);
      return (row: number) => ids[row] ?? -1;
    });
    for (let row = 0; row < n; row++) {
      if (cells[0]!(row) < 0 || cells[1]!(row) < 0) {
        throw new TypeError(`row ${row} has no format or no text`);
      }
    }
    // Reserve the cells first, as that can move the memory.
    const address = core.alloc(n * 48);
    try {
      const text = Uint32Array.from(core.strings(distinct));
      const out = new Uint32Array(core.buffer, address, n * 12);
      for (let row = 0; row < n; row++) {
        for (let i = 0; i < 6; i++) {
          const at = cells[i]!(row);
          if (at < 0) continue;
          out[row * 12 + i * 2] = text[at * 2]!;
          out[row * 12 + i * 2 + 1] = text[at * 2 + 1]!;
        }
      }
      core.check(core.wasm.occura_batch_open(address, n, keep ? 1 : 0, core.out));
    } finally {
      core.free(address);
    }
    return new Batch(core, core.value, n);
  }
}

/** What an open handle of either kind can do. */
class Resource {
  protected readonly core: Core;
  protected readonly handle: bigint;

  constructor(core: Core, handle: bigint) {
    this.core = core;
    this.handle = handle;
  }

  /** Free the schedule. Later calls throw `closed-handle`. Closing twice is harmless. */
  close(): void {
    this.core.wasm.occura_close(this.handle);
  }

  [Symbol.dispose](): void {
    this.close();
  }
}

/** An open schedule. */
export class Schedule extends Resource {
  /** The least occurrence strictly after `after`, or why there is none. */
  next(after: bigint, effort = DEFAULT_EFFORT): bigint | "known-empty" | "exhausted" {
    const { core } = this;
    const status = core.wasm.occura_next(
      this.handle, i64(after, "after"), u32(effort, "effort"), core.out,
    );
    if (status === Status["known-empty"]) return "known-empty";
    if (status === Status.exhausted) return "exhausted";
    core.check(status);
    return core.value;
  }

  /**
   * The greatest occurrence strictly before `before`, or that there is none.
   * The cron formats alone have it. The others throw `unsupported`.
   */
  previous(before: bigint, effort = DEFAULT_EFFORT): bigint | "exhausted" {
    const { core } = this;
    const status = core.wasm.occura_previous(
      this.handle, i64(before, "before"), u32(effort, "effort"), core.out,
    );
    if (status === Status.exhausted) return "exhausted";
    core.check(status);
    return core.value;
  }

  /** Whether `at` is an occurrence. */
  matches(at: bigint, effort = DEFAULT_EFFORT): boolean {
    const { core } = this;
    core.check(
      core.wasm.occura_matches(this.handle, i64(at, "at"), u32(effort, "effort"), core.out),
    );
    return core.value !== 0n;
  }

  /** The first occurrences from `start` until before `end`. */
  between(start: bigint, end: bigint, maxItems = 1000, effort = DEFAULT_EFFORT): Page {
    return this.#page(maxItems, (items, room) =>
      this.core.wasm.occura_between(
        this.handle, i64(start, "start"), i64(end, "end"),
        maxItems, u32(effort, "effort"), items, room, this.core.out,
      ));
  }

  /** The page after `last`, the cursor of a page of the same window. */
  resume(
    start: bigint, end: bigint, last: bigint, maxItems = 1000, effort = DEFAULT_EFFORT,
  ): Page {
    return this.#page(maxItems, (items, room) =>
      this.core.wasm.occura_resume(
        this.handle, i64(start, "start"), i64(end, "end"), i64(last, "last"),
        maxItems, u32(effort, "effort"), items, room, this.core.out,
      ));
  }

  /** The end of the occurrence that starts at `start`, or null if none does. */
  endOf(start: bigint, effort = DEFAULT_EFFORT): bigint | null {
    const { core } = this;
    core.check(
      core.wasm.occura_end_of(this.handle, i64(start, "start"), u32(effort, "effort"), core.out),
    );
    return core.count === 0 ? null : core.value;
  }

  /**
   * The first occurrences that overlap `start` up to but not including `end`:
   * those that start in it and those in progress at `start`.
   */
  overlapping(start: bigint, end: bigint, maxItems = 1000, effort = DEFAULT_EFFORT): OverlapPage {
    return this.#overlap(maxItems, (keys, starts, ends, cursor, room) =>
      this.core.wasm.occura_overlapping(
        this.handle, i64(start, "start"), i64(end, "end"),
        maxItems, u32(effort, "effort"), keys, starts, ends, cursor, room, this.core.out,
      ));
  }

  /** The page after the cursor `more` of a page of the same window. */
  resumeOverlapping(
    start: bigint, end: bigint, lastStart: bigint, lastKey: bigint,
    maxItems = 1000, effort = DEFAULT_EFFORT,
  ): OverlapPage {
    return this.#overlap(maxItems, (keys, starts, ends, cursor, room) =>
      this.core.wasm.occura_resume_overlapping(
        this.handle, i64(start, "start"), i64(end, "end"),
        i64(lastStart, "lastStart"), i64(lastKey, "lastKey"),
        maxItems, u32(effort, "effort"), keys, starts, ends, cursor, room, this.core.out,
      ));
  }

  #overlap(
    maxItems: number,
    call: (
      keys: Address, starts: Address, ends: Address, cursor: Address, room: number,
    ) => number,
  ): OverlapPage {
    const { core } = this;
    const room = Math.min(u32(maxItems, "maxItems"), PAGE_ITEMS);
    const keys = core.scratch(room * 24 + 16);
    const [starts, ends, cursor] = [keys + room * 8, keys + room * 16, keys + room * 24];
    core.check(call(keys, starts, ends, cursor, room));
    const column = (at: Address) => new BigInt64Array(core.buffer, at, core.count).slice();
    const [start = 0n, key = 0n] = new BigInt64Array(core.buffer, cursor, 2);
    return {
      key: column(keys),
      start: column(starts),
      end: column(ends),
      more: core.more ? { start, key } : null,
    };
  }

  #page(maxItems: number, call: (items: Address, room: number) => number): Page {
    const { core } = this;
    // The module refuses a larger page, so it needs no room.
    const room = Math.min(u32(maxItems, "maxItems"), PAGE_ITEMS);
    const items = core.scratch(room * 8);
    core.check(call(items, room));
    return {
      items: new BigInt64Array(core.buffer, items, core.count).slice(),
      more: core.more ? core.value : null,
    };
  }
}

type TypedArray = Uint8Array | Uint32Array | BigInt64Array;
type Constructor<T> = {
  readonly BYTES_PER_ELEMENT: number;
  new (buffer: ArrayBuffer, offset: number, length: number): T;
};

/** The columns of one call, in one buffer. */
class Block {
  readonly #core: Core;
  readonly #address: Address;
  #used = 0;

  /** `bytes` counts 8 bytes more for each column, to align it. */
  constructor(core: Core, bytes: number) {
    this.#core = core;
    this.#address = core.alloc(bytes);
  }

  column(bytes: number): Address {
    const address = this.#address + this.#used;
    this.#used += Math.ceil(bytes / 8) * 8;
    return address;
  }

  put(values: Uint32Array | BigInt64Array, address: Address): void {
    const bytes = new Uint8Array(values.buffer, values.byteOffset, values.byteLength);
    new Uint8Array(this.#core.buffer).set(bytes, address);
  }

  take<T extends TypedArray>(type: Constructor<T>, address: Address, length: number): T {
    return new type(this.#core.buffer, address, length).slice() as T;
  }

  free(): void {
    this.#core.free(this.#address);
  }
}

/** Many open schedules. Rows count from 0. */
export class Batch extends Resource {
  /** The number of rows. */
  readonly length: number;

  constructor(core: Core, handle: bigint, length: number) {
    super(core, handle);
    this.length = length;
  }

  /** The schedule of a row, to close on its own. Throws if it did not open. */
  row(row: number): Schedule {
    const { core } = this;
    core.check(core.wasm.occura_batch_row(this.handle, u32(row, "row"), core.out));
    return new Schedule(core, core.value);
  }

  /** `next` of each row, after one instant or one per row of the span. */
  next(after: bigint | BigInt64Array, span: Span = {}): Answers {
    return this.#answers(after, span, 0, (at, _block, ...columns) =>
      this.core.wasm.occura_batch_next(
        this.handle, at.start, at.end, at.after, at.each, at.effort, at.callEffort,
        ...columns, this.core.out,
      ), () => ({}));
  }

  /**
   * `next`, and the `most` least results by instant and then row. Pass `best`
   * on to the call for another span to combine them.
   */
  earliest(
    after: bigint | BigInt64Array, most: number, span: Span = {}, best?: Found,
  ): Answers & { best: Found } {
    const used = best === undefined ? 0 : sameLength(best);
    if (used > u32(most, "most")) throw new RangeError(`best has over ${most} entries`);
    let row = 0;
    let unix = 0;
    return this.#answers(after, span, most * 12 + 16, (at, block, ...columns) => {
      row = block.column(most * 4);
      unix = block.column(most * 8);
      if (best !== undefined) {
        block.put(best.row, row);
        block.put(best.unix, unix);
      }
      return this.core.wasm.occura_batch_earliest(
        this.handle, at.start, at.end, at.after, at.each, at.effort, at.callEffort,
        ...columns, row, unix, most, used, this.core.out,
      );
    }, (block) => {
      const { count } = this.core;
      return {
        best: {
          row: block.take(Uint32Array, row, count),
          unix: block.take(BigInt64Array, unix, count),
        },
      };
    });
  }

  /**
   * `next`, and the least result of each group. `group` has a number below
   * `groups` for each row of the span. A group without a result has the row
   * {@link NO_ROW}. Pass `best` on as for `earliest`.
   */
  least(
    after: bigint | BigInt64Array, group: Uint32Array, groups: number,
    span: Span = {}, best?: Found,
  ): Answers & { best: Found } {
    u32(groups, "groups");
    typed(group, Uint32Array, "group");
    if (best !== undefined && sameLength(best) !== groups) {
      throw new RangeError(`best has ${best.row.length} groups, not ${groups}`);
    }
    let row = 0;
    let unix = 0;
    return this.#answers(after, span, group.byteLength + groups * 12 + 24, (at, block, ...columns) => {
      if (group.length !== at.end - at.start) {
        throw new RangeError(`${group.length} group numbers for ${at.end - at.start} rows`);
      }
      const numbers = block.column(group.byteLength);
      block.put(group, numbers);
      row = block.column(groups * 4);
      unix = block.column(groups * 8);
      block.put(best?.row ?? new Uint32Array(groups).fill(NO_ROW), row);
      if (best !== undefined) block.put(best.unix, unix);
      return this.core.wasm.occura_batch_least(
        this.handle, at.start, at.end, at.after, at.each, at.effort, at.callEffort,
        ...columns, numbers, row, unix, groups, this.core.out,
      );
    }, (block) => ({
      best: {
        row: block.take(Uint32Array, row, groups),
        unix: block.take(BigInt64Array, unix, groups),
      },
    }));
  }

  /**
   * `between` of each row with at most `maxItems` items, as pairs by row and
   * then instant. `room` is the most pairs of the call and at least `maxItems`.
   * By default it is enough for every row, but at most 1,048,576 or `maxItems`.
   * If the pairs of a row do not fit, `resume` is that row.
   */
  due(start: bigint, end: bigint, maxItems: number, span: Span = {}, room?: number): Due {
    const { core } = this;
    const at = this.#span(span);
    const n = at.end - at.start;
    const [items, most] = rooms(n, maxItems, room, BATCH_PAIRS);
    const block = new Block(core, n * 9 + most * PAIR_BYTES + 40);
    try {
      const [status, reason] = [block.column(n * 4), block.column(n * 4)];
      const more = block.column(n);
      const [row, unix] = [block.column(most * 4), block.column(most * 8)];
      core.check(core.wasm.occura_batch_due(
        this.handle, at.start, at.end, i64(start, "start"), i64(end, "end"), items,
        at.effort, at.callEffort, status, reason, more, row, unix, most, core.out,
      ));
      const { count, resume } = core;
      return {
        status: block.take(Uint32Array, status, n),
        reason: block.take(Uint32Array, reason, n),
        more: block.take(Uint8Array, more, n),
        pairs: {
          row: block.take(Uint32Array, row, count),
          unix: block.take(BigInt64Array, unix, count),
        },
        resume,
      };
    } finally {
      block.free();
    }
  }

  /**
   * `overlapping` of each row with at most `maxItems` occurrences, as entries
   * by row and then start. `room` and `resume` are as for `due`, but by default
   * at most 449,389 entries or `maxItems`: no more bytes than the pairs of `due`.
   */
  spans(start: bigint, end: bigint, maxItems: number, span: Span = {}, room?: number): Spans {
    const { core } = this;
    const at = this.#span(span);
    const n = at.end - at.start;
    const [items, most] = rooms(n, maxItems, room, BATCH_ENTRIES);
    const block = new Block(core, n * 9 + most * ENTRY_BYTES + 56);
    try {
      const [status, reason] = [block.column(n * 4), block.column(n * 4)];
      const more = block.column(n);
      const row = block.column(most * 4);
      const [key, from, to] = [block.column(most * 8), block.column(most * 8), block.column(most * 8)];
      core.check(core.wasm.occura_batch_spans(
        this.handle, at.start, at.end, i64(start, "start"), i64(end, "end"), items,
        at.effort, at.callEffort, status, reason, more, row, key, from, to, most, core.out,
      ));
      const { count, resume } = core;
      return {
        status: block.take(Uint32Array, status, n),
        reason: block.take(Uint32Array, reason, n),
        more: block.take(Uint8Array, more, n),
        entries: {
          row: block.take(Uint32Array, row, count),
          key: block.take(BigInt64Array, key, count),
          start: block.take(BigInt64Array, from, count),
          end: block.take(BigInt64Array, to, count),
        },
        resume,
      };
    } finally {
      block.free();
    }
  }

  #span(span: Span): Required<Span> {
    const start = u32(span.start ?? 0, "start");
    const end = u32(span.end ?? this.length, "end");
    if (start > end || end > this.length) {
      throw new RangeError(`rows ${start} to ${end} of ${this.length}`);
    }
    return {
      start,
      end,
      effort: u32(span.effort ?? DEFAULT_EFFORT, "effort"),
      callEffort: u64(span.callEffort ?? 0xffff_ffff_ffff_ffffn, "callEffort"),
    };
  }

  /** The calls that begin with `next`. `extra` is the room for their own columns. */
  #answers<T>(
    after: bigint | BigInt64Array,
    span: Span,
    extra: number,
    call: (
      at: Required<Span> & { after: bigint; each: Address },
      block: Block, status: Address, reason: Address, unix: Address,
    ) => number,
    rest: (block: Block) => T,
  ): Answers & T {
    const { core } = this;
    const at = this.#span(span);
    const n = at.end - at.start;
    const each = typeof after === "bigint" ? null : typed(after, BigInt64Array, "after");
    if (each !== null && each.length !== n) {
      throw new RangeError(`${each.length} cursors for ${n} rows`);
    }
    const all = typeof after === "bigint" ? i64(after, "after") : 0n;
    const block = new Block(core, n * 24 + 40 + extra);
    try {
      const [status, reason] = [block.column(n * 4), block.column(n * 4)];
      const unix = block.column(n * 8);
      const cursors = each === null ? 0 : block.column(n * 8);
      if (each !== null) block.put(each, cursors);
      core.check(call({ ...at, after: all, each: cursors }, block, status, reason, unix));
      return {
        status: block.take(Uint32Array, status, n),
        reason: block.take(Uint32Array, reason, n),
        unix: block.take(BigInt64Array, unix, n),
        resume: core.resume,
        ...rest(block),
      };
    } finally {
      block.free();
    }
  }
}

/** The items per row and the room of a call of `due` or `spans` over `n` rows. */
function rooms(
  n: number, maxItems: number, room: number | undefined, limit: number,
): [number, number] {
  // Every number over the limit has the same status and needs no more room.
  const items = Math.min(u32(maxItems, "maxItems"), PAGE_ITEMS + 1);
  const most = u32(room ?? Math.max(items, Math.min(n * items, limit)), "room");
  return [items, most];
}

function sameLength(found: Found): number {
  typed(found.row, Uint32Array, "best.row");
  typed(found.unix, BigInt64Array, "best.unix");
  if (found.row.length !== found.unix.length) throw new RangeError("columns of best differ");
  return found.row.length;
}
