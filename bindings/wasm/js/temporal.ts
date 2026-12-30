// Temporal specs, for the module occura_temporal.wasm. docs/wasm.md describes
// it. A page that needs only text formats does not load this file.
import { type OpenOptions, Occura, Schedule } from "./occura.js";

export * from "./occura.js";

/**
 * A structured calendar of a Temporal `ScheduleSpec`. Each field is triples of
 * `start`, `end` and `step`. No default is filled in: without `year` every year
 * is selected, and without any other field nothing is.
 */
export interface TemporalCalendar {
  second?: Int32Array;
  minute?: Int32Array;
  hour?: Int32Array;
  dayOfMonth?: Int32Array;
  month?: Int32Array;
  year?: Int32Array;
  dayOfWeek?: Int32Array;
  comment?: string;
}

/** The time selection of a Temporal `ScheduleSpec`. */
export interface TemporalSpec {
  calendars?: readonly TemporalCalendar[];
  /** Pairs of `every` and `phase` in seconds. */
  intervals?: BigUint64Array;
  cronStrings?: readonly string[];
  exclusions?: readonly TemporalCalendar[];
  /** Inclusive. */
  start?: bigint;
  /** Inclusive. */
  end?: bigint;
}

type Address = number;

interface TemporalExports {
  occura_temporal_open(
    cells: Address, calendars: number, exclusions: number,
    ranges: Address, rangeCount: number,
    intervals: Address, intervalCount: number,
    crons: Address, cronCount: number,
    bounds: Address, flags: number,
    zone: Address, zoneLen: number, policy: Address, policyLen: number,
    length: Address, lengthLen: number, out: Address,
  ): number;
}

const FIELDS = [
  "second", "minute", "hour", "dayOfMonth", "month", "year", "dayOfWeek",
] as const;
/** The `u32` of a calendar: the ranges of each field and its comment. */
const CELL = FIELDS.length + 2;

/** The module occura_temporal.wasm, which also has every call of {@link Occura}. */
export class OccuraTemporal extends Occura {
  /** Start the module from the bytes of occura_temporal.wasm, or from it compiled. */
  static override async load(
    source: BufferSource | WebAssembly.Module,
  ): Promise<OccuraTemporal> {
    const core = await Occura.start(source);
    if (!("occura_temporal_open" in core.wasm)) {
      throw new TypeError("this module cannot open Temporal specs: load occura_temporal.wasm");
    }
    return new OccuraTemporal(core);
  }

  /**
   * Open the union of the calendars, intervals and cron strings within the
   * bounds, without the exclusions. No policy is `literal-clock`.
   */
  openTemporalSpec(
    spec: TemporalSpec, options: Omit<OpenOptions, "start"> = {},
  ): Schedule {
    const { core } = this;
    const wasm = core.wasm as unknown as TemporalExports;
    const calendars = spec.calendars ?? [];
    const exclusions = spec.exclusions ?? [];
    const all = [...calendars, ...exclusions];
    const crons = spec.cronStrings ?? [];
    const intervals = spec.intervals ?? new BigUint64Array(0);
    if (!(intervals instanceof BigUint64Array) || intervals.length % 2 !== 0) {
      throw new TypeError("intervals is not a BigUint64Array of pairs");
    }
    const fields = all.flatMap((calendar) => FIELDS.map((field) => {
      const ranges = calendar[field] ?? new Int32Array(0);
      if (!(ranges instanceof Int32Array) || ranges.length % 3 !== 0) {
        throw new TypeError(`${field} is not an Int32Array of triples`);
      }
      return ranges;
    }));
    const triples = fields.reduce((sum, ranges) => sum + ranges.length / 3, 0);
    const start = spec.start === undefined ? 0n : checked(spec.start, "start");
    const end = spec.end === undefined ? 0n : checked(spec.end, "end");
    const flags = (spec.start === undefined ? 0 : 1) + (spec.end === undefined ? 0 : 2);

    // One buffer for the columns, each at a multiple of 8 bytes.
    const sizes = [all.length * CELL * 4, triples * 12, intervals.length * 8, crons.length * 8, 16];
    let total = 0;
    const offsets = sizes.map((size) => {
      const at = total;
      total += Math.ceil(size / 8) * 8;
      return at;
    });
    const base = core.alloc(total);
    try {
      const [cells, ranges, pairs, texts, bounds] = offsets.map((at) => base + at) as
        [Address, Address, Address, Address, Address];
      // This can move the memory, so take the views after it.
      const strings = core.strings([
        options.zone, options.policy, options.length,
        ...crons, ...all.map((calendar) => calendar.comment),
      ]);
      const [z = 0, zl = 0, p = 0, pl = 0, d = 0, dl = 0] = strings;
      const cell = new Uint32Array(core.buffer, cells, all.length * CELL);
      const triple = new Int32Array(core.buffer, ranges, triples * 3);
      let used = 0;
      fields.forEach((field, i) => {
        cell[Math.floor(i / FIELDS.length) * CELL + (i % FIELDS.length)] = field.length / 3;
        triple.set(field, used);
        used += field.length;
      });
      const comments = 6 + crons.length * 2;
      all.forEach((_, i) => {
        cell.set(strings.slice(comments + i * 2, comments + i * 2 + 2), i * CELL + FIELDS.length);
      });
      new BigUint64Array(core.buffer, pairs, intervals.length).set(intervals);
      new Uint32Array(core.buffer, texts, crons.length * 2).set(strings.slice(6, comments));
      new BigInt64Array(core.buffer, bounds, 2).set([start, end]);
      core.check(wasm.occura_temporal_open(
        cells, calendars.length, exclusions.length, ranges, triples,
        pairs, intervals.length / 2, texts, crons.length, bounds, flags,
        z, zl, p, pl, d, dl, core.out,
      ));
    } finally {
      core.free(base);
    }
    return new Schedule(core, core.value);
  }
}

// WebAssembly would wrap a number that does not fit.
function checked(value: bigint, name: string): bigint {
  if (typeof value !== "bigint") throw new TypeError(`${name} is not a bigint`);
  if (BigInt.asIntN(64, value) !== value) throw new RangeError(`${name} exceeds 64 bits: ${value}`);
  return value;
}
